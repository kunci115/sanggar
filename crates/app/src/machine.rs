//! This computer: where its programs are, and installing what can be installed. The Python
//! helpers travel inside the studio, so a copy of the program alone is enough.

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use sanggar_models::manifest::{self, SHAPE, TIMING, VOICE};
use serde_json::{Value, json};

use crate::setup::{Host, Writer};
use crate::tools::{OLLAMA, SystemTools, writer_model};

/// The version of the voice library the helpers were written against.
const SPEECH_PACKAGE: &str = "mlx-audio==0.6.10";

/// What the shape program runs on, within the versions it was tried with. Only ready-made
/// packages are taken: compiling one (as happens on a Python too new for an old pin) fails
/// slowly and obscurely.
const SHAPE_PACKAGES: [&str; 9] = [
    "torch==2.15.0",
    "numpy>=2.2,<2.5",
    "transformers>=4.50,<4.58",
    "huggingface-hub<1",
    "omegaconf==2.4.0",
    "einops==0.8.2",
    "trimesh==5.2.3",
    "scikit-image==0.26.0",
    "pillow==13.0.0",
];

/// The helpers, by the place they are unpacked to.
const HELPERS: [(&str, &str); 24] = [
    (
        "html/card.html",
        include_str!("../../../helpers/html/card.html"),
    ),
    (
        "html/card.mjs",
        include_str!("../../../helpers/html/card.mjs"),
    ),
    (
        "vision/main.swift",
        include_str!("../../../helpers/vision/main.swift"),
    ),
    (
        "tts/speak.py",
        include_str!("../../../helpers/tts/speak.py"),
    ),
    (
        "stage/stage.py",
        include_str!("../../../helpers/stage/stage.py"),
    ),
    (
        "stage/parts.py",
        include_str!("../../../helpers/stage/parts.py"),
    ),
    (
        "stage/scenes.py",
        include_str!("../../../helpers/stage/scenes.py"),
    ),
    (
        "stage/world.py",
        include_str!("../../../helpers/stage/world.py"),
    ),
    (
        "shape/enhance.py",
        include_str!("../../../helpers/shape/enhance.py"),
    ),
    (
        "scan/main.swift",
        include_str!("../../../helpers/scan/main.swift"),
    ),
    (
        "shape/scripted.py",
        include_str!("../../../helpers/shape/scripted.py"),
    ),
    (
        "shape/views.py",
        include_str!("../../../helpers/shape/views.py"),
    ),
    (
        "shape/shape.py",
        include_str!("../../../helpers/shape/shape.py"),
    ),
    (
        "shape/LICENSE-TripoSR",
        include_str!("../../../helpers/shape/LICENSE-TripoSR"),
    ),
    (
        "shape/tsr/system.py",
        include_str!("../../../helpers/shape/tsr/system.py"),
    ),
    (
        "shape/tsr/utils.py",
        include_str!("../../../helpers/shape/tsr/utils.py"),
    ),
    (
        "shape/tsr/models/isosurface.py",
        include_str!("../../../helpers/shape/tsr/models/isosurface.py"),
    ),
    (
        "shape/tsr/models/nerf_renderer.py",
        include_str!("../../../helpers/shape/tsr/models/nerf_renderer.py"),
    ),
    (
        "shape/tsr/models/network_utils.py",
        include_str!("../../../helpers/shape/tsr/models/network_utils.py"),
    ),
    (
        "shape/tsr/models/tokenizers/image.py",
        include_str!("../../../helpers/shape/tsr/models/tokenizers/image.py"),
    ),
    (
        "shape/tsr/models/tokenizers/triplane.py",
        include_str!("../../../helpers/shape/tsr/models/tokenizers/triplane.py"),
    ),
    (
        "shape/tsr/models/transformer/attention.py",
        include_str!("../../../helpers/shape/tsr/models/transformer/attention.py"),
    ),
    (
        "shape/tsr/models/transformer/basic_transformer_block.py",
        include_str!("../../../helpers/shape/tsr/models/transformer/basic_transformer_block.py"),
    ),
    (
        "shape/tsr/models/transformer/transformer_1d.py",
        include_str!("../../../helpers/shape/tsr/models/transformer/transformer_1d.py"),
    ),
];

/// Why a model's Blender script is not run, if it is not: anything but the few modules, or a
/// call that reaches outside the scene. This is a first guard; the script also runs with a short
/// list of builtins and imports.
///
/// # Complexity
/// O(n) in the script.
pub fn script_problem(script: &str) -> Option<String> {
    const MODULES: [&str; 5] = ["bpy", "bmesh", "math", "mathutils", "random"];
    const BARRED: [&str; 22] = [
        "__",
        "open(",
        "exec(",
        "eval(",
        "compile(",
        "globals",
        "locals",
        "getattr",
        "setattr",
        "delattr",
        "input(",
        "breakpoint",
        "bpy.ops.wm",
        "bpy.ops.script",
        "bpy.ops.render",
        "bpy.ops.export",
        "bpy.ops.import",
        "bpy.app",
        "bpy.utils",
        "bpy.context.preferences",
        "bpy.data.libraries",
        "bpy.ops.preferences",
    ];
    if script.len() > 60_000 {
        return Some("it is too long".to_owned());
    }
    for line in script.lines() {
        let line = line.trim_start();
        let modules = line
            .strip_prefix("import ")
            .or_else(|| line.strip_prefix("from "));
        if let Some(rest) = modules {
            let named = rest.split([' ', ',', '.']).find(|w| !w.is_empty());
            if !named.is_some_and(|m| MODULES.contains(&m)) {
                return Some(format!("it imports {}", named.unwrap_or("something")));
            }
        }
    }
    BARRED
        .iter()
        .find(|bad| script.contains(*bad))
        .map(|bad| format!("it uses {bad}"))
}

