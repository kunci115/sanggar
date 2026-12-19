//! Accepts jobs and runs them one at a time on a background thread.

use std::fs::File;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use sanggar_ad::frame::{MASTER, OUTPUT};
use sanggar_core::estimate::{Sample, estimate};
use sanggar_core::job::{Failure, Kind, Request, State};
use sanggar_core::queue::{JobId, JobQueue};
use sanggar_engine::runner::{Backend, Host, run};
use sanggar_media::file::write_atomically;
use sanggar_media::metadata::embed;
use sanggar_models::download::{self, fetch};
use sanggar_models::manifest::{Manifest, SHAPE, TIMING, VOICE, parse};
use sanggar_store::queue::{Job, SqliteQueue};

use crate::ads::Ads;
use crate::cloudclips::CloudClips;
use crate::comics::Comics;
use crate::explainers::{Drawer, Explainers};
use crate::layout::Layout;
use crate::machine::{Machine, unpack};
use crate::places::Places;
use crate::publisher::{Account, Publisher};
use crate::room::Room;
use crate::setup::Setup;
use crate::stories::Stories;
use crate::tools::{SystemTools, Tools};

/// Why the studio refused or failed.
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// Another instance uses the same folder.
    AlreadyRunning,
    /// The request is not acceptable.
    Invalid(String),
    /// No such job, or it already ended.
    NotRunnable,
    /// Disk or database trouble.
    Storage(String),
}

/// A download in progress.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Download {
    /// File being fetched.
    pub file: String,
    /// Bytes present.
    pub have: u64,
    /// Bytes expected.
    pub total: u64,
}

/// The models behind each kind of job.
pub struct Catalog {
    /// Stills; its files live in the model folder.
    pub still: Manifest,
    /// Videos; its files live in their own folder.
    pub video: Option<Manifest>,
    /// Videos that start from a picture.
    pub animate: Option<Manifest>,
}

impl From<Manifest> for Catalog {
    /// Stills only.
    ///
    /// # Complexity
    /// O(1).
    fn from(still: Manifest) -> Self {
        Self {
            still,
            video: None,
            animate: None,
        }
    }
}

/// A running studio. Dropping it stops the engine and leaves unfinished work for next time.
pub struct Studio {
    /// Held while a download is encoded.
    exporting: Mutex<()>,
    ads: Ads,
    stories: Stories,
    comics: Comics,
    places: Places,
    clips: CloudClips,
    explainers: Explainers,
    publisher: Arc<Publisher>,
    tools: SystemTools,
    setup: Setup,
    engine: Arc<OnceLock<PathBuf>>,
    layout: Layout,
    queue: Mutex<SqliteQueue>,
    shared: Arc<Shared>,
    worker: Mutex<Option<JoinHandle<()>>>,
    /// Held for as long as the studio lives.
    _instance: File,
}

/// What the studio and its worker both touch.
#[derive(Default)]
struct Shared {
    control: Mutex<Control>,
    wake: Condvar,
    /// Shared with the voice, the agent and the 3D program.
    room: Arc<Room>,
    /// Held while model files are fetched, so a job and Setup never write one file.
    downloads: Arc<Mutex<()>>,
}

#[derive(Default)]
struct Control {
    quitting: bool,
    running: Option<JobId>,
    cancel: bool,
    download: Option<Download>,
}

