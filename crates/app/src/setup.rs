//! What the studio needs on a machine, what is there already and fetching the rest. Nothing is
//! fetched until the person asks for it, one thing at a time, and each can say how far it is.

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use sanggar_models::download::{self, fetch};
use sanggar_models::manifest::{ENGINE, Manifest, parse};
use serde::Serialize;

/// The writing model fetched when Ollama has none.
pub const WRITER: &str = "gemma4:12b-it-q4_K_M";
/// Its size, for the person to decide.
const WRITER_SIZE: u64 = 8_000_000_000;
/// About what the voice program takes on disk.
const SPEECH_SIZE: u64 = 700_000_000;
/// About what the shape program takes on disk.
const SHAPE_SIZE: u64 = 1_100_000_000;
/// Disk left free beyond what is fetched.
const SPARE: u64 = 2_000_000_000;

/// How the writing agent stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Writer {
    /// Ollama does not answer.
    NoOllama,
    /// Ollama runs and has no model that can write.
    NoModel,
    /// This model writes.
    Model(String),
}

/// What setup asks of the machine.
pub trait Host: Send + Sync {
    /// A program, if it is installed: `engine` is looked for where the studio was told.
    ///
    /// # Complexity
    /// O(1).
    fn program(&self, name: &str) -> Option<PathBuf>;
    /// How the writing agent stands.
    ///
    /// # Complexity
    /// O(m) for m installed models.
    fn writer(&self) -> Writer;
    /// Has Ollama fetch a model; `progress` gets bytes had and expected and returns `false`
    /// to stop.
    ///
    /// # Complexity
    /// O(b) in the bytes fetched.
    fn pull(&self, model: &str, progress: &mut dyn FnMut(u64, u64) -> bool) -> Result<(), String>;
    /// Whether the voice program is installed.
    ///
    /// # Complexity
    /// O(1).
    fn speech_ready(&self) -> bool;
    /// Installs the voice program with `python`; `going` returns `false` to stop.
    ///
    /// # Complexity
    /// O(b) in the bytes fetched.
    fn install_speech(&self, python: &Path, going: &dyn Fn() -> bool) -> Result<(), String>;
    /// Whether the shape program is installed.
    ///
    /// # Complexity
    /// O(1).
    fn shape_ready(&self) -> bool {
        false
    }
    /// Installs the shape program with `python`; `going` returns `false` to stop.
    ///
    /// # Complexity
    /// O(b) in the bytes fetched.
    fn install_shape(&self, _python: &Path, _going: &dyn Fn() -> bool) -> Result<(), String> {
        Err("cannot install here".to_owned())
    }
    /// Whether a part is already provided some other way, such as an install script that
    /// points at models kept elsewhere.
    ///
    /// # Complexity
    /// O(1).
    fn provided(&self, _id: &str) -> bool {
        false
    }
    /// Where a fetched picture engine would be used from; `None` when this machine cannot
    /// run the one on offer, or the studio was told to use another.
    ///
    /// # Complexity
    /// O(1).
    fn engine_slot(&self) -> Option<PathBuf> {
        None
    }
    /// Unpacks the fetched engine `archive` into `folder`.
    ///
    /// # Complexity
    /// O(b) in its size.
    fn unpack_engine(&self, _archive: &Path, _folder: &Path) -> Result<(), String> {
        Err("cannot unpack here".to_owned())
    }
    /// Whether the photo cutter can be compiled here.
    ///
    /// # Complexity
    /// O(1).
    fn can_build(&self) -> bool {
        false
    }
    /// Compiles the photo cutter; `going` returns `false` to stop.
    ///
    /// # Complexity
    /// O(1): one small source file.
    fn build_cutter(&self, _going: &dyn Fn() -> bool) -> Result<(), String> {
        Err("cannot build here".to_owned())
    }
    /// Bytes free on the disk holding `folder`, if it can be told.
    ///
    /// # Complexity
    /// O(1).
    fn free(&self, folder: &Path) -> Option<u64>;
}

/// One thing the studio needs, and how it stands.
#[derive(Debug, Clone, Serialize)]
pub struct Part {
    /// Its key.
    pub id: &'static str,
    /// Its name.
    pub name: &'static str,
    /// The features that need it.
    pub for_what: &'static str,
    /// Whether the studio is of little use without it.
    pub essential: bool,
    /// Whether it is there.
    pub ready: bool,
    /// Whether the studio can fetch it when asked.
    pub installable: bool,
    /// Bytes still to be fetched.
    pub size: u64,
    /// What the person has to do themselves, when the studio cannot.
    pub how: String,
    /// Bytes had and expected while it is being fetched; `(0, 0)` when unknown.
    pub progress: Option<(u64, u64)>,
    /// Whether it waits for another to finish.
    pub queued: bool,
    /// Why the last attempt failed.
    pub error: Option<String>,
}