/// Writes the helpers under `home`, replacing those of an older version.
///
/// # Complexity
/// O(n) in their size.
pub fn unpack(home: &Path) -> std::io::Result<()> {
    for (name, text) in HELPERS {
        let at = home.join("helpers").join(name);
        if let Some(folder) = at.parent() {
            std::fs::create_dir_all(folder)?;
        }
        std::fs::write(at, text)?;
    }
    Ok(())
}

/// Whether every file of a shipped model is in `folder`.
///
/// # Complexity
/// O(n) in the size of the manifest.
fn complete(text: &str, folder: &Path) -> bool {
    manifest::parse(text).is_ok_and(|m| m.missing(folder).is_empty())
}

impl SystemTools {
    /// `ffmpeg`, looked for again if it was not there at the start.
    ///
    /// # Complexity
    /// O(1).
    pub fn ffmpeg_path(&self) -> Option<PathBuf> {
        self.ffmpeg
            .clone()
            .or_else(|| usual(&["/opt/homebrew/bin/ffmpeg", "/usr/local/bin/ffmpeg"]))
    }

    /// Node, which drives Chrome for the end card.
    ///
    /// # Complexity
    /// O(1).
    pub fn node_path(&self) -> Option<PathBuf> {
        usual(&["/opt/homebrew/bin/node", "/usr/local/bin/node"])
    }

    /// Chrome, where macOS applications live.
    ///
    /// # Complexity
    /// O(1).
    pub fn chrome_path(&self) -> Option<PathBuf> {
        usual(&["/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"])
    }

    /// Blender, where macOS applications live.
    ///
    /// # Complexity
    /// O(1).
    pub fn blender(&self) -> Option<PathBuf> {
        const INSIDE: &str = "Applications/Blender.app/Contents/MacOS/Blender";
        let own = std::env::var_os("HOME").map(|home| PathBuf::from(home).join(INSIDE));
        usual(&[&format!("/{INSIDE}")]).or_else(|| own.filter(|path| path.is_file()))
    }

    /// The photo cutter: found at the start, or built by Setup since.
    ///
    /// # Complexity
    /// O(1).
    pub fn vision_path(&self) -> Option<PathBuf> {
        self.vision.clone().or_else(|| {
            Some(self.home.join("engine/sanggar-vision")).filter(|built| built.is_file())
        })
    }

    /// Where the voice program's Python environment lives.
    ///
    /// # Complexity
    /// O(n) in the length of the path.
    pub fn speech_folder(&self) -> PathBuf {
        self.home.join("runtime/speech")
    }

    /// Where the shape program's Python environment lives.
    ///
    /// # Complexity
    /// O(n) in the length of the path.
    pub fn shape_folder(&self) -> PathBuf {
        self.home.join("runtime/shape")
    }

    /// Whether the shape program and its model are both there.
    ///
    /// # Complexity
    /// O(f) in the files of the model.
    pub fn shape_installed(&self) -> bool {
        self.shape_folder().join(".ready").is_file()
            && complete(SHAPE, &self.home.join("models/shape"))
    }

    /// Whether the picture-to-3D model (TRELLIS.2) and its program are installed.
    ///
    /// # Complexity
    /// O(1).
    pub fn trellis_installed(&self) -> bool {
        let folder = self.home.join("trellis2");
        folder.join(".venv/bin/mlx-spatial-trellis2").is_file()
            && folder.join("weights/trellis2-mlx-8bit").is_dir()
    }

    /// Makes a 3D mesh (a PLY file at `out`) of the one thing in `picture`, which must stand
    /// alone on a plain background.
    ///
    /// # Complexity
    /// O(1) in the picture: the model works on a fixed grid.
    pub fn mesh_from(&self, picture: &Path, out: &Path) -> Result<(), String> {
        let runtime = self.shape_folder();
        let model = self.home.join("models/shape");
        if !self.shape_installed() {
            return Err("the shape program or its model is not installed (see Setup)".to_owned());
        }
        let done = Command::new(runtime.join("bin/python"))
            .arg(self.home.join("helpers/shape/shape.py"))
            .arg(&model)
            .arg(picture)
            .arg(out)
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .output()
            .map_err(|e| e.to_string())?;
        let said = String::from_utf8_lossy(&done.stdout);
        if done.status.success() && out.is_file() {
            return Ok(());
        }
        let why = serde_json::from_str::<Value>(said.lines().last().unwrap_or(""))
            .ok()
            .and_then(|v| v.get("error")?.as_str().map(str::to_owned));
        Err(why.unwrap_or_else(|| "the shape program failed".to_owned()))
    }