impl Shared {
    /// The shared flags; a panic elsewhere does not make them unusable.
    ///
    /// # Complexity
    /// O(1).
    fn control(&self) -> MutexGuard<'_, Control> {
        self.control.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for Studio {
    /// Stops the worker, which stops the engine.
    ///
    /// # Complexity
    /// O(1), waiting at most one poll.
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Model manifests with the folders their files go in, by the part of setup they make up.
type ModelFiles = Vec<(&'static str, Vec<(Manifest, PathBuf)>)>;

/// The model files each downloadable part of setup consists of, with their folders.
///
/// # Complexity
/// O(n) in the sizes of the manifests.
fn model_files(layout: &Layout, catalog: &Catalog) -> Result<ModelFiles, Error> {
    let models = layout.models();
    let moving = [&catalog.video, &catalog.animate]
        .into_iter()
        .flatten()
        .map(|video| (video.clone(), models.join(video.folder())))
        .collect();
    let shipped = |text: &str| {
        let manifest = parse(text).map_err(Error::Storage)?;
        let folder = models.join(manifest.folder());
        Ok::<_, Error>(vec![(manifest, folder)])
    };
    Ok(vec![
        ("pictures", vec![(catalog.still.clone(), models.clone())]),
        ("video", moving),
        ("voice", shipped(VOICE)?),
        ("timing", shipped(TIMING)?),
        ("shapemodel", shipped(SHAPE)?),
    ])
}

/// Pictures for things the films need, drawn by queueing a still like any other and waiting
/// for the worker to finish it.
///
/// # Complexity
/// O(1) to set up.
fn picture_drawer(layout: &Layout, shared: &Arc<Shared>) -> Result<Drawer, Error> {
    let kept = Mutex::new(SqliteQueue::open(&layout.database()).map_err(database)?);
    let (layout, shared) = (layout.clone(), Arc::clone(shared));
    Ok(Arc::new(move |prompt: &str| {
        let request = Request {
            prompt: prompt.to_owned(),
            width: 768,
            height: 768,
            steps: 8,
            seed: 7,
            init: None,
            loras: Vec::new(),
            frames: 1,
        };
        let queue = || kept.lock().unwrap_or_else(PoisonError::into_inner);
        request.check().map_err(str::to_owned)?;
        let id = queue().submit(&request).map_err(|e| format!("{e:?}"))?;
        shared.wake.notify_all();
        let began = Instant::now();
        loop {
            let state = queue()
                .job(id)
                .map_err(|e| format!("{e:?}"))?
                .map(|job| job.state);
            match state {
                Some(State::Done) => return Ok(output_path(&layout, id, 1)),
                Some(s) if s.is_terminal() => return Err("the picture was not drawn".to_owned()),
                None => return Err("the picture job vanished".to_owned()),
                _ => {}
            }
            if began.elapsed() > Duration::from_secs(900) {
                return Err("the picture took too long".to_owned());
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    }))
}

/// Jobs that inform an estimate.
const HISTORY: u32 = 50;

impl Studio {
    /// Opens the folder, resumes interrupted work and starts the worker.
    ///
    /// # Complexity
    /// O(log n) in the number of jobs ever stored.
    pub fn start(
        layout: Layout,
        catalog: impl Into<Catalog>,
        backend: impl Backend + Send + 'static,
        poll_every: Duration,
    ) -> Result<Self, Error> {
        for folder in [layout.loras(), layout.inputs(), layout.outputs()] {
            std::fs::create_dir_all(folder).map_err(storage)?;
        }
        let instance = File::create(layout.root().join("instance.lock")).map_err(storage)?;
        instance.try_lock().map_err(|_| Error::AlreadyRunning)?;
        let mut queue = SqliteQueue::open(&layout.database()).map_err(database)?;
        // Holding the lock, nothing else can be running what the database calls running.
        queue.recover().map_err(database)?;
        let shared = Arc::new(Shared::default());
        let catalog = catalog.into();
        let mut tools = SystemTools::find(layout.root());
        tools.room = Arc::clone(&shared.room);
        unpack(layout.root()).map_err(storage)?;
        let engine = Arc::new(OnceLock::new());
        let setup = Setup::new(
            model_files(&layout, &catalog)?,
            Box::new(Machine {
                tools: tools.clone(),
                engine: Arc::clone(&engine),
            }),
            Arc::clone(&shared.downloads),
        );
        let worker = Worker {
            layout: layout.clone(),
            catalog,
            queue: SqliteQueue::open(&layout.database()).map_err(database)?,
            shared: Arc::clone(&shared),
            poll_every,
        };
        let worker = std::thread::Builder::new()
            .name("sanggar-worker".to_owned())
            .spawn(move || worker.serve(backend))
            .map_err(storage)?;
        let ads = Ads::new(
            &layout.root().join("ads"),
            Arc::new(tools.clone()),
            MASTER,
            OUTPUT,
        );
        let stories = Stories::new(&layout.root().join("stories"), Arc::new(tools.clone()));
        let comics = Comics::new(
            &layout.root().join("comics"),
            Arc::new(tools.clone()),
            &layout.root().join("speech.json"),
        );
        let places = Places::new(
            &layout.root().join("places"),
            layout.root(),
            &std::env::current_exe().unwrap_or_default(),
        );
        let clips = CloudClips::new(&layout.root().join("cloudclips"));
        let explainers = Explainers::new(
            &layout.root().join("explainers"),
            Arc::new(tools.clone()),
            (720, 1280),
        )
        .drawing_with(picture_drawer(&layout, &shared)?);
        let account = Arc::new(Account::open(
            &layout.root().join("publish").join("youtube.json"),
            sanggar_publish::youtube::Youtube::default(),
        ));
        let publisher = Arc::new(Publisher::open(layout.root(), account.clone(), account));
        Publisher::run(&publisher);
        Ok(Self {
            exporting: Mutex::new(()),
            publisher,
            ads,
            stories,
            comics,
            places,
            clips,
            explainers,
            tools,
            setup,
            engine,
            layout,
            queue: Mutex::new(queue),
            shared,
            worker: Mutex::new(Some(worker)),
            _instance: instance,
        })
    }

    /// Where the choice of agent is kept.
    ///
    /// # Complexity
    /// O(1).
    #[must_use]
    pub fn agent_file(&self) -> PathBuf {
        self.layout.root().join("agent.json")
    }

    /// Where the choices that have no file of their own are kept (who makes clips move).
    ///
    /// # Complexity
    /// O(1).
    #[must_use]
    pub fn roles_file(&self) -> PathBuf {
        self.layout.root().join("roles.json")
    }

    /// Where the choice of narrator is kept.
    ///
    /// # Complexity
    /// O(1).
    #[must_use]
    pub fn speech_file(&self) -> PathBuf {
        self.layout.root().join("speech.json")
    }

    /// Stops the worker and releases the engine; unfinished work waits for next time.
    ///
    /// # Complexity
    /// O(1), waiting at most one poll.
    pub fn shutdown(&self) {
        self.shared.control().quitting = true;
        self.shared.wake.notify_all();
        let worker = self
            .worker
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(worker) = worker {
            let _ = worker.join();
        }
    }

    /// Queues a job.
    ///
    /// # Complexity
    /// O(log n + p) for a prompt of length p.
    pub fn submit(&self, request: &Request) -> Result<JobId, Error> {
        request
            .check()
            .map_err(|why| Error::Invalid(why.to_owned()))?;
        let id = self.queue().submit(request).map_err(database)?;
        self.shared.wake.notify_all();
        Ok(id)
    }

    /// The product ads.
    ///
    /// # Complexity
    /// O(1).
    pub fn ads(&self) -> &Ads {
        &self.ads
    }

    /// Films told in scenes.
    ///
    /// # Complexity
    /// O(1).
    pub fn stories(&self) -> &Stories {
        &self.stories
    }

    /// Motion comics made from a topic.
    ///
    /// # Complexity
    /// O(1).
    pub fn comics(&self) -> &Comics {
        &self.comics
    }

    /// Films of a real place made from one sentence.
    ///
    /// # Complexity
    /// O(1).
    pub fn places(&self) -> &Places {
        &self.places
    }

    /// Clips made at ElevenLabs, to set beside the ones made on this Mac.
    ///
    /// # Complexity
    /// O(1).
    pub fn clips(&self) -> &CloudClips {
        &self.clips
    }

    /// The explainer videos.
    ///
    /// # Complexity
    /// O(1).
    pub fn explainers(&self) -> &Explainers {
        &self.explainers
    }

    /// The queue of films going to YouTube.
    ///
    /// # Complexity
    /// O(1).
    pub fn publisher(&self) -> &Arc<Publisher> {
        &self.publisher
    }

    /// The outside programs ads need, as found on this machine.
    ///
    /// # Complexity
    /// O(1).
    pub fn tools(&self) -> &SystemTools {
        &self.tools
    }

    /// Replaces where ads and films get their programs and how large they are drawn, for tests.
    ///
    /// # Complexity
    /// O(1).
    pub fn use_ads(&mut self, tools: Arc<dyn Tools>, master: (u32, u32), output: (u32, u32)) {
        self.stories = Stories::new(&self.layout.root().join("stories"), tools.clone());
        self.comics = Comics::new(
            &self.layout.root().join("comics"),
            tools.clone(),
            &self.layout.root().join("speech.json"),
        );
        let drawn = self.layout.root().join("explainers");
        self.explainers = Explainers::new(&drawn, tools.clone(), output);
        self.ads = Ads::new(&self.layout.root().join("ads"), tools, master, output);
    }

    /// Cancels a waiting or running job.
    ///
    /// # Complexity
    /// O(log n) in the number of jobs stored.
    pub fn cancel(&self, id: JobId) -> Result<(), Error> {
        // Holding the flags keeps the worker from starting the job meanwhile.
        let mut control = self.shared.control();
        if control.running == Some(id) {
            // The worker may not have let go yet of a job it has already finished.
            if self.job(id)?.is_some_and(|job| job.state.is_terminal()) {
                return Err(Error::NotRunnable);
            }
            control.cancel = true;
            return Ok(());
        }
        self.queue()
            .advance(id, State::Cancelled)
            .map_err(|error| match error {
                sanggar_store::queue::Error::Queue(_) => Error::NotRunnable,
                other => database(other),
            })
    }

    /// One job.
    ///
    /// # Complexity
    /// O(log n).
    pub fn job(&self, id: JobId) -> Result<Option<Job>, Error> {
        self.queue().job(id).map_err(database)
    }

    /// The newest jobs first.
    ///
    /// # Complexity
    /// O(k + log n) for k jobs.
    pub fn jobs(&self, limit: u32) -> Result<Vec<Job>, Error> {
        self.queue().recent(limit).map_err(database)
    }

    /// The image of a finished job.
    ///
    /// # Complexity
    /// O(1).
    pub fn image(&self, id: JobId) -> Option<PathBuf> {
        [1, 2]
            .map(|frames| output_path(&self.layout, id, frames))
            .into_iter()
            .find(|path| path.is_file())
    }

    /// A finished clip as an MP4 whose shorter side is `short` pixels.
    ///
    /// # Complexity
    /// O(log n) when already made, else O(f p) for f frames of p pixels.
    pub fn export(&self, id: JobId, short: u32, smooth: bool) -> Result<PathBuf, Error> {
        let clip = self.job(id)?.is_some_and(|job| job.request.frames > 1);
        let source = self.image(id).filter(|_| clip).ok_or(Error::NotRunnable)?;
        crate::export::resized(
            &self.exporting,
            self.ads.programs(),
            &source,
            &self.layout.root().join("exports"),
            &id.get().to_string(),
            short,
            smooth,
        )
    }

    /// A finished film as an MP4 whose shorter side is `short` pixels.
    ///
    /// # Complexity
    /// O(1) when already made, else O(f p) for f frames of p pixels.
    pub fn export_story(&self, id: u32, short: u32, smooth: bool) -> Result<PathBuf, Error> {
        let source = self.stories.video(id).ok_or(Error::NotRunnable)?;
        // A film made again has a new time, so an old copy is never handed out for it.
        let made = std::fs::metadata(&source)
            .and_then(|about| about.modified())
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |since| since.as_millis());
        crate::export::resized(
            &self.exporting,
            self.ads.programs(),
            &source,
            &self.layout.root().join("exports"),
            &format!("story{id}-{made}"),
            short,
            smooth,
        )
    }

    /// Keeps an uploaded PNG or JPEG and returns where.
    ///
    /// # Complexity
    /// O(n) in the size of the image.
    pub fn store_input(&self, bytes: &[u8]) -> Result<String, Error> {
        let extension = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            "png"
        } else if bytes.starts_with(b"\xff\xd8\xff") {
            "jpg"
        } else {
            return Err(Error::Invalid("the image must be PNG or JPEG".to_owned()));
        };
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos());
        let path = self.layout.inputs().join(format!("{stamp}.{extension}"));
        write_atomically(&path, bytes).map_err(storage)?;
        Ok(path.display().to_string())
    }

    /// Names of the LoRA files present.
    ///
    /// # Complexity
    /// O(f log f) for f files in the folder.
    pub fn loras(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.layout.loras())
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            // `file_type` does not follow links, and neither does the engine.
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| name.ends_with(".safetensors"))
            .collect();
        names.sort();
        names
    }

