//! Headless generation, for end-to-end checks and benchmarks.

use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::{Duration, Instant};

use sanggar_api::mcp;
use sanggar_api::server::HttpRemote;
use sanggar_app::system::{free_memory, total_ram};
use sanggar_cli::args::{self, Args};
use sanggar_cli::{default_home, launch};
use sanggar_core::job::State;
use sanggar_core::queue::JobQueue;
use sanggar_engine::client::SdServer;
use sanggar_engine::profile::z_image_turbo_args;
use sanggar_engine::runner::{Host, Request, run};
use sanggar_engine::supervisor::{Launch, Supervisor};
use sanggar_media::file::write_atomically;
use sanggar_store::queue::SqliteQueue;
use serde_json::Value;

const PROMPT: &str = "A red scooter in front of a small coffee shop, morning light, photograph";

/// Below this share of free memory a run is likely to swap. A rule of thumb, not measured.
const LOW_MEMORY_PERCENT: u8 = 25;

/// Prints progress and writes the images.
struct Console {
    path: PathBuf,
    started: Instant,
    last: Option<State>,
}

impl Host for Console {
    /// Prints a state the first time it is seen; this tool never cancels.
    ///
    /// # Complexity
    /// O(1).
    fn wants_cancel(&mut self, state: State) -> bool {
        if self.last != Some(state) {
            say(&format!(
                "  {:6.1}s {state:?}",
                self.started.elapsed().as_secs_f32()
            ));
            self.last = Some(state);
        }
        false
    }

    /// Writes the first image.
    ///
    /// # Complexity
    /// O(n) in the image size.
    fn save(&mut self, images: &[Vec<u8>]) -> Result<(), String> {
        let image = images.first().ok_or("no image")?;
        write_atomically(&self.path, image).map_err(|e| e.to_string())
    }