    /// Makes a coloured PLY at `out` from a folder of photographs taken around one object:
    /// Spreads `count` pictures over the length of `video` (`count` more are looked at, and the
    /// sharpest of each pair is kept, because a blurred frame hurts a scan), each at most 1920
    /// pixels wide.
    ///
    /// # Complexity
    /// O(f) in the frames of the video.
    pub fn frames_with(&self, video: &Path, folder: &Path, count: usize) -> Result<usize, String> {
        let ffmpeg = self.ffmpeg_path().ok_or("ffmpeg is not installed")?;
        let seconds = Command::new(ffmpeg.with_file_name("ffprobe"))
            .args(["-v", "error", "-show_entries", "format=duration"])
            .args(["-of", "default=nw=1:nk=1"])
            .arg(video)
            .output()
            .ok()
            .and_then(|out| String::from_utf8(out.stdout).ok())
            .and_then(|text| text.trim().parse::<f64>().ok())
            .filter(|s| *s >= 3.0)
            .ok_or("the video is not readable, or shorter than 3 seconds")?;
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        let rate = (count as f64 * 2.0 / seconds).clamp(0.2, 30.0);
        let done = Command::new(&ffmpeg)
            .args(["-v", "error", "-y", "-i"])
            .arg(video)
            .args(["-vf", &format!("fps={rate:.4},scale='min(1920,iw)':-2")])
            .args(["-q:v", "2"])
            .arg(folder.join("raw%04d.jpg"))
            .stdin(std::process::Stdio::null())
            .output()
            .map_err(|e| e.to_string())?;
        if !done.status.success() {
            return Err("the video could not be cut into pictures".to_owned());
        }
        let mut raw: Vec<PathBuf> = std::fs::read_dir(folder)
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .collect();
        raw.sort();
        let mut kept = 0;
        for pair in raw.chunks(2) {
            let sharpest = pair
                .iter()
                .max_by_key(|path| std::fs::metadata(path).map_or(0, |m| m.len()))
                .cloned();
            for path in pair {
                if Some(path) == sharpest.as_ref() {
                    let to = folder.join(format!("f{kept:04}.jpg"));
                    std::fs::rename(path, to).map_err(|e| e.to_string())?;
                    kept += 1;
                } else {
                    let _ = std::fs::remove_file(path);
                }
            }
        }
        Ok(kept)
    }