    /// Expected seconds for a request, from recent history.
    ///
    /// # Complexity
    /// O(k log k) for the k jobs considered.
    pub fn estimate(&self, request: &Request) -> Option<f64> {
        let pixels = |r: &Request| u64::from(r.width) * u64::from(r.height) * u64::from(r.frames);
        let history: Vec<Sample> = self
            .jobs(HISTORY)
            .ok()?
            .iter()
            .filter(|job| job.state == State::Done)
            .filter(|job| job.request.kind() == request.kind())
            .filter_map(|job| {
                Some(Sample {
                    pixels: pixels(&job.request),
                    steps: job.request.steps,
                    seconds: job.seconds?,
                })
            })
            .collect();
        estimate(&history, pixels(request), request.steps)
    }

    /// What the studio needs on this machine.
    ///
    /// # Complexity
    /// O(1).
    pub fn setup(&self) -> &Setup {
        &self.setup
    }

    /// Tells setup where the picture engine is expected.
    ///
    /// # Complexity
    /// O(1).
    pub fn engine_is(&self, at: PathBuf) {
        // Told once; a second telling changes nothing.
        let _ = self.engine.set(at);
    }

    /// What is using the memory right now, in words.
    ///
    /// # Complexity
    /// O(1).
    pub fn doing(&self) -> Option<&'static str> {
        self.shared.room.now()
    }

    /// The model file being downloaded, if any.
    ///
    /// # Complexity
    /// O(1).
    pub fn download(&self) -> Option<Download> {
        self.shared.control().download.clone()
    }

    /// The studio's own connection to the database.
    ///
    /// # Complexity
    /// O(1).
    fn queue(&self) -> MutexGuard<'_, SqliteQueue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Where the result of a job with this many frames is kept.