    /// Half a second between polls.
    ///
    /// # Complexity
    /// O(1).
    fn pause(&mut self) {
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Writes one line; a closed terminal is not an error worth stopping for.
///
/// # Complexity
/// O(n) in the length of the line.
fn say(line: &str) {
    let _ = writeln!(io::stdout(), "{line}");
}

/// Queues `count` new images, then runs everything waiting, unfinished work first.
///
/// # Complexity
/// O(j p log n) for j jobs run, p polls per job and n jobs ever stored.
fn generate(args: Args) -> Result<(), String> {
    std::fs::create_dir_all(&args.out).map_err(|e| e.to_string())?;
    let launch = Launch {
        program: args.engine.clone(),
        args: z_image_turbo_args(&args.models, args.port),
        log: Some(args.out.join("engine.log")),
        pid_file: Some(args.out.join("engine.pid")),
        startup_timeout: Duration::from_secs(120),
    };
    let base = format!("http://127.0.0.1:{}", args.port);
    let mut engine = SdServer::new(
        &base,
        Supervisor::new(launch),
        total_ram().ok_or("cannot read the amount of memory")?,
    );
    if let Some(free) = free_memory()
        && free < LOW_MEMORY_PERCENT
    {
        say(&format!(
            "warning: only {free}% of memory is free; close other apps or expect a slow run"
        ));
    }
    let text = |e: sanggar_store::queue::Error| format!("{e:?}");
    let mut queue = SqliteQueue::open(&args.db).map_err(text)?;
    queue.recover().map_err(text)?;
    for seed in (42..).take(args.count as usize) {
        let request = Request {
            prompt: PROMPT.into(),
            width: args.size,
            height: args.size,
            steps: 8,
            seed,
            init: None,
            loras: Vec::new(),
            frames: 1,
        };
        queue.submit(&request).map_err(text)?;
    }
    let mut failures = 0;
    while let Some(id) = queue.start_next().map_err(text)? {
        let request = queue
            .request(id)
            .map_err(text)?
            .ok_or("a queued job has no request")?;
        let mut console = Console {
            path: args.out.join(format!("image-{}.png", id.get())),
            started: Instant::now(),
            last: None,
        };
        say(&format!("job {}", id.get()));
        let end = run(&mut queue, id, &request, &mut engine, &mut console).map_err(text)?;
        say(&format!(
            "  {:6.1}s {end:?} (engine pid {:?})",
            console.started.elapsed().as_secs_f32(),
            engine.pid()
        ));
        failures += u32::from(end != State::Done);
    }
    if failures == 0 {
        Ok(())
    } else {
        Err(format!("{failures} job(s) did not finish"))
    }
}

/// Runs the studio and its page until the process is stopped.
///
/// # Complexity
/// O(1) to start.
fn serve(options: args::Serve) -> Result<(), String> {
    let launched = launch(&options.home, options.engine, options.port)?;
    let url = launched.url;
    say(&format!("Sanggar is at {url}"));
    if options.open {
        Command::new("/usr/bin/open")
            .arg(&url)
            .status()
            .map_err(|e| e.to_string())?;
    }
    loop {
        std::thread::park();
    }
}

/// Speaks MCP on standard input and output, one message per line.
///
/// # Complexity
/// O(m) for m messages, each as [`mcp::respond`] costs.
fn speak_mcp() -> Result<(), String> {
    let home = default_home().ok_or("no home folder")?;
    let mut output = io::stdout();
    for line in io::stdin().lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        // Read the access file each time: the studio may have been restarted.
        let mut remote = Lazy(home.join("api.json"));
        if let Some(answer) = mcp::respond(&line, &mut remote) {
            writeln!(output, "{answer}").map_err(|e| e.to_string())?;
            output.flush().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Connects only when a tool needs the studio, so that MCP starts without it.
struct Lazy(PathBuf);

impl mcp::Remote for Lazy {
    /// Connects and calls.
    ///
    /// # Complexity
    /// O(n) in the sizes of request and answer.
    fn call(&mut self, method: &str, path: &str, body: &Value) -> Result<(u16, Value), String> {
        HttpRemote::from_access(&self.0)?.call(method, path, body)
    }

    /// Waits a second between polls.
    ///
    /// # Complexity
    /// O(1).
    fn pause(&mut self) {
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// `film direct "<request>" <out>`: the studio's agent (local, or the cloud one chosen in
/// `agent.json`) directs a film about the place in the request, then the cameras are planned
/// from the real map and `<out>/spec.json` is written.
///
/// # Complexity
/// O(1) calls besides the model and the map downloads, which dominate.
fn direct(args: &[String]) -> Result<String, String> {
    use sanggar_app::tools::{SystemTools, Tools};
    use sanggar_film::osm_plan::{
        PLACE_SKILL, clean_direction, direction_schema, director_skill, map_facts, place_schema,
    };
    let word = |i: usize| {
        args.get(i)
            .ok_or("usage: film direct \"<request>\" <out> [--radius m]")
    };
    let (request, out) = (word(1)?, PathBuf::from(word(2)?));
    let home = default_home().ok_or("no studio folder: set SANGGAR_HOME")?;
    let tools = SystemTools::find(&home);
    let ask = |skill: &str, topic: &str, schema: &Value| -> Result<Value, String> {
        let raw = tools.write(skill, topic, schema)?;
        serde_json::from_str(&raw).map_err(|e| format!("the agent's answer: {e}"))
    };
    let first = ask(PLACE_SKILL, &format!("Request: {request}"), &place_schema())?;
    let place = first
        .get("place")
        .and_then(Value::as_str)
        .ok_or("the agent named no place")?;
    let cache = args
        .iter()
        .position(|a| a == "--osm")
        .and_then(|i| args.get(i + 1))
        .map_or_else(sanggar_film::cli::default_osm, PathBuf::from);
    let area = serde_json::json!({"query": place, "radius": 350.0});
    let scene =
        sanggar_film::osm::area_scene(&area, &cache.join("data"), &mut sanggar_film::osm::http)?;
    let facts = map_facts(&scene);
    let topic = format!("Request: {request}\nPlace: {place}\nWhat the map holds: {facts}");
    // A news report is told by the reporter at its place; anything else by the guide.
    let kind = first.get("kind").and_then(Value::as_str).unwrap_or("place");
    let skill = director_skill(kind);
    let mut value = ask(skill, &topic, &direction_schema())?;
    if let Some(fields) = value.as_object_mut() {
        fields.insert("place".to_owned(), serde_json::json!(place));
    }
    let mut direction = clean_direction(&value)?;
    // The same loop as for stories: what a sentence names must be in its picture. Sentences
    // that name what this film cannot show go back to the model once, with the reason.
    // A news sentence is a fact of the report and is never rewritten to fit the picture.
    let unshown = if kind == "news" {
        Vec::new()
    } else {
        sanggar_film::osm_plan::unshown_notes(&direction, &scene)
    };
    if !unshown.is_empty() {
        let again = format!(
            "{topic}\nYour earlier answer: {direction}\nRewrite it. These sentences name things \
             the picture cannot show; say something the view does show instead:\n{}",
            unshown.join("\n")
        );
        let mut second = ask(skill, &again, &direction_schema())?;
        if let Some(fields) = second.as_object_mut() {
            fields.insert("place".to_owned(), serde_json::json!(place));
        }
        direction = clean_direction(&second)?;
    }
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    // Every object the director asked for is built once and kept in the studio's library.
    let library = home.join("objects");
    for wanted in direction
        .get("objects")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let text = |key: &str| wanted.get(key).and_then(Value::as_str).unwrap_or("");
        let slug: String = text("name")
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let folder = library.join(slug.trim_matches('-'));
        if folder.join("object.json").is_file() {
            continue;
        }
        let what = format!("{} ({})", text("name"), text("looks"));
        // Where a named building stands, so its street photographs can be found.
        let at = scene
            .get("landmarks")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .find(|l| {
                text("place") == "landmark"
                    && l.get("name")
                        .and_then(Value::as_str)
                        .is_some_and(|n| n.to_lowercase().contains(&text("name").to_lowercase()))
            })
            .and_then(|l| {
                let part = |i: usize| l.get("at")?.get(i)?.as_f64();
                let origin = |k: &str| scene.get("origin")?.get(k)?.as_f64();
                let (lat0, lon0) = (origin("lat")?, origin("lon")?);
                Some(format!(
                    "{},{}",
                    lat0 + part(1)? / 111_320.0,
                    lon0 + part(0)? / (111_320.0 * lat0.to_radians().cos())
                ))
            });
        let asked = [
            "object",
            &what,
            &folder.display().to_string(),
            "--as",
            text("place"),
            "--name",
            text("name"),
            if at.is_some() { "--at" } else { "--no-place" },
            at.as_deref().unwrap_or(""),
        ]
        .map(str::to_owned);
        if let Err(why) = object(&asked) {
            writeln!(
                io::stderr(),
                "object '{}' was not built: {why}",
                text("name")
            )
            .map_err(|e| e.to_string())?;
        }
    }
    let file = out.join("direction.json");
    std::fs::write(&file, direction.to_string()).map_err(|e| e.to_string())?;
    let mut place = vec![
        "place".to_owned(),
        file.display().to_string(),
        out.display().to_string(),
        "--objects".to_owned(),
        library.display().to_string(),
    ];
    place.extend(args.iter().skip(3).cloned());
    sanggar_film::cli::run(&place)
}

/// The studio's assets folder: the Kenney and Quaternius packs live in it.
///
/// # Complexity
/// O(1).
fn assets_folder() -> PathBuf {
    std::env::var("SANGGAR_ASSETS").map_or_else(
        |_| {
            PathBuf::from(std::env::var("HOME").unwrap_or_default())
                .join("Documents/Projects_/sanggar-assets")
        },
        PathBuf::from,
    )
}

/// Looks for a ready-made model of `what`: first among the model packs on this Mac by file name,
/// then on Sketchfab by thumbnail. A model that scores well enough is copied into `out` with
/// its card (`object.json`); `None` when nothing fits.
///
/// # Complexity
/// O(n + t): one question over n file names, one search of t thumbnails and at most one download.
fn ready_made(
    tools: &sanggar_app::tools::SystemTools,
    home: &Path,
    what: &str,
    out: &Path,
    (called, place): (&str, &str),
    notes: &mut Vec<Value>,
) -> Result<Option<String>, String> {
    use sanggar_app::tools::Tools;
    use sanggar_film::{models, recipe};
    let ask = |raw: Result<String, String>| -> Result<Value, String> {
        serde_json::from_str(&raw?).map_err(|e| format!("the agent's answer: {e}"))
    };
    let size_of = || -> Result<Option<[f64; 3]>, String> {
        let said = ask(tools.write(
            models::SIZE_SKILL,
            &format!("Thing: {what}"),
            &models::size_schema(),
        ))?;
        Ok(models::clean_size(&said))
    };
    let enough = |pick: &Value, of: usize, least: u64| {
        recipe::passing(pick, of)
            .filter(|_| pick.get("score").and_then(Value::as_u64).unwrap_or(0) >= least)
    };
    let save = |card: &Value| {
        std::fs::write(out.join("object.json"), card.to_string()).map_err(|e| e.to_string())
    };
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;

    // The packs: a text question over the file names.
    let files = models::pack_files(&assets_folder());
    if !files.is_empty() {
        let names: Vec<String> = files
            .iter()
            .enumerate()
            .map(|(i, f)| {
                format!(
                    "{i} {}",
                    f.file_stem().and_then(|s| s.to_str()).unwrap_or("")
                )
            })
            .collect();
        let topic = format!("Thing: {what}\nModels:\n{}", names.join("\n"));
        let pick = ask(tools.write(models::PACK_SKILL, &topic, &recipe::pick_schema()))?;
        if let Some(file) =
            enough(&pick, files.len(), models::PACK_SCORE).and_then(|n| files.get(n))
            && let Some(size) = size_of()?
        {
            models::copy_pack_model(file, out)?;
            save(&models::card(
                called,
                place,
                "model.glb",
                size,
                ("model pack", "", "CC0"),
            ))?;
            return Ok(Some(format!(
                "ready-made model from the packs: {}",
                file.display()
            )));
        }
        notes.push(serde_json::json!({"packs": pick}));
    }

    // Sketchfab: a look at the thumbnails.
    let key = ["SKETCHFAB_TOKEN", "sketchfab_key"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|v| !v.trim().is_empty()));
    let Some(key) = key else {
        notes.push(
            serde_json::json!({"sketchfab": "no token: put one in cloud.env as SKETCHFAB_TOKEN"}),
        );
        return Ok(None);
    };
    let found = models::search_sketchfab(&key, what, out, 8)?;
    if found.is_empty() {
        return Ok(None);
    }
    let thumbs: Vec<PathBuf> = found.iter().map(|(_, f)| f.clone()).collect();
    let topic = format!("Thing: {what}\nCandidates: {}", thumbs.len());
    let pick = ask(tools.look(
        models::MODEL_PICK_SKILL,
        &topic,
        &thumbs,
        &recipe::pick_schema(),
    ))?;
    notes.push(serde_json::json!({"sketchfab": pick}));
    let Some((model, _)) =
        enough(&pick, found.len(), models::MODEL_SCORE).and_then(|n| found.get(n))
    else {
        return Ok(None);
    };
    let Some(size) = size_of()? else {
        return Ok(None);
    };
    let file = models::download_sketchfab(&key, &model.uid, out)?;
    let relative = file
        .strip_prefix(out)
        .unwrap_or(&file)
        .display()
        .to_string();
    save(&models::card(
        called,
        place,
        &relative,
        size,
        ("sketchfab", &model.page, &model.licence),
    ))?;
    let _ = home;
    Ok(Some(format!(
        "ready-made model from Sketchfab: {} ({})",
        model.name, model.page
    )))
}

/// Makes one object from a reference, the way a ring is made by hand: find a picture of it
/// (searched first; drawn by the studio when none found is good enough; or given with `--ref`),
/// have the agent write its recipe, build and render it, then let the agent look at the renders
/// beside the reference and correct the recipe, a few rounds at most.
///
/// # Complexity
/// O(r) rounds of one model call and one Blender run each.
fn object(args: &[String]) -> Result<String, String> {
    use sanggar_app::tools::{SystemTools, Tools};
    use sanggar_film::recipe;
    let word = |i: usize| {
        args.get(i).ok_or(
            "usage: film object \"<what>\" <out> [--ref picture] [--rounds n] [--server url]",
        )
    };
    let after = |flag: &str| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
    };
    let (what, out) = (word(1)?, PathBuf::from(word(2)?));
    let rounds = after("--rounds")
        .and_then(|n| n.parse::<usize>().ok())
        .unwrap_or(3)
        .min(6);
    let home = default_home().ok_or("no studio folder: set SANGGAR_HOME")?;
    let tools = SystemTools::find(&home);
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let mut notes: Vec<Value> = Vec::new();
    let ask = |raw: Result<String, String>| -> Result<Value, String> {
        serde_json::from_str(&raw?).map_err(|e| format!("the agent's answer: {e}"))
    };

    // 0. The ladder: a model the studio has, then a ready-made one, before anything is drawn.
    let source = match after("--source") {
        Some(word) => sanggar_film::models::Source::parse(word)
            .ok_or("--source is one of: auto, library, models, recipe")?,
        None => sanggar_film::models::Source::Auto,
    };
    let place_as = after("--as").map_or("kerb", String::as_str);
    let called = after("--name")
        .cloned()
        .unwrap_or_else(|| recipe::search_words(what));
    if source.library()
        && let Some(held) = sanggar_film::models::library_find(&home.join("objects"), what)
    {
        return Ok(format!("already in the library: {}", held.display()));
    }
    if source == sanggar_film::models::Source::Library {
        return Err("nothing like it in the library".to_owned());
    }
    if source.ready_made() {
        match ready_made(&tools, &home, what, &out, (&called, place_as), &mut notes) {
            Ok(Some(done)) => return Ok(done),
            Ok(None) => notes.push(serde_json::json!({"ready_made": "none good enough"})),
            Err(why) => notes.push(serde_json::json!({"ready_made": why})),
        }
        if !source.recipe() {
            let text = serde_json::to_string(&notes).unwrap_or_default();
            return Err(format!("no ready-made model fits: {text}"));
        }
    }

    // 1. The reference: given, found, or drawn.
    let mut reference: Option<PathBuf> = after("--ref").map(PathBuf::from);
    if reference.is_some() {
        notes.push(serde_json::json!({"reference": "given"}));
    } else {
        // A building with a known place is first looked for in street photographs of that
        // very spot, then in the picture search.
        let spot = after("--at").and_then(|at| {
            let (lat, lon) = at.split_once(',')?;
            Some((
                lat.trim().parse::<f64>().ok()?,
                lon.trim().parse::<f64>().ok()?,
            ))
        });
        let key = ["MAPILLARY_TOKEN", "mappiliary_key"]
            .iter()
            .find_map(|name| std::env::var(name).ok());
        let mut found = match (spot, key) {
            (Some(spot), Some(key)) => recipe::find_street_photos(&key, spot, &out, 6)
                .unwrap_or_else(|why| {
                    notes.push(serde_json::json!({"street": why}));
                    Vec::new()
                }),
            _ => Vec::new(),
        };
        notes.push(serde_json::json!({"street_photographs": found.len()}));
        found.extend(
            recipe::find_references(what, &out, 4).unwrap_or_else(|why| {
                notes.push(serde_json::json!({"search": why}));
                Vec::new()
            }),
        );
        if found.is_empty() {
            notes.push(serde_json::json!({"search": "no photograph found"}));
        }
        let files: Vec<PathBuf> = found.iter().map(|(file, _)| file.clone()).collect();
        if !files.is_empty() {
            let topic = format!("Object: {what}\nCandidates: {}", files.len());
            if let Ok(pick) =
                ask(tools.look(recipe::PICK_SKILL, &topic, &files, &recipe::pick_schema()))
            {
                let chosen = recipe::passing(&pick, files.len()).and_then(|n| found.get(n));
                notes.push(serde_json::json!({"reference": match (chosen.is_some(), pick.get("score").and_then(Value::as_u64)) {
                        (true, Some(score)) if score >= recipe::GOOD_ENOUGH => "found",
                        (true, _) => "found, a partial view",
                        _ => "none found good enough",
                    },
                    "pick": pick, "page": chosen.map(|(_, f)| f.page.clone()), "licence": chosen.map(|(_, f)| f.licence.clone())}));
                reference = chosen.map(|(file, _)| file.clone());
            }
        }
    }
    if reference.is_none() {
        let server = after("--server").map_or("http://127.0.0.1:18788", String::as_str);
        let token = std::fs::read_to_string(home.join("api.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| v.get("token")?.as_str().map(str::to_owned))
            .unwrap_or_default();
        let drawn = out.join("drawn.png");
        match recipe::draw_reference(server, &token, what, &drawn) {
            Ok(()) => {
                notes.push(serde_json::json!({"reference": "drawn by the picture model, not a photograph"}));
                reference = Some(drawn);
            }
            Err(why) => notes.push(serde_json::json!({"reference": "none", "why": why})),
        }
    }

    // 2. The recipe, then rounds of build, look, correct.
    let schema = recipe::recipe_schema();
    let topic = format!("Object: {what}");
    let first = match &reference {
        Some(picture) => tools
            .look(
                recipe::RECIPE_SKILL,
                &topic,
                std::slice::from_ref(picture),
                &schema,
            )
            .or_else(|_| tools.write(recipe::RECIPE_SKILL, &topic, &schema)),
        None => tools.write(recipe::RECIPE_SKILL, &topic, &schema),
    };
    let mut current = recipe::clean_recipe(&ask(first)?)?;
    let script =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../helpers/film/recipe_build.py");
    let blender = std::env::var("BLENDER")
        .unwrap_or_else(|_| "/Applications/Blender.app/Contents/MacOS/Blender".to_owned());
    let file = out.join("recipe.json");
    let mut good = false;
    for round in 1..=rounds.max(1) {
        let text = serde_json::to_string_pretty(&current).map_err(|e| e.to_string())?;
        std::fs::write(&file, &text).map_err(|e| e.to_string())?;
        let views = out.join(format!("round{round}"));
        let ran = std::process::Command::new(&blender)
            .args(["-b", "--python"])
            .arg(&script)
            .arg("--")
            .arg(&file)
            .arg(&views)
            .output()
            .map_err(|e| format!("blender: {e}"))?;
        if !views.join("front.png").is_file() {
            return Err(format!(
                "the object was not rendered: {}",
                String::from_utf8_lossy(&ran.stderr)
            ));
        }
        let _ = std::fs::write(views.join("recipe.json"), &text);
        let mut pictures: Vec<PathBuf> = reference.iter().cloned().collect();
        pictures.extend(["front", "side", "above"].map(|v| views.join(format!("{v}.png"))));
        let measured = std::fs::read_to_string(views.join("measured.json")).unwrap_or_default();
        let topic = format!(
            "Object: {what}\nReference picture given: {}\nMeasured as built: {measured}\nRecipe: {current}",
            reference.is_some()
        );
        let Ok(review) = ask(tools.look(
            recipe::REVIEW_SKILL,
            &topic,
            &pictures,
            &recipe::review_schema(),
        )) else {
            notes.push(
                serde_json::json!({"round": round, "review": "no agent that can see: not checked"}),
            );
            break;
        };
        good = review.get("good").and_then(Value::as_bool) == Some(true);
        notes.push(serde_json::json!({"round": round, "good": good, "differences": review.get("differences")}));
        if good || round == rounds {
            break;
        }
        if let Some(better) = review
            .get("recipe")
            .and_then(|r| recipe::clean_recipe(r).ok())
        {
            current = better;
        }
    }
    // What the library needs to know to place it: its name, where it stands, its size.
    let place = after("--as").map_or("kerb", String::as_str);
    let name = after("--name")
        .cloned()
        .unwrap_or_else(|| recipe::search_words(what));
    let mut rounds_made: Vec<PathBuf> = std::fs::read_dir(&out)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().join("measured.json"))
        .filter(|p| p.is_file())
        .collect();
    rounds_made.sort();
    let size = rounds_made
        .last()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|m| m.get("size_m").cloned())
        .unwrap_or(Value::Null);
    let card = serde_json::json!({"name": name, "place": place, "size_m": size, "every_m": 22, "count": 2});
    std::fs::write(out.join("object.json"), card.to_string()).map_err(|e| e.to_string())?;
    let report = serde_json::json!({"object": what, "good": good, "notes": notes});
    std::fs::write(out.join("notes.json"), report.to_string()).map_err(|e| e.to_string())?;
    Ok(format!("{}\n{report}", file.display()))
}

/// Reviews and mends the colour of a rendered film: one frame of every shot is put in a contact
/// sheet, an agent that can see names what is wrong with the colour and gives a new grade, the
/// grade is tried on the same frames, and so on until it finds nothing wrong or the rounds are
/// spent. The grade is kept in `grade.json`, which `film assemble` applies, so no frame is
/// rendered again.
///
/// # Complexity
/// O(r) rounds of one look and one ffmpeg run each.
fn grade(args: &[String]) -> Result<String, String> {
    use sanggar_app::tools::{SystemTools, Tools};
    use sanggar_film::grade as colour;
    let out = PathBuf::from(args.get(1).ok_or("usage: film grade <out> [--rounds n]")?);
    let rounds = args
        .iter()
        .position(|a| a == "--rounds")
        .and_then(|i| args.get(i + 1))
        .and_then(|n| n.parse::<usize>().ok())
        .unwrap_or(3)
        .clamp(1, 5);
    let spec: Value = std::fs::read_to_string(out.join("resolved.json"))
        .map_err(|e| format!("{}: {e}", out.join("resolved.json").display()))
        .and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))?;
    let ids: Vec<String> = spec
        .get("shots")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|s| s.get("id")?.as_str().map(str::to_owned))
        .collect();
    let light = spec
        .pointer("/shots/0/light")
        .and_then(Value::as_str)
        .unwrap_or("golden");
    let frames = colour::middle_frames(&out, &ids);
    if frames.is_empty() {
        return Err("no rendered frames to grade: run film render first".to_owned());
    }
    let home = default_home().ok_or("no studio folder: set SANGGAR_HOME")?;
    let tools = SystemTools::find(&home);
    let folder = out.join("grade");
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    colour::sheet(
        &frames,
        &colour::Grade::default(),
        &folder.join("before.png"),
    )?;
    let measured = colour::measured(&frames);
    let mut current = std::fs::read_to_string(out.join("grade.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .map_or_else(colour::Grade::default, |v| colour::clean_grade(&v));
    let mut notes: Vec<Value> = Vec::new();
    let mut settled = false;
    for round in 1..=rounds {
        let sheet = folder.join(format!("round{round}.png"));
        colour::sheet(&frames, &current, &sheet)?;
        let topic = format!(
            "Light of the film: {light}\nThe grade applied in this picture: {}\nWhat the \
             frames measure before any grade (0 to 1):\n{measured}",
            colour::to_json(&current)
        );
        let raw = tools.look(
            colour::GRADE_SKILL,
            &topic,
            std::slice::from_ref(&sheet),
            &colour::review_schema(),
        )?;
        let answer: Value =
            serde_json::from_str(&raw).map_err(|e| format!("the colourist: {e}"))?;
        notes.push(serde_json::json!({"round": round, "shown": colour::to_json(&current), "answer": answer}));
        if answer.get("good") == Some(&Value::Bool(true)) {
            settled = true;
            break;
        }
        current = colour::clean_grade(answer.get("grade").unwrap_or(&Value::Null));
    }
    std::fs::write(
        out.join("grade.json"),
        colour::to_json(&current).to_string(),
    )
    .map_err(|e| e.to_string())?;
    colour::sheet(&frames, &current, &folder.join("after.png"))?;
    std::fs::write(
        folder.join("notes.json"),
        serde_json::to_string_pretty(&notes).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(format!(
        "{} after {} round(s); grade kept in {}, before and after in {}",
        if settled {
            "the colour is good"
        } else {
            "the rounds are spent"
        },
        notes.len(),
        out.join("grade.json").display(),
        folder.display()
    ))
}

/// Renders one still of each of `ids` into `folder`, through Blender.
///
/// # Complexity
/// O(s) stills; Blender dominates.
fn stills(out: &Path, folder: &Path, ids: &[String]) -> Result<Vec<PathBuf>, String> {
    let blender = std::env::var("BLENDER")
        .unwrap_or_else(|_| "/Applications/Blender.app/Contents/MacOS/Blender".to_owned());
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../helpers/film/render_spec.py");
    let done = std::process::Command::new(blender)
        .args(["-b", "--python"])
        .arg(script)
        .arg("--")
        .arg(out.join("resolved.json"))
        .arg(folder)
        .args(ids)
        .args(["--still", "--size", "540x960"])
        .output()
        .map_err(|e| format!("Blender did not start: {e}"))?;
    if !done.status.success() {
        return Err("Blender could not render the stills".to_owned());
    }
    Ok(ids
        .iter()
        .map(|id| folder.join(format!("{id}.png")))
        .collect())
}

/// Shoots every shot of a film again until it shows what its narration names: one still per
/// shot, an agent that can see judges the composition and answers camera moves, the moves are
/// applied to `resolved.json` (the first state is kept as `resolved.before-shoot.json`), and
/// only the shots that were not right are rendered again. The shots no move could mend are
/// listed with what the scene lacks.
///
/// # Complexity
/// O(r) rounds of one look and a render of the shots not yet right.
fn shoot(args: &[String]) -> Result<String, String> {
    use sanggar_app::tools::{SystemTools, Tools};
    use sanggar_film::shoot as camera;
    let out = PathBuf::from(args.get(1).ok_or("usage: film shoot <out> [--rounds n]")?);
    let rounds = args
        .iter()
        .position(|a| a == "--rounds")
        .and_then(|i| args.get(i + 1))
        .and_then(|n| n.parse::<usize>().ok())
        .unwrap_or(3)
        .clamp(1, 5);
    let path = out.join("resolved.json");
    let read = || -> Result<Value, String> {
        std::fs::read_to_string(&path)
            .map_err(|e| format!("{}: {e}", path.display()))
            .and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))
    };
    let mut spec = read()?;
    let first = out.join("resolved.before-shoot.json");
    if !first.exists() {
        std::fs::copy(&path, &first).map_err(|e| e.to_string())?;
    }
    let ids: Vec<String> = spec
        .get("shots")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|s| s.get("id")?.as_str().map(str::to_owned))
        .collect();
    let home = default_home().ok_or("no studio folder: set SANGGAR_HOME")?;
    let tools = SystemTools::find(&home);
    let folder = out.join("shoot");
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let mut again = ids.clone();
    let mut best: std::collections::HashMap<String, (i64, Value)> =
        std::collections::HashMap::new();
    let mut log: Vec<Value> = Vec::new();
    let mut open: Vec<Value> = Vec::new();
    for round in 1..=rounds {
        let round_folder = folder.join(format!("round{round}"));
        stills(&out, &round_folder, &again)?;
        // Every shot is shown each round, the ones not shot again with their last still.
        let pictures: Vec<PathBuf> = ids
            .iter()
            .map(|id| {
                let fresh = round_folder.join(format!("{id}.png"));
                if fresh.exists() {
                    fresh
                } else {
                    (1..round)
                        .rev()
                        .map(|r| folder.join(format!("round{r}/{id}.png")))
                        .find(|p| p.exists())
                        .unwrap_or(fresh)
                }
            })
            .collect();
        // One picture, one question: a shot cannot be skipped.
        let mut answers: Vec<(String, Value)> = Vec::new();
        for (id, picture) in ids.iter().zip(&pictures) {
            let shot = spec
                .get("shots")
                .and_then(Value::as_array)
                .and_then(|all| {
                    all.iter()
                        .find(|s| s.get("id").and_then(Value::as_str) == Some(id))
                })
                .cloned()
                .unwrap_or(Value::Null);
            let raw = tools.look(
                camera::SHOOT_SKILL,
                &camera::brief(&shot),
                std::slice::from_ref(picture),
                &camera::review_schema(),
            )?;
            let said: Value = serde_json::from_str(&raw)
                .map_err(|e| format!("the director of photography: {e}"))?;
            answers.push((id.clone(), said));
        }
        // What each shot looks like now is kept if it is the best so far.
        for (id, said) in &answers {
            let now = spec
                .get("shots")
                .and_then(Value::as_array)
                .and_then(|all| {
                    all.iter()
                        .find(|s| s.get("id").and_then(Value::as_str) == Some(id))
                })
                .and_then(|s| s.get("camera").cloned());
            let score = camera::score_of(said);
            if let Some(cam) = now
                && best.get(id).is_none_or(|(top, _)| score > *top)
            {
                best.insert(id.clone(), (score, cam));
            }
        }
        let with_id = |(id, said): &(String, Value)| {
            let mut item = said.clone();
            if let Some(fields) = item.as_object_mut() {
                fields.insert("id".to_owned(), serde_json::json!(id));
            }
            item
        };
        let answer: Vec<Value> = answers.iter().map(with_id).collect();
        open = answers
            .iter()
            .filter(|(_, s)| camera::score_of(s) < camera::GOOD)
            .map(with_id)
            .collect();
        log.push(serde_json::json!({"round": round, "answer": answer}));
        // The last round only judges: a move that is not looked at again is not applied.
        let moves: Vec<(String, camera::Move)> = if round == rounds {
            Vec::new()
        } else {
            answers
                .iter()
                .filter_map(|(id, s)| Some((id.clone(), camera::move_for(s)?)))
                .collect()
        };
        if moves.is_empty() {
            again.clear();
            break;
        }
        again.clear();
        if let Some(shots) = spec.get_mut("shots").and_then(Value::as_array_mut) {
            for shot in shots {
                let id = shot
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let Some((_, by)) = moves.iter().find(|(m, _)| *m == id) else {
                    continue;
                };
                let moved = shot.get_mut("camera").is_some_and(|c| camera::apply(c, by));
                if moved {
                    again.push(id);
                }
            }
        }
        std::fs::write(
            &path,
            serde_json::to_string_pretty(&spec).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        if again.is_empty() {
            break;
        }
    }
    // The camera of the best-scoring try stays, which may be the one the shot began with.
    if let Some(shots) = spec.get_mut("shots").and_then(Value::as_array_mut) {
        for shot in shots {
            let id = shot
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            if let (Some((_, cam)), Some(fields)) = (best.get(&id), shot.as_object_mut()) {
                fields.insert("camera".to_owned(), cam.clone());
            }
        }
    }
    std::fs::write(
        &path,
        serde_json::to_string_pretty(&spec).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    std::fs::write(
        folder.join("notes.json"),
        serde_json::to_string_pretty(&log).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let left: Vec<String> = open
        .iter()
        .filter_map(|s| {
            Some(format!(
                "{}: {} {}",
                s.get("id")?.as_str()?,
                s.get("problem").and_then(Value::as_str).unwrap_or(""),
                s.get("fix_in_scene").and_then(Value::as_str).unwrap_or("")
            ))
        })
        .collect();
    Ok(if left.is_empty() {
        format!(
            "every shot shows what it names; notes in {}",
            folder.display()
        )
    } else {
        format!(
            "{} shot(s) still wrong after {} round(s):\n{}",
            left.len(),
            log.len(),
            left.join("\n")
        )
    })
}

/// The stages of `film make`, in order, as shown to whoever waits.
const STAGES: [&str; 6] = [
    "Directing the film and finding what it needs",
    "Fetching the map and recording the voice",
    "Checking every shot's composition",
    "Rendering the pictures",
    "Reviewing the colour",
    "Cutting the film",
];

/// Says how far `film make` has come, in `<out>/progress.json`, for a page or a tool to read.
///
/// # Complexity
/// O(1).
fn progress(out: &Path, state: &str, stage: usize, note: &str) {
    let _ = std::fs::create_dir_all(out);
    let line = serde_json::json!({
        "state": state, "stage": stage, "of": STAGES.len(),
        "what": STAGES.get(stage.saturating_sub(1)).copied().unwrap_or(""), "note": note,
    });
    let _ = std::fs::write(out.join("progress.json"), line.to_string());
}

/// `film make "<request>" <out>`: the whole place film in one go: direct, place, resolve (the
/// voice of this Mac), shoot, render, grade and assemble. `<out>/progress.json` tells how far
/// it has come and `<out>/film.mp4` is the result.
///
/// # Complexity
/// O(s) shots; rendering dominates.
fn make(args: &[String]) -> Result<String, String> {
    let (request, out) = match (args.get(1), args.get(2)) {
        (Some(r), Some(o)) => (r.clone(), PathBuf::from(o)),
        _ => return Err("usage: film make \"<request>\" <out>".to_owned()),
    };
    let text = |s: &str| s.to_owned();
    let spec = out.join("spec.json").display().to_string();
    let folder = out.display().to_string();
    let go = |stage: usize| -> Result<String, String> {
        progress(&out, "working", stage, "");
        match stage {
            1 => direct(&["direct".into(), request.clone(), folder.clone()]),
            2 => sanggar_film::cli::run(&[text("resolve"), spec.clone(), folder.clone()]),
            3 => shoot(&[text("shoot"), folder.clone(), text("--rounds"), text("2")]),
            4 => sanggar_film::cli::run(&[text("render"), folder.clone()]),
            5 => grade(&[text("grade"), folder.clone(), text("--rounds"), text("2")]),
            _ => sanggar_film::cli::run(&[text("assemble"), folder.clone()]),
        }
    };
    let mut said = String::new();
    for stage in 1..=STAGES.len() {
        match go(stage) {
            // The gate and the colourist only advise: a film that is not perfect is still a film.
            Err(why) if stage == 3 || stage == 5 => said = format!("{said}\n{why}"),
            Err(why) => {
                progress(&out, "failed", stage, &why);
                return Err(why);
            }
            Ok(note) => said = format!("{said}\n{note}"),
        }
    }
    progress(&out, "done", STAGES.len(), "");
    Ok(format!("{}{said}", out.join("film.mp4").display()))
}

/// Runs a film command and prints what it made.
///
/// # Complexity
/// O(n) in the work asked; see `sanggar_film::cli::run`.
fn film(args: Vec<String>) -> Result<(), String> {
    let said = match args.first().map(String::as_str) {
        Some("direct") => direct(&args)?,
        Some("object") => object(&args)?,
        Some("grade") => grade(&args)?,
        Some("shoot") => shoot(&args)?,
        Some("make") => make(&args)?,
        _ => sanggar_film::cli::run(&args)?,
    };
    writeln!(io::stdout(), "{said}").map_err(|e| e.to_string())
}

/// Picks the subcommand.
///
/// # Complexity
/// O(n) in the arguments, plus the cost of the subcommand.
fn main() -> ExitCode {
    let mut args = std::env::args().skip(1).peekable();
    let outcome = match args.peek().map(String::as_str) {
        Some("serve") => args::parse_serve(args.skip(1), default_home()).and_then(serve),
        Some("mcp") => speak_mcp(),
        Some("film") => film(args.skip(1).collect()),
        _ => args::parse(args).and_then(generate),
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            let _ = writeln!(io::stderr(), "{message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_names_the_stage_and_what_it_is_for_whoever_waits() {
        let out = std::env::temp_dir().join(format!("sanggar_make_{}", std::process::id()));
        progress(&out, "working", 3, "");
        let said: Value = std::fs::read_to_string(out.join("progress.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or(Value::Null);
        assert_eq!(said.get("stage"), Some(&serde_json::json!(3)));
        assert_eq!(said.get("of"), Some(&serde_json::json!(STAGES.len())));
        assert_eq!(said.get("what"), Some(&serde_json::json!(STAGES[2])));
        progress(&out, "failed", 99, "no map");
        let end = std::fs::read_to_string(out.join("progress.json")).unwrap_or_default();
        assert!(end.contains("\"failed\"") && end.contains("no map"));
        let _ = std::fs::remove_dir_all(&out);
    }
}