    /// Apple's Object Capture builds the model (the small program that drives it is compiled
    /// from the studio's own source the first time) and writes the model with its pictures. The
    /// mesh is read and cleaned here, in Rust, and kept with its colour and surface pictures
    /// beside it. Stops after thirty minutes.
    ///
    /// # Complexity
    /// O(p) in the photographs; the photogrammetry dominates.
    pub fn scan_with(&self, photos: &Path, out: &Path) -> Result<(), String> {
        let program = self.home.join("engine/sanggar-scan");
        if !program.is_file() {
            std::fs::create_dir_all(self.home.join("engine")).map_err(|e| e.to_string())?;
            let half = self.home.join("engine/sanggar-scan.new");
            let built = Command::new("/usr/bin/xcrun")
                .args(["swiftc", "-O"])
                .arg(self.home.join("helpers/scan/main.swift"))
                .arg("-o")
                .arg(&half)
                .output()
                .map_err(|e| e.to_string())?;
            if !built.status.success() {
                return Err("the scan program could not be built (Xcode tools?)".to_owned());
            }
            std::fs::rename(half, &program).map_err(|e| e.to_string())?;
        }
        let model = out.with_extension("usdz");
        let mut child = Command::new(&program)
            .arg(photos)
            .arg(&model)
            .arg("full")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        let began = std::time::Instant::now();
        while child.try_wait().map_err(|e| e.to_string())?.is_none() {
            if began.elapsed() > std::time::Duration::from_secs(1800) {
                let _ = child.kill();
                let _ = child.wait();
                return Err("the scan ran longer than thirty minutes".to_owned());
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        if !model.is_file() {
            return Err(
                "the photographs did not make a model: they must overlap and \
                        show the whole object from all sides"
                    .to_owned(),
            );
        }
        let obj = model.with_extension("obj");
        let folder = model.parent().unwrap_or(photos);
        let kept = sanggar_mesh::read_obj(&obj).and_then(|mut mesh| {
            mesh.y_up_to_z_up();
            sanggar_mesh::tidy(&mut mesh);
            sanggar_mesh::write_ply(&mesh, out)
        });
        let pictures = [
            ("Texture_diffuseColor.png", "albedo"),
            ("Texture_normal.png", "normal"),
        ]
        .iter()
        .try_for_each(|(from, to)| {
            let from = folder.join(from);
            if from.is_file() {
                std::fs::copy(from, out.with_extension(format!("{to}.png"))).map(|_| ())
            } else {
                Ok(())
            }
        });
        let _ = std::fs::remove_file(&model);
        let _ = std::fs::remove_file(&obj);
        kept.and_then(|()| pictures.map_err(|e| e.to_string()))
            .map_err(|why| format!("the scan could not be made into a light mesh: {why}"))
    }

    /// The TRELLIS.2 model (MLX, 8 bit, in the studio's `trellis2` folder) builds a dense textured
    /// model from one picture; the mesh is made light and baked here, in Rust. Stops after thirty
    /// minutes. The model needs about 14 GB, so the studio's other programs must not run with it.
    ///
    /// # Complexity
    /// O(w·h + n log n); the model dominates.
    pub fn photo_with(&self, picture: &Path, out: &Path) -> Result<(), String> {
        let folder = self.home.join("trellis2");
        let program = folder.join(".venv/bin/mlx-spatial-trellis2");
        let weights = folder.join("weights/trellis2-mlx-8bit");
        if !program.is_file() || !weights.is_dir() {
            return Err("the picture-to-3D model is not installed (home/trellis2)".to_owned());
        }
        let work = out.parent().unwrap_or(picture).join("trellis");
        std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
        let cut = work.join("object.png");
        // A plain background is cut out here; any other is left to the model's own remover.
        let share = sanggar_mesh::cut_out_file(picture, &cut, 24)?;
        if !(0.03..=0.97).contains(&share) {
            std::fs::copy(picture, &cut).map_err(|e| e.to_string())?;
        }
        let mut child = Command::new(&program)
            .current_dir(&work)
            .arg("generate-textured")
            .arg(&weights)
            .arg(&cut)
            .arg("--dino-root")
            .arg(weights.join("dinov3"))
            .arg("--rmbg-root")
            .arg(weights.join("rmbg"))
            .args(["--output", "outputs/model/model.glb"])
            .args(["--pipeline-type", "512", "--seed", "42"])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        let decoded = work.join("outputs/model/decoded");
        let ready = |name: &str| {
            std::fs::metadata(decoded.join(name))
                .map(|m| m.len())
                .unwrap_or(0)
        };
        let began = std::time::Instant::now();
        let mut last = (0, 0, 0);
        // The networks are done once both decoded files are written and have stopped growing;
        // the slow Python export after them is not needed, Rust makes the mesh from the files.
        while child.try_wait().map_err(|e| e.to_string())?.is_none() {
            if began.elapsed() > std::time::Duration::from_secs(1800) {
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_dir_all(&work);
                return Err("the model ran longer than thirty minutes".to_owned());
            }
            let now = (
                ready("shape_decoder_fields.npz"),
                ready("texture_decoder_pbr.npz"),
                1,
            );
            if now.0 > 0 && now.1 > 0 && now == last {
                let _ = child.kill();
                let _ = child.wait();
                break;
            }
            last = now;
            std::thread::sleep(std::time::Duration::from_secs(2));
        }
        let glb = work.join("outputs/model/model.glb");
        let made = if ready("shape_decoder_fields.npz") > 0 && ready("texture_decoder_pbr.npz") > 0
        {
            sanggar_mesh::export_decoded(&decoded, out, 150_000, 4096)
        } else if glb.is_file() {
            sanggar_mesh::refine_glb(&glb, out, 150_000, 4096)
        } else {
            Err("the model made no shape from the picture".to_owned())
        };
        let _ = std::fs::remove_dir_all(&work);
        made
    }

    /// Fits the meshes listed in `manifest` into one PLY at `out`. The manifest is
    /// `{"parts": [{"file", "remap", "center": [x, y, z], "size": [x, y, z]}]}`, the files next to
    /// it.
    ///
    /// # Complexity
    /// O(v + f) in the vertices and faces of all the parts.
    pub fn assemble_with(&self, manifest: &Path, out: &Path) -> Result<(), String> {
        let text = std::fs::read_to_string(manifest).map_err(|e| e.to_string())?;
        let json: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let base = manifest.parent().unwrap_or(Path::new("."));
        let triple = |v: Option<&Value>| -> Option<[f64; 3]> {
            let a = v?.as_array()?;
            Some([
                a.first()?.as_f64()?,
                a.get(1)?.as_f64()?,
                a.get(2)?.as_f64()?,
            ])
        };
        let mut parts = Vec::new();
        for one in json
            .get("parts")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice)
        {
            let name = one.get("file").and_then(Value::as_str).unwrap_or("");
            let name = Path::new(name).file_name().ok_or("a part has no file")?;
            parts.push(sanggar_mesh::Part {
                file: base.join(name),
                remap: one.get("remap").and_then(Value::as_bool).unwrap_or(false),
                centre: triple(one.get("center")).ok_or("a part has no centre")?,
                size: triple(one.get("size")).ok_or("a part has no size")?,
            });
        }
        let whole = sanggar_mesh::assemble(&parts)?;
        sanggar_mesh::write_coloured_ply(&whole, out)
    }

    /// Runs a model's Blender script, if it passes [`script_problem`], and writes the object it
    /// makes as a coloured PLY at `out`. The script runs in a bare Blender with a short list of
    /// builtins, and is stopped after two minutes.
    ///
    /// # Complexity
    /// O(n) in the script; Blender dominates.
    pub fn sculpt_with(&self, script: &str, out: &Path) -> Result<(), String> {
        if let Some(problem) = script_problem(script) {
            return Err(format!("the script is not allowed: {problem}"));
        }
        let blender = self.blender().ok_or("Blender is not installed")?;
        let file = out.with_extension("py");
        std::fs::write(&file, script).map_err(|e| e.to_string())?;
        let mut child = Command::new(blender)
            .args(["-b", "--python"])
            .arg(self.home.join("helpers/shape/scripted.py"))
            .arg("--")
            .arg(&file)
            .arg(out)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        let began = std::time::Instant::now();
        while child.try_wait().map_err(|e| e.to_string())?.is_none() {
            if began.elapsed() > std::time::Duration::from_secs(120) {
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_file(&file);
                return Err("the script ran longer than two minutes".to_owned());
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let mut said = String::new();
        if let Some(mut pipe) = child.stdout.take() {
            let _ = std::io::Read::read_to_string(&mut pipe, &mut said);
        }
        let _ = std::fs::remove_file(&file);
        if out.is_file() {
            return Ok(());
        }
        let why = said
            .lines()
            .rev()
            .find_map(|l| serde_json::from_str::<Value>(l).ok())
            .and_then(|v| v.get("error")?.as_str().map(str::to_owned));
        Err(why.unwrap_or_else(|| "the script made no object".to_owned()))
    }

    /// Four plain pictures of a mesh (front, side, back, from above), drawn by Blender into
    /// `folder`, for someone or something to judge it by.
    ///
    /// # Complexity
    /// O(1) in the mesh: four small pictures.
    pub fn views_of(&self, mesh: &Path, folder: &Path) -> Result<Vec<PathBuf>, String> {
        let mut program = Command::new(self.blender().ok_or("Blender is not installed")?);
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        let done = program
            .args(["-b", "--python"])
            .arg(self.home.join("helpers/shape/views.py"))
            .arg("--")
            .arg(mesh)
            .arg(folder)
            .output()
            .map_err(|e| e.to_string())?;
        let said = String::from_utf8_lossy(&done.stdout);
        let names: Vec<String> = said
            .lines()
            .rev()
            .find_map(|l| serde_json::from_str::<Value>(l).ok())
            .and_then(|v| serde_json::from_value(v.get("views")?.clone()).ok())
            .unwrap_or_default();
        let found: Vec<PathBuf> = names
            .iter()
            .map(|n| folder.join(n))
            .filter(|p| p.is_file())
            .collect();
        if done.status.success() && !found.is_empty() {
            Ok(found)
        } else {
            Err("Blender drew no views of the mesh".to_owned())
        }
    }

    /// How the voice program is started, if all it needs is there.
    ///
    /// # Complexity
    /// O(f) in the files of its model.
    pub fn voice_command(&self) -> Option<Command> {
        if let Some(wrapper) = &self.voice {
            return Some(Command::new(wrapper));
        }
        let runtime = self.speech_folder();
        let model = self.home.join("models/voice");
        if !runtime.join(".ready").is_file() || !complete(VOICE, &model) {
            return None;
        }
        let timing = self.home.join("models/timing");
        let heard = complete(TIMING, &timing);
        let mut command = Command::new(runtime.join("bin/python"));
        command
            .arg(self.home.join("helpers/tts/speak.py"))
            .env("SANGGAR_TTS_MODEL", model)
            .env(
                "SANGGAR_ASR_MODEL",
                if heard { timing } else { PathBuf::new() },
            )
            .env("HF_HUB_OFFLINE", "1");
        Some(command)
    }

    /// How the 3D program is started, if Blender is there.
    ///
    /// # Complexity
    /// O(1).
    pub fn stage_command(&self) -> Option<Command> {
        // Where the shaped things are kept, for a wrapper script as much as for Blender itself.
        let assets = self.home.join("assets");
        if let Some(wrapper) = &self.stage {
            let mut command = Command::new(wrapper);
            command.env("SANGGAR_ASSETS", assets);
            return Some(command);
        }
        let mut command = Command::new(self.blender()?);
        command
            .env("SANGGAR_ASSETS", assets)
            .args(["-b", "--factory-startup", "--python-exit-code", "1", "-P"])
            .arg(self.home.join("helpers/stage/stage.py"))
            .arg("--");
        Some(command)
    }
}

/// The first of these that is a file.
///
/// # Complexity
/// O(p) for p paths.
fn usual(paths: &[&str]) -> Option<PathBuf> {
    paths.iter().map(PathBuf::from).find(|path| path.is_file())
}

/// A Python new enough for the voice library. The one that comes with macOS is too old, and
/// asking it may open an installer window, so it is not asked.
///
/// # Complexity
/// O(p) programs tried.
fn python() -> Option<PathBuf> {
    [
        "/opt/homebrew/bin/python3",
        "/usr/local/bin/python3",
        "/Library/Frameworks/Python.framework/Versions/Current/bin/python3",
    ]
    .iter()
    .map(PathBuf::from)
    .filter(|path| path.is_file())
    .find(|path| {
        Command::new(path)
            .args(["-c", "import sys; sys.exit(sys.version_info < (3, 10))"])
            .status()
            .is_ok_and(|status| status.success())
    })
}

/// The major version of macOS.
///
/// # Complexity
/// O(1).
fn macos() -> Option<u32> {
    let told = Command::new("/usr/bin/sw_vers")
        .arg("-productVersion")
        .output()
        .ok()?;
    let told = String::from_utf8(told.stdout).ok()?;
    told.trim().split('.').next()?.parse().ok()
}

/// This computer, as setup sees it.
pub struct Machine {
    /// The studio's programs.
    pub tools: SystemTools,
    /// Where the picture engine is expected, once the studio is told.
    pub engine: Arc<OnceLock<PathBuf>>,
}

/// An HTTP client for Ollama that gives up after `patience`.
///
/// # Complexity
/// O(1).
fn ollama(patience: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(patience))
        .proxy(None)
        .build()
        .into()
}

/// Runs a step of an installation, writing what it says to `log`.
///
/// # Complexity
/// O(t) looks for a step of t fifths of a second.
fn step(command: &mut Command, log: &Path, going: &dyn Fn() -> bool) -> Result<(), String> {
    let out = File::options()
        .create(true)
        .append(true)
        .open(log)
        .map_err(|e| e.to_string())?;
    let err = out.try_clone().map_err(|e| e.to_string())?;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err)
        .spawn()
        .map_err(|e| e.to_string())?;
    loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) if status.success() => return Ok(()),
            Some(_) => {
                return Err(format!("installing failed; see {}", log.display()));
            }
            None if !going() => {
                // It may have ended by itself in the meantime.
                let _ = child.kill();
                let _ = child.wait();
                return Err("stopped".to_owned());
            }
            None => std::thread::sleep(Duration::from_millis(200)),
        }
    }
}