///
/// # Complexity
/// O(n) in the length of the path.
fn output_path(layout: &Layout, id: JobId, frames: u32) -> PathBuf {
    let name = if frames > 1 {
        format!("video-{}.webm", id.get())
    } else {
        format!("image-{}.png", id.get())
    };
    layout.outputs().join(name)
}

/// A file system failure.
///
/// # Complexity
/// O(n) in the length of the message.
fn storage(error: std::io::Error) -> Error {
    Error::Storage(error.to_string())
}

/// A database failure.
///
/// # Complexity
/// O(n) in the length of the message.
fn database(error: sanggar_store::queue::Error) -> Error {
    Error::Storage(format!("{error:?}"))
}

/// The background thread: one job after another.
struct Worker {
    layout: Layout,
    catalog: Catalog,
    queue: SqliteQueue,
    shared: Arc<Shared>,
    poll_every: Duration,
}

/// How long an idle worker sleeps before looking at the queue again.
const IDLE: Duration = Duration::from_millis(500);

impl Worker {
    /// Runs jobs until the studio closes, then drops the engine.
    ///
    /// # Complexity
    /// O(j p log n) for j jobs of p polls each.
    fn serve(mut self, mut backend: impl Backend) {
        while let Some(id) = self.next(&mut backend) {
            if self.execute(id, &mut backend).is_err() {
                // The database misbehaved: put the job back rather than leave it stuck.
                let _ = self.queue.recover();
                std::thread::sleep(IDLE);
            }
            self.shared.control().running = None;
        }
        self.shared.room.engine_gone();
    }