/// What is being fetched and what waits.
#[derive(Default)]
struct Work {
    now: Option<(&'static str, u64, u64)>,
    waiting: VecDeque<&'static str>,
    failed: BTreeMap<&'static str, String>,
    stop: bool,
    running: bool,
}

/// A part that is a set of model files.
struct Files {
    id: &'static str,
    /// Each manifest with the folder its files go in.
    sets: Vec<(Manifest, PathBuf)>,
}

/// The parts of the studio.
#[derive(Clone)]
pub struct Setup(Arc<Inner>);

/// What the fetching thread and the studio share.
struct Inner {
    files: Vec<Files>,
    host: Box<dyn Host>,
    /// Held while anything is fetched, so two never write one file.
    downloads: Arc<Mutex<()>>,
    work: Mutex<Work>,
}

/// A lock that a panic elsewhere does not make unusable.
///
/// # Complexity
/// O(1).
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The names, uses and importance of the parts, in the order they are shown.
const PARTS: [(&str, &str, &str, bool); 15] = [
    (
        "engine",
        "Picture engine (sd-server)",
        "pictures and video",
        true,
    ),
    ("ffmpeg", "ffmpeg", "every finished video", true),
    (
        "pictures",
        "Picture models",
        "Image & clip, ads, anime, story",
        true,
    ),
    ("video", "Video models", "moving clips, story video", false),
    ("python", "Python 3.10 or newer", "the voice", false),
    ("speech", "Voice program", "narration", false),
    ("voice", "Voice model", "narration", false),
    (
        "timing",
        "Word timing model",
        "captions that follow the voice",
        false,
    ),
    (
        "shape",
        "Shape program",
        "3D things made from a picture",
        false,
    ),
    (
        "shapemodel",
        "Shape model",
        "3D things made from a picture",
        false,
    ),
    ("cutter", "Photo cutter", "product ads", false),
    ("blender", "Blender", "3D explainers", false),
    (
        "chrome",
        "Google Chrome",
        "the closing card of a story",
        false,
    ),
    ("node", "Node", "the closing card of a story", false),
    (
        "writer",
        "Writing agent",
        "writing a video from a topic",
        false,
    ),
];

impl Setup {
    /// A setup that fetches model files into the folders given for `pictures`, `video`,
    /// `voice` and `timing`.
    ///
    /// # Complexity
    /// O(1).
    pub fn new(
        files: Vec<(&'static str, Vec<(Manifest, PathBuf)>)>,
        host: Box<dyn Host>,
        downloads: Arc<Mutex<()>>,
    ) -> Self {
        let files = files
            .into_iter()
            .map(|(id, sets)| Files { id, sets })
            .collect();
        Self(Arc::new(Inner {
            files,
            host,
            downloads,
            work: Mutex::default(),
        }))
    }

    /// Every part and how it stands now.
    ///
    /// # Complexity
    /// O(f) in the number of model files.
    pub fn parts(&self) -> Vec<Part> {
        let writer = self.0.host.writer();
        PARTS
            .iter()
            .map(|&(id, name, for_what, essential)| {
                let mut part = Part {
                    id,
                    name,
                    for_what,
                    essential,
                    ready: false,
                    installable: false,
                    size: 0,
                    how: String::new(),
                    progress: None,
                    queued: false,
                    error: None,
                };
                self.judge(&mut part, &writer);
                let work = lock(&self.0.work);
                part.progress = work.now.filter(|now| now.0 == id).map(|now| (now.1, now.2));
                part.queued = work.waiting.contains(&id);
                part.error = work.failed.get(id).cloned();
                part
            })
            .collect()
    }

    /// Fills in whether a part is there and, if not, how to get it.
    ///
    /// # Complexity
    /// O(f) in the number of its files.
    fn judge(&self, part: &mut Part, writer: &Writer) {
        let host = &self.0.host;
        if host.provided(part.id) {
            part.ready = true;
            return;
        }
        if let Some(files) = self.0.files.iter().find(|f| f.id == part.id) {
            part.size = files
                .sets
                .iter()
                .flat_map(|(manifest, dir)| manifest.missing(dir))
                .map(|file| file.size)
                .sum();
            part.ready = part.size == 0;
            part.installable = !part.ready;
            return;
        }
        if part.id == "engine" && host.program("engine").is_none() && host.engine_slot().is_some() {
            part.installable = true;
            part.size = self
                .engine()
                .map_or(0, |m| m.files.iter().map(|f| f.size).sum());
            return;
        }
        if part.id == "cutter" && host.program("cutter").is_none() && host.can_build() {
            part.installable = true;
            return;
        }
        let (ready, how) = match part.id {
            "speech" => {
                let ready = host.speech_ready();
                part.installable = !ready && host.program("python").is_some();
                part.size = if ready { 0 } else { SPEECH_SIZE };
                (ready, "Install Python first.")
            }
            "shape" => {
                let ready = host.shape_ready();
                part.installable = !ready && host.program("python").is_some();
                part.size = if ready { 0 } else { SHAPE_SIZE };
                (ready, "Install Python first.")
            }
            "writer" => match writer {
                Writer::Model(_) => (true, ""),
                Writer::NoModel => {
                    part.installable = true;
                    part.size = WRITER_SIZE;
                    (false, "")
                }
                Writer::NoOllama => (
                    false,
                    "Install Ollama from https://ollama.com and open it, then check again.",
                ),
            },
            name => (
                host.program(name).is_some(),
                match name {
                    "engine" => {
                        "The ready-made engine needs macOS 26 or newer on Apple silicon. Otherwise build https://github.com/leejet/stable-diffusion.cpp and start Sanggar with --engine."
                    }
                    "ffmpeg" => "Run: brew install ffmpeg",
                    "python" => "Run: brew install python",
                    "cutter" => {
                        "Run: xcode-select --install (Apple's developer tools), then check again."
                    }
                    "blender" => "Install Blender in Applications from https://www.blender.org",
                    "chrome" => "Install Chrome in Applications from https://www.google.com/chrome",
                    "node" => "Run: brew install node",
                    _ => "",
                },
            ),
        };
        part.ready = ready;
        if !ready && !part.installable {
            how.clone_into(&mut part.how);
        }
    }

    /// The name of what is being fetched, with bytes had and expected.
    ///
    /// # Complexity
    /// O(1).
    pub fn fetching(&self) -> Option<(&'static str, u64, u64)> {
        let (id, have, total) = lock(&self.0.work).now?;
        let name = PARTS.iter().find(|p| p.0 == id)?.1;
        Some((name, have, total))
    }

    /// The engine on offer.
    ///
    /// # Complexity
    /// O(n) in the size of its manifest.
    fn engine(&self) -> Result<Manifest, String> {
        parse(ENGINE)
    }

    /// Fetches the engine's archive and unpacks it where it is used from.
    ///
    /// # Complexity
    /// O(b) in the bytes fetched.
    fn fetch_engine(&self) -> Result<(), String> {
        let folder = self
            .0
            .host
            .engine_slot()
            .ok_or("this machine cannot run the engine on offer")?;
        self.fetch_files(&[(self.engine()?, folder.clone())])?;
        let archive = folder.join("sd-server.zip");
        self.0.host.unpack_engine(&archive, &folder)?;
        // The archive has served; keeping it would only take room.
        let _ = std::fs::remove_file(archive);
        Ok(())
    }

    /// Asks for a part to be fetched; it waits its turn.
    ///
    /// # Complexity
    /// O(f) in the number of files.
    pub fn install(&self, id: &str) -> Result<(), String> {
        let part = self
            .parts()
            .into_iter()
            .find(|p| p.id == id)
            .ok_or("nothing by that name")?;
        if !part.installable {
            return Err("the studio cannot fetch this one".to_owned());
        }
        let mut work = lock(&self.0.work);
        work.failed.remove(part.id);
        if work.now.is_some_and(|now| now.0 == part.id) || work.waiting.contains(&part.id) {
            return Ok(());
        }
        work.waiting.push_back(part.id);
        if !work.running {
            work.running = true;
            let this = self.clone();
            std::thread::Builder::new()
                .name("sanggar-setup".to_owned())
                .spawn(move || this.fetch_all())
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// Stops fetching a part, or takes it out of the line. What arrived is kept.
    ///
    /// # Complexity
    /// O(p) in the parts waiting.
    pub fn cancel(&self, id: &str) {
        let mut work = lock(&self.0.work);
        work.waiting.retain(|waiting| *waiting != id);
        if work.now.is_some_and(|now| now.0 == id) {
            work.stop = true;
        }
    }

    /// Fetches what waits, one after another.
    ///
    /// # Complexity
    /// O(b) in the bytes fetched.
    fn fetch_all(&self) {
        loop {
            let id = {
                let mut work = lock(&self.0.work);
                let Some(id) = work.waiting.pop_front() else {
                    work.running = false;
                    work.now = None;
                    return;
                };
                work.stop = false;
                work.now = Some((id, 0, 0));
                id
            };
            let outcome = self.fetch_one(id);
            let mut work = lock(&self.0.work);
            if let Err(why) = outcome
                && !work.stop
            {
                work.failed.insert(id, why);
            }
            work.now = None;
        }
    }

    /// Notes how far the part being fetched is; `false` once it should stop.
    ///
    /// # Complexity
    /// O(1).
    fn note(&self, have: u64, total: u64) -> bool {
        let mut work = lock(&self.0.work);
        if let Some(now) = &mut work.now {
            now.1 = have;
            now.2 = total;
        }
        !work.stop
    }

    /// Refuses to start what the disk cannot hold.
    ///
    /// # Complexity
    /// O(1).
    fn room_on_disk(&self, folder: &Path, size: u64) -> Result<(), String> {
        match self.0.host.free(folder) {
            Some(free) if free < size.saturating_add(SPARE) => Err(format!(
                "not enough disk space: {} GB needed, {} GB free",
                (size + SPARE).div_ceil(1_000_000_000),
                free / 1_000_000_000
            )),
            _ => Ok(()),
        }
    }

    /// Fetches one part.
    ///
    /// # Complexity
    /// O(b) in the bytes fetched.
    fn fetch_one(&self, id: &str) -> Result<(), String> {
        let host = &self.0.host;
        if id == "speech" {
            let python = host.program("python").ok_or("Python is not installed")?;
            return host.install_speech(&python, &|| !lock(&self.0.work).stop);
        }
        if id == "shape" {
            let python = host.program("python").ok_or("Python is not installed")?;
            return host.install_shape(&python, &|| !lock(&self.0.work).stop);
        }
        if id == "writer" {
            return host.pull(WRITER, &mut |have, total| self.note(have, total));
        }
        if id == "engine" {
            return self.fetch_engine();
        }
        if id == "cutter" {
            return host.build_cutter(&|| !lock(&self.0.work).stop);
        }
        let files = self
            .0
            .files
            .iter()
            .find(|f| f.id == id)
            .ok_or("nothing by that name")?;
        self.fetch_files(&files.sets)
    }

    /// Fetches what the manifests miss into their folders.
    ///
    /// # Complexity
    /// O(b) in the bytes fetched.
    fn fetch_files(&self, sets: &[(Manifest, PathBuf)]) -> Result<(), String> {
        let _one = lock(&self.0.downloads);
        let missing: Vec<_> = sets
            .iter()
            .flat_map(|(manifest, dir)| manifest.missing(dir).into_iter().map(move |f| (f, dir)))
            .collect();
        let total: u64 = missing.iter().map(|(file, _)| file.size).sum();
        let mut done = 0;
        for (file, dir) in missing {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            self.room_on_disk(dir, total - done)?;
            fetch(file, dir, &mut |have| self.note(done + have, total)).map_err(|e| match e {
                download::Error::Network(why) => {
                    format!("the download broke off ({why}); try again, it continues")
                }
                download::Error::Corrupt => "a file arrived damaged; try again".to_owned(),
                other => format!("{other:?}"),
            })?;
            done += file.size;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::time::Duration;

    use sanggar_models::manifest::ModelFile;

    use super::*;

    #[derive(Default)]
    struct Fake {
        free: Option<u64>,
        pulled: Arc<Mutex<Vec<String>>>,
    }

    impl Host for Fake {
        fn program(&self, name: &str) -> Option<PathBuf> {
            (!["blender", "chrome"].contains(&name)).then(|| PathBuf::from(name))
        }
        fn writer(&self) -> Writer {
            if lock(&self.pulled).is_empty() {
                Writer::NoModel
            } else {
                Writer::Model(WRITER.to_owned())
            }
        }
        fn pull(
            &self,
            model: &str,
            progress: &mut dyn FnMut(u64, u64) -> bool,
        ) -> Result<(), String> {
            assert!(progress(5, 10));
            lock(&self.pulled).push(model.to_owned());
            Ok(())
        }
        fn speech_ready(&self) -> bool {
            false
        }
        fn provided(&self, id: &str) -> bool {
            id == "timing"
        }
        fn install_speech(&self, _: &Path, _: &dyn Fn() -> bool) -> Result<(), String> {
            Err("pip said no".to_owned())
        }
        fn free(&self, _: &Path) -> Option<u64> {
            self.free
        }
    }

    fn voice(dir: &Path, size: u64) -> Vec<(&'static str, Vec<(Manifest, PathBuf)>)> {
        let manifest = Manifest {
            id: "voice".into(),
            folder: None,
            name: "Voice".into(),
            files: vec![ModelFile {
                name: "v.bin".into(),
                url: "http://127.0.0.1:1/v.bin".into(),
                size,
                sha256: "0".repeat(64),
            }],
        };
        vec![("voice", vec![(manifest, dir.to_owned())])]
    }

    fn part(setup: &Setup, id: &str) -> Part {
        setup.parts().into_iter().find(|p| p.id == id).unwrap()
    }

    fn settled(setup: &Setup, id: &str) -> Part {
        for _ in 0..500 {
            let found = part(setup, id);
            // Just after `install` the part may not be queued yet, so wait for an outcome.
            let ended = found.ready || found.error.is_some();
            if found.progress.is_none() && !found.queued && ended {
                return found;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        part(setup, id)
    }

    #[test]
    fn the_closing_card_parts_are_optional_and_say_how_to_get_them() {
        let dir = std::env::temp_dir().join(format!("sanggar-setup-card-{}", std::process::id()));
        let setup = Setup::new(voice(&dir, 7), Box::new(Fake::default()), Arc::default());
        for name in ["chrome", "node"] {
            let found = part(&setup, name);
            assert!(!found.essential, "{name} is optional");
        }
        assert!(part(&setup, "chrome").how.contains("Chrome"));
    }

    #[test]
    fn says_what_is_there_and_how_to_get_the_rest() {
        let dir = std::env::temp_dir().join(format!("sanggar-setup-{}", std::process::id()));
        let setup = Setup::new(voice(&dir, 7), Box::new(Fake::default()), Arc::default());
        assert!(part(&setup, "engine").ready);
        assert!(part(&setup, "cutter").ready);
        let blender = part(&setup, "blender");
        assert!(!blender.ready && !blender.installable);
        assert!(blender.how.contains("blender.org"));
        let model = part(&setup, "voice");
        assert!(model.installable && model.size == 7);
        assert!(setup.install("blender").is_err());
        let chrome = part(&setup, "chrome");
        assert!(!chrome.ready && !chrome.installable && chrome.how.contains("google.com/chrome"));
        assert!(part(&setup, "node").ready);
        assert!(part(&setup, "timing").ready, "provided elsewhere");
        assert!(setup.install("nothing").is_err());

        setup.install("writer").unwrap();
        assert!(settled(&setup, "writer").ready);
        setup.install("speech").unwrap();
        assert_eq!(
            settled(&setup, "speech").error.as_deref(),
            Some("pip said no")
        );
        setup.install("voice").unwrap();
        let broken = settled(&setup, "voice");
        assert!(!broken.ready && broken.error.unwrap().contains("try again"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_missing_engine_is_offered_only_where_it_can_run() {
        struct NoEngine(Option<PathBuf>);
        impl Host for NoEngine {
            fn program(&self, _: &str) -> Option<PathBuf> {
                None
            }
            fn writer(&self) -> Writer {
                Writer::NoOllama
            }
            fn pull(&self, _: &str, _: &mut dyn FnMut(u64, u64) -> bool) -> Result<(), String> {
                Ok(())
            }
            fn speech_ready(&self) -> bool {
                false
            }
            fn install_speech(&self, _: &Path, _: &dyn Fn() -> bool) -> Result<(), String> {
                Ok(())
            }
            fn engine_slot(&self) -> Option<PathBuf> {
                self.0.clone()
            }
            fn free(&self, _: &Path) -> Option<u64> {
                None
            }
        }
        let offered = Setup::new(
            Vec::new(),
            Box::new(NoEngine(Some("/x".into()))),
            Arc::default(),
        );
        let engine = part(&offered, "engine");
        assert!(engine.installable && engine.size == 48_012_805);
        let refused = Setup::new(Vec::new(), Box::new(NoEngine(None)), Arc::default());
        let engine = part(&refused, "engine");
        assert!(!engine.installable && engine.how.contains("macOS 26"));
    }

    #[test]
    fn a_full_disk_is_said_before_anything_is_fetched() {
        let dir = std::env::temp_dir().join(format!("sanggar-full-{}", std::process::id()));
        let host = Fake {
            free: Some(1_000_000_000),
            ..Fake::default()
        };
        let setup = Setup::new(voice(&dir, 3_000_000_000), Box::new(host), Arc::default());
        setup.install("voice").unwrap();
        let why = settled(&setup, "voice").error.unwrap();
        assert!(why.contains("5 GB needed, 1 GB free"), "{why}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