impl Host for Machine {
    /// Looks for a program.
    ///
    /// # Complexity
    /// O(1).
    fn program(&self, name: &str) -> Option<PathBuf> {
        match name {
            "engine" => match self.engine.get() {
                Some(path) => path.is_file().then(|| path.clone()),
                None => Some(PathBuf::new()),
            },
            "ffmpeg" => self.tools.ffmpeg_path(),
            "cutter" => self.tools.vision_path(),
            "blender" => self.tools.blender().or_else(|| self.tools.stage.clone()),
            "chrome" => self.tools.chrome_path(),
            "node" => self.tools.node_path(),
            "python" => python().or_else(|| self.tools.voice.clone()),
            _ => None,
        }
    }

    /// Asks Ollama what it has.
    ///
    /// # Complexity
    /// O(m) for m installed models.
    fn writer(&self) -> Writer {
        let listed = ollama(Duration::from_secs(2))
            .get(format!("{OLLAMA}/api/tags"))
            .call()
            .and_then(|mut r| r.body_mut().read_to_string());
        match listed {
            Ok(listed) => writer_model(&listed).map_or(Writer::NoModel, Writer::Model),
            Err(_) => Writer::NoOllama,
        }
    }

    /// Fetches a model through Ollama, which reports a line at a time.
    ///
    /// # Complexity
    /// O(b) in the bytes fetched.
    fn pull(&self, model: &str, progress: &mut dyn FnMut(u64, u64) -> bool) -> Result<(), String> {
        let mut answer = ollama(Duration::from_secs(6 * 3600))
            .post(format!("{OLLAMA}/api/pull"))
            .header("Content-Type", "application/json")
            .send(json!({ "model": model }).to_string())
            .map_err(|e| e.to_string())?;
        for line in BufReader::new(answer.body_mut().as_reader()).lines() {
            let line = line.map_err(|e| e.to_string())?;
            let said: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
            if let Some(why) = said.get("error").and_then(Value::as_str) {
                return Err(why.to_owned());
            }
            let bytes = |key: &str| said.get(key).and_then(Value::as_u64);
            if let Some(total) = bytes("total")
                && !progress(bytes("completed").unwrap_or(0), total)
            {
                return Ok(());
            }
            if said.get("status").and_then(Value::as_str) == Some("success") {
                return Ok(());
            }
        }
        Err("the download broke off; try again, it continues".to_owned())
    }