    /// Waits for a job; `None` when the studio is closing.
    ///
    /// # Complexity
    /// O(log n) per look at the queue.
    fn next(&mut self, backend: &mut impl Backend) -> Option<JobId> {
        let mut control = self.shared.control();
        loop {
            if control.quitting {
                return None;
            }
            self.shared.room.yield_engine(|| backend.release());
            if let Ok(Some(id)) = self.queue.start_next() {
                control.running = Some(id);
                control.cancel = false;
                return Some(id);
            }
            control = self
                .shared
                .wake
                .wait_timeout(control, IDLE)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// Fetches what the model lacks, then generates.
    ///
    /// # Complexity
    /// O(b + p log n) for b bytes downloaded and p polls.
    fn execute(
        &mut self,
        id: JobId,
        backend: &mut impl Backend,
    ) -> Result<(), sanggar_store::queue::Error> {
        let Some(request) = self.queue.request(id)? else {
            return Ok(());
        };
        if !self.fetch_models(id, request.kind())? {
            return Ok(());
        }
        let shared = Arc::clone(&self.shared);
        let doing = match request.kind() {
            Kind::Still => "Painting a picture",
            Kind::Video | Kind::Animation => "Making a video clip",
        };
        let turn = shared
            .room
            .engine(doing, || backend.release(), || shared.control().quitting);
        // Closing: the job stays and is taken up again next time.
        if turn.is_none() {
            return Ok(());
        }
        let mut host = Session {
            path: output_path(&self.layout, id, request.frames),
            request: request.clone(),
            shared: &self.shared,
            poll_every: self.poll_every,
        };
        run(&mut self.queue, id, &request, backend, &mut host)?;
        Ok(())
    }

    /// Downloads missing model files; `false` when the job cannot go on.
    ///
    /// # Complexity
    /// O(b) in the bytes downloaded.
    fn fetch_models(&mut self, id: JobId, kind: Kind) -> Result<bool, sanggar_store::queue::Error> {
        let models = self.layout.models();
        let moving = match kind {
            Kind::Still => None,
            Kind::Video => self.catalog.video.as_ref(),
            Kind::Animation => self.catalog.animate.as_ref(),
        };
        let (manifest, dir) = match moving {
            Some(video) => (video, models.join(video.folder())),
            None => (&self.catalog.still, models),
        };
        let missing = manifest.missing(&dir);
        if missing.is_empty() {
            return Ok(true);
        }
        self.queue.advance(id, State::Downloading)?;
        if std::fs::create_dir_all(&dir).is_err() {
            self.queue.advance(id, State::Failed(Failure::Storage))?;
            return Ok(false);
        }
        let shared = &self.shared;
        let _one = shared
            .downloads
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let outcome = missing.into_iter().try_for_each(|file| {
            fetch(file, &dir, &mut |have| {
                let mut control = shared.control();
                control.download = Some(Download {
                    file: file.name.clone(),
                    have,
                    total: file.size,
                });
                !(control.cancel || control.quitting)
            })
        });
        let quitting = {
            let mut control = shared.control();
            control.download = None;
            control.quitting
        };
        let end = match outcome {
            Ok(()) => return Ok(!quitting),
            Err(_) if quitting => return Ok(false),
            Err(download::Error::Cancelled) => State::Cancelled,
            Err(_) => State::Failed(Failure::Download),
        };
        self.queue.advance(id, end)?;
        Ok(false)
    }
}

/// What the runner needs while one job runs.
struct Session<'a> {
    path: PathBuf,
    request: Request,
    shared: &'a Shared,
    poll_every: Duration,
}

impl Host for Session<'_> {
    /// Whether the user asked to cancel.
    ///
    /// # Complexity
    /// O(1).
    fn wants_cancel(&mut self, _: State) -> bool {
        self.shared.control().cancel
    }