    /// Whether the voice program is installed.
    ///
    /// # Complexity
    /// O(1).
    fn speech_ready(&self) -> bool {
        self.tools.voice.is_some() || self.tools.speech_folder().join(".ready").is_file()
    }

    /// Makes a Python environment of its own and installs the voice library into it.
    ///
    /// # Complexity
    /// O(b) in the bytes fetched.
    fn install_speech(&self, python: &Path, going: &dyn Fn() -> bool) -> Result<(), String> {
        let folder = self.tools.speech_folder();
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let log = self.tools.home.join("setup.log");
        step(
            Command::new(python).args(["-m", "venv"]).arg(&folder),
            &log,
            going,
        )?;
        let inside = folder.join("bin/python");
        step(
            Command::new(inside).args(["-m", "pip", "install", SPEECH_PACKAGE]),
            &log,
            going,
        )?;
        std::fs::write(folder.join(".ready"), SPEECH_PACKAGE).map_err(|e| e.to_string())
    }

    /// Whether the shape program was installed.
    ///
    /// # Complexity
    /// O(1).
    fn shape_ready(&self) -> bool {
        self.tools.shape_folder().join(".ready").is_file()
    }

    /// Installs the shape program's packages into its own environment.
    ///
    /// # Complexity
    /// O(b) in the bytes fetched.
    fn install_shape(&self, python: &Path, going: &dyn Fn() -> bool) -> Result<(), String> {
        let folder = self.tools.shape_folder();
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let log = self.tools.home.join("setup.log");
        step(
            Command::new(python).args(["-m", "venv"]).arg(&folder),
            &log,
            going,
        )?;
        step(
            Command::new(folder.join("bin/python"))
                .args(["-m", "pip", "install", "--only-binary=:all:"])
                .args(SHAPE_PACKAGES),
            &log,
            going,
        )?;
        std::fs::write(folder.join(".ready"), SHAPE_PACKAGES.join("\n")).map_err(|e| e.to_string())
    }

    /// The voice script brings its own models.
    ///
    /// # Complexity
    /// O(1).
    fn provided(&self, id: &str) -> bool {
        matches!(id, "voice" | "timing") && self.tools.voice.is_some()
    }

    /// The data folder's `engine`, when that is where the studio looks and the system is new
    /// enough for the build on offer.
    ///
    /// # Complexity
    /// O(n) in the length of the path.
    fn engine_slot(&self) -> Option<PathBuf> {
        let folder = self.tools.home.join("engine");
        let looked_for = self.engine.get()? == &folder.join("sd-server");
        (looked_for && cfg!(target_arch = "aarch64") && macos().is_some_and(|major| major >= 26))
            .then_some(folder)
    }

    /// Unpacks beside the destination first and moves the program in last, so a half-done
    /// unpacking is never taken for an engine.
    ///
    /// # Complexity
    /// O(b) in the size of the archive.
    fn unpack_engine(&self, archive: &Path, folder: &Path) -> Result<(), String> {
        let fresh = folder.join(".unpacking");
        let said = |e: std::io::Error| e.to_string();
        if fresh.exists() {
            std::fs::remove_dir_all(&fresh).map_err(said)?;
        }
        let unpacked = Command::new("/usr/bin/ditto")
            .args(["-x", "-k"])
            .args([archive, &fresh])
            .status()
            .map_err(said)?;
        if !unpacked.success() || !fresh.join("sd-server").is_file() {
            return Err("the archive did not unpack to an engine".to_owned());
        }
        let mut names: Vec<_> = std::fs::read_dir(&fresh)
            .map_err(said)?
            .filter_map(Result::ok)
            .map(|entry| entry.file_name())
            .collect();
        names.sort_by_key(|name| name == "sd-server");
        for name in names {
            std::fs::rename(fresh.join(&name), folder.join(&name)).map_err(said)?;
        }
        std::fs::remove_dir_all(fresh).map_err(said)
    }

    /// Whether Apple's developer tools, which bring the Swift compiler, are installed.
    ///
    /// # Complexity
    /// O(1).
    fn can_build(&self) -> bool {
        // Unlike asking for the compiler itself, this never opens an installer window.
        Command::new("/usr/bin/xcode-select")
            .arg("-p")
            .output()
            .is_ok_and(|said| said.status.success())
    }

    /// Compiles the photo cutter from the source the studio carries.
    ///
    /// # Complexity
    /// O(1): one small source file.
    fn build_cutter(&self, going: &dyn Fn() -> bool) -> Result<(), String> {
        let folder = self.tools.home.join("engine");
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let half = folder.join("sanggar-vision.new");
        step(
            Command::new("/usr/bin/xcrun")
                .args(["swiftc", "-O"])
                .arg(self.tools.home.join("helpers/vision/main.swift"))
                .arg("-o")
                .arg(&half),
            &self.tools.home.join("setup.log"),
            going,
        )?;
        std::fs::rename(half, folder.join("sanggar-vision")).map_err(|e| e.to_string())
    }