    /// Writes the image with its settings inside.
    ///
    /// # Complexity
    /// O(n) in the image size.
    fn save(&mut self, images: &[Vec<u8>]) -> Result<(), String> {
        let image = images.first().ok_or("the engine returned no image")?;
        // A video is kept as the engine made it; only PNGs carry their settings.
        let tagged = if self.request.frames > 1 {
            image.clone()
        } else {
            embed(image, &self.request)?
        };
        write_atomically(&self.path, &tagged).map_err(|e| e.to_string())
    }

    /// Waits between polls.
    ///
    /// # Complexity
    /// O(1).
    fn pause(&mut self) {
        std::thread::sleep(self.poll_every);
    }

    /// Whether the studio is closing.
    ///
    /// # Complexity
    /// O(1).
    fn quitting(&self) -> bool {
        self.shared.control().quitting
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use sanggar_engine::protocol::Report;
    use sanggar_engine::runner::BackendError;

    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\0IHDR\0\0\0\0\0\0\0\0IEND\0\0\0\0";

    /// Finishes at once, or never until cancelled.
    struct Fake {
        finishes: bool,
        cancelled: bool,
    }

    impl Backend for Fake {
        fn ensure_running(&mut self) -> Result<(), BackendError> {
            Ok(())
        }
        fn restart(&mut self) -> Result<(), BackendError> {
            Ok(())
        }
        fn submit(&mut self, _: &Request, _: bool) -> Result<String, BackendError> {
            self.cancelled = false;
            Ok("job".into())
        }
        fn poll(&mut self, _: &str) -> Result<Report, BackendError> {
            Ok(if self.cancelled {
                Report::Cancelled
            } else if self.finishes {
                Report::Completed(vec![PNG.to_vec()])
            } else {
                Report::Working(Some(State::Loading))
            })
        }
        fn cancel(&mut self, _: &str) -> Result<(), BackendError> {
            self.cancelled = true;
            Ok(())
        }
    }

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("sanggar-app-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            Self(dir)
        }

        /// Starts a studio. A studio that was just dropped may still hold the folder's lock for
        /// a moment, so a start that finds it taken tries again for a while.
        fn start(&self, finishes: bool) -> Studio {
            let began = Instant::now();
            loop {
                match self.try_start(finishes, Vec::new()) {
                    Err(Error::AlreadyRunning) if began.elapsed() < Duration::from_secs(5) => {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    other => return other.unwrap(),
                }
            }
        }

        fn try_start(
            &self,
            finishes: bool,
            files: Vec<sanggar_models::manifest::ModelFile>,
        ) -> Result<Studio, Error> {
            let manifest = Manifest {
                id: "m".into(),
                folder: None,
                name: "M".into(),
                files,
            };
            let engine = Fake {
                finishes,
                cancelled: false,
            };
            Studio::start(
                Layout::new(&self.0),
                manifest,
                engine,
                Duration::from_millis(2),
            )
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn request(prompt: &str) -> Request {
        Request {
            prompt: prompt.into(),
            width: 512,
            height: 512,
            steps: 8,
            seed: 7,
            init: None,
            loras: Vec::new(),
            frames: 1,
        }
    }

    /// Waits until the job satisfies `wanted`.
    fn wait(studio: &Studio, id: JobId, wanted: impl Fn(State) -> bool) -> State {
        let started = Instant::now();
        loop {
            let state = studio.job(id).unwrap().unwrap().state;
            if wanted(state) {
                return state;
            }
            assert!(
                started.elapsed() < Duration::from_secs(5),
                "stuck in {state:?}"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn allows_one_instance_per_folder() {
        let folder = Folder::new("lock");
        let first = folder.start(true);
        let second = folder.try_start(true, Vec::new()).map(|_| ());
        assert_eq!(second, Err(Error::AlreadyRunning));
        drop(first);
        folder.start(true);
    }

    #[test]
    fn makes_an_image_that_remembers_its_settings() {
        let folder = Folder::new("done");
        let studio = folder.start(true);
        assert_eq!(studio.estimate(&request("a")), None);
        let id = studio.submit(&request("kopi")).unwrap();
        assert_eq!(wait(&studio, id, State::is_terminal), State::Done);
        let image = std::fs::read(studio.image(id).unwrap()).unwrap();
        assert_eq!(
            sanggar_media::metadata::read(&image).unwrap().prompt,
            "kopi"
        );
        assert!(studio.estimate(&request("a")).is_some());
        assert_eq!(studio.jobs(5).unwrap().len(), 1);
    }

    #[test]
    fn queues_nothing_it_would_refuse() {
        let folder = Folder::new("invalid");
        let studio = folder.start(true);
        assert!(matches!(
            studio.submit(&request(" ")),
            Err(Error::Invalid(_))
        ));
        assert!(studio.jobs(5).unwrap().is_empty());
    }

    #[test]
    fn cancels_waiting_and_running_jobs() {
        let folder = Folder::new("cancel");
        let studio = folder.start(false);
        let running = studio.submit(&request("a")).unwrap();
        let waiting = studio.submit(&request("b")).unwrap();
        wait(&studio, running, |s| s == State::Loading);
        studio.cancel(waiting).unwrap();
        assert_eq!(
            studio.job(waiting).unwrap().unwrap().state,
            State::Cancelled
        );
        studio.cancel(running).unwrap();
        assert_eq!(wait(&studio, running, State::is_terminal), State::Cancelled);
        assert_eq!(studio.cancel(running), Err(Error::NotRunnable));
        assert_eq!(studio.image(running), None);
    }

    #[test]
    fn a_finished_job_cannot_be_cancelled_while_the_worker_lets_go_of_it() {
        let folder = Folder::new("cancel-late");
        let studio = folder.start(true);
        let id = studio.submit(&request("a")).unwrap();
        wait(&studio, id, State::is_terminal);
        // The moment between the job being stored as done and the worker releasing it.
        studio.shared.control().running = Some(id);
        assert_eq!(studio.cancel(id), Err(Error::NotRunnable));
    }

    #[test]
    fn resumes_what_closing_interrupted() {
        let folder = Folder::new("resume");
        let studio = folder.start(false);
        let id = studio.submit(&request("a")).unwrap();
        wait(&studio, id, |s| s == State::Loading);
        drop(studio);
        let studio = folder.start(true);
        assert_eq!(wait(&studio, id, State::is_terminal), State::Done);
    }

    #[test]
    fn fails_the_job_when_a_model_cannot_be_downloaded() {
        let folder = Folder::new("download");
        let missing = sanggar_models::manifest::ModelFile {
            name: "w".into(),
            url: "http://127.0.0.1:1/w".into(),
            size: 1,
            sha256: "0".repeat(64),
        };
        let studio = folder.try_start(true, vec![missing]).unwrap();
        let id = studio.submit(&request("a")).unwrap();
        let state = wait(&studio, id, State::is_terminal);
        assert_eq!(state, State::Failed(Failure::Download));
    }

    #[test]
    fn fetches_the_model_of_the_kind_of_job() {
        let folder = Folder::new("kinds");
        let unreachable = Manifest {
            id: "a".into(),
            folder: None,
            name: "A".into(),
            files: vec![sanggar_models::manifest::ModelFile {
                name: "w".into(),
                url: "http://127.0.0.1:1/w".into(),
                size: 1,
                sha256: "0".repeat(64),
            }],
        };
        let catalog = Catalog {
            animate: Some(unreachable),
            ..Catalog::from(Manifest {
                id: "m".into(),
                folder: None,
                name: "M".into(),
                files: Vec::new(),
            })
        };
        let engine = Fake {
            finishes: true,
            cancelled: false,
        };
        let layout = Layout::new(&folder.0);
        let studio = Studio::start(layout, catalog, engine, Duration::from_millis(2)).unwrap();
        let mut moving = request("a");
        (moving.width, moving.height, moving.steps, moving.frames) = (832, 480, 4, 49);
        let from_words = studio.submit(&moving).unwrap();
        assert_eq!(wait(&studio, from_words, State::is_terminal), State::Done);
        moving.init = Some(sanggar_core::job::Init {
            image: "a.png".into(),
            mask: None,
            strength: 50,
        });
        let from_a_picture = studio.submit(&moving).unwrap();
        let state = wait(&studio, from_a_picture, State::is_terminal);
        assert_eq!(state, State::Failed(Failure::Download));
    }

    /// A desktop application exits without dropping what its threads share.
    #[test]
    fn shutting_down_releases_the_engine() {
        struct Flagged(Fake, Arc<std::sync::atomic::AtomicBool>);
        impl Drop for Flagged {
            fn drop(&mut self) {
                self.1.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        }
        impl Backend for Flagged {
            fn ensure_running(&mut self) -> Result<(), BackendError> {
                self.0.ensure_running()
            }
            fn restart(&mut self) -> Result<(), BackendError> {
                self.0.restart()
            }
            fn submit(&mut self, r: &Request, frugal: bool) -> Result<String, BackendError> {
                self.0.submit(r, frugal)
            }
            fn poll(&mut self, id: &str) -> Result<Report, BackendError> {
                self.0.poll(id)
            }
            fn cancel(&mut self, id: &str) -> Result<(), BackendError> {
                self.0.cancel(id)
            }
        }
        let folder = Folder::new("shutdown");
        let released = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let engine = Flagged(
            Fake {
                finishes: false,
                cancelled: false,
            },
            Arc::clone(&released),
        );
        let manifest = Manifest {
            id: "m".into(),
            folder: None,
            name: "M".into(),
            files: Vec::new(),
        };
        let studio = Studio::start(
            Layout::new(&folder.0),
            manifest,
            engine,
            Duration::from_millis(2),
        )
        .unwrap();
        let id = studio.submit(&request("a")).unwrap();
        wait(&studio, id, |s| s == State::Loading);
        studio.shutdown();
        assert!(released.load(std::sync::atomic::Ordering::SeqCst));
        assert!(!studio.job(id).unwrap().unwrap().state.is_terminal());
    }

    #[test]
    fn keeps_a_video_as_a_video() {
        let folder = Folder::new("video");
        let studio = folder.start(true);
        let mut asked = request("a");
        (asked.width, asked.height, asked.frames) = (832, 480, 49);
        let id = studio.submit(&asked).unwrap();
        assert_eq!(wait(&studio, id, State::is_terminal), State::Done);
        let path = studio.image(id).unwrap();
        assert!(path.to_string_lossy().ends_with(".webm"), "{path:?}");
        // The file is the engine's, untouched.
        assert_eq!(std::fs::read(path).unwrap(), PNG);
        // A video's time says nothing about a still's.
        assert_eq!(studio.estimate(&request("a")), None);
    }

    /// The engine ignores links, so offering one would only get the job refused.
    #[test]
    fn lists_only_the_loras_the_engine_will_find() {
        let folder = Folder::new("loras");
        let studio = folder.start(true);
        let loras = Layout::new(&folder.0).loras();
        std::fs::write(loras.join("b.safetensors"), b"x").unwrap();
        std::fs::write(folder.0.join("elsewhere.safetensors"), b"x").unwrap();
        std::os::unix::fs::symlink(
            folder.0.join("elsewhere.safetensors"),
            loras.join("a.safetensors"),
        )
        .unwrap();
        assert_eq!(studio.loras(), ["b.safetensors"]);
    }
}