    /// Asks `df` about the nearest folder that exists.
    ///
    /// # Complexity
    /// O(d) for a path d folders deep.
    fn free(&self, folder: &Path) -> Option<u64> {
        let there = folder.ancestors().find(|path| path.exists())?;
        let told = Command::new("/bin/df").arg("-k").arg(there).output().ok()?;
        let told = String::from_utf8(told.stdout).ok()?;
        let kilobytes: u64 = told
            .lines()
            .nth(1)?
            .split_whitespace()
            .nth(3)?
            .parse()
            .ok()?;
        Some(kilobytes * 1024)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn a_fresh_folder_gets_the_helpers_and_no_voice_yet() {
        let home = std::env::temp_dir().join(format!("sanggar-machine-{}", std::process::id()));
        unpack(&home).unwrap();
        assert!(home.join("helpers/stage/world.py").is_file());
        let tools = SystemTools {
            home: home.clone(),
            ..SystemTools::default()
        };
        assert!(tools.voice_command().is_none());
        let machine = Machine {
            tools,
            engine: Arc::default(),
        };
        assert!(!machine.speech_ready());
        assert!(machine.free(&home.join("not/yet/there")).unwrap() > 0);
        machine.engine.set(home.join("no-engine")).unwrap();
        assert_eq!(machine.program("engine"), None);
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn shapes_need_their_program_and_model_and_travel_with_the_studio() {
        let home = std::env::temp_dir().join(format!("sanggar-shape-{}", std::process::id()));
        unpack(&home).unwrap();
        for file in [
            "shape/shape.py",
            "shape/enhance.py",
            "shape/views.py",
            "shape/scripted.py",
            "scan/main.swift",
            "shape/tsr/system.py",
            "shape/LICENSE-TripoSR",
        ] {
            assert!(home.join("helpers").join(file).is_file(), "{file}");
        }
        let tools = SystemTools {
            home: home.clone(),
            ..SystemTools::default()
        };
        let said = tools.mesh_from(&home.join("a.png"), &home.join("a.ply"));
        assert!(said.unwrap_err().contains("Setup"));
        let machine = Machine {
            tools,
            engine: Arc::default(),
        };
        assert!(!machine.shape_ready());
        std::fs::create_dir_all(home.join("runtime/shape")).unwrap();
        std::fs::write(home.join("runtime/shape/.ready"), "").unwrap();
        assert!(machine.shape_ready());
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn the_3d_program_is_told_where_shaped_things_are_kept_wrapper_or_not() {
        let home = PathBuf::from("/studio");
        let seen = |tools: &SystemTools| {
            let command = tools.stage_command().unwrap();
            command
                .get_envs()
                .find(|(key, _)| *key == "SANGGAR_ASSETS")
                .and_then(|(_, value)| value.map(PathBuf::from))
        };
        let wrapped = SystemTools {
            home: home.clone(),
            stage: Some(PathBuf::from("/bin/sanggar-stage")),
            ..SystemTools::default()
        };
        assert_eq!(seen(&wrapped), Some(home.join("assets")));
    }

    #[test]
    fn the_shape_program_takes_only_ready_made_packages() {
        let text = include_str!("machine.rs");
        assert!(text.contains("\"--only-binary=:all:\""));
        assert!(SHAPE_PACKAGES.iter().any(|p| p.starts_with("torch==")));
        assert!(
            SHAPE_PACKAGES.iter().all(|p| p.contains(['=', '<', '>'])),
            "every one is bounded"
        );
    }

    #[test]
    fn a_voice_installed_by_script_needs_no_models_of_the_studios_own() {
        let mut machine = Machine {
            tools: SystemTools::default(),
            engine: Arc::default(),
        };
        assert!(!machine.provided("voice"));
        machine.tools.voice = Some(PathBuf::from("/somewhere/sanggar-tts"));
        assert!(machine.provided("voice") && machine.provided("timing"));
        assert!(!machine.provided("pictures"));
    }

    #[test]
    fn an_engine_is_unpacked_only_when_the_archive_holds_one() {
        let home = std::env::temp_dir().join(format!("sanggar-engine-{}", std::process::id()));
        let from = home.join("from");
        let into = home.join("engine");
        std::fs::create_dir_all(&from).unwrap();
        std::fs::create_dir_all(&into).unwrap();
        std::fs::write(from.join("sd-server"), "program").unwrap();
        std::fs::write(from.join("lib.dylib"), "library").unwrap();
        let archive = home.join("e.zip");
        let zip = || {
            Command::new("/usr/bin/ditto")
                .args(["-c", "-k"])
                .args([&from, &archive])
                .status()
                .unwrap()
        };
        let machine = Machine {
            tools: SystemTools::default(),
            engine: Arc::default(),
        };
        assert!(zip().success());
        machine.unpack_engine(&archive, &into).unwrap();
        assert!(into.join("sd-server").is_file() && into.join("lib.dylib").is_file());
        std::fs::remove_file(from.join("sd-server")).unwrap();
        assert!(zip().success());
        assert!(machine.unpack_engine(&archive, &into).is_err());
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_cutter_built_later_is_found_without_restarting() {
        let home = std::env::temp_dir().join(format!("sanggar-cutter-{}", std::process::id()));
        let tools = SystemTools {
            home: home.clone(),
            ..SystemTools::default()
        };
        assert_eq!(tools.vision_path(), None);
        unpack(&home).unwrap();
        assert!(home.join("helpers/vision/main.swift").is_file());
        std::fs::create_dir_all(home.join("engine")).unwrap();
        std::fs::write(home.join("engine/sanggar-vision"), "program").unwrap();
        assert_eq!(
            tools.vision_path(),
            Some(home.join("engine/sanggar-vision"))
        );
        let _ = std::fs::remove_dir_all(home);
    }

    #[test]
    fn a_model_script_may_only_build_in_the_scene() {
        assert_eq!(
            script_problem("import bpy\nimport math\nfrom mathutils import Vector\nx = 1"),
            None
        );
        assert!(script_problem("import os\nos.remove('x')").is_some());
        assert!(script_problem("from subprocess import run").is_some());
        assert!(
            script_problem("import bpy, os").is_none(),
            "only the first name is read"
        );
        assert!(script_problem("import bpy\nopen('/etc/passwd')").is_some());
        assert!(script_problem("import bpy\nbpy.ops.wm.quit_blender()").is_some());
        assert!(script_problem("import bpy\nx = ().__class__").is_some());
        assert!(script_problem(&"x".repeat(70_000)).is_some());
    }
}
