//! Product ads: projects kept as files, rendered on their own thread.
//!
//! Photos are cut out once. What is composited is always the cutout with its patches hidden
//! and its dust removed, never the original photo.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use sanggar_ad::frame::stand;
use sanggar_ad::music::{RATE, beat};
use sanggar_ad::product::{Patch, despeckle, hide};
use sanggar_ad::raster::Picture;
use sanggar_ad::render::{Scene, frame, render};
use sanggar_ad::storyboard::{Area, FPS, Source, template};
use sanggar_media::file::write_atomically;
use sanggar_media::{picture, wav};
use serde::{Deserialize, Serialize};

use crate::tools::Tools;

/// One product photo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Photo {
    /// Number of its files in the project.
    pub id: u32,
    /// Areas to turn unreadable, in fractions of the cutout.
    #[serde(default)]
    pub patches: Vec<Patch>,
    /// Whether to remove dust.
    #[serde(default)]
    pub clean: bool,
    /// The person has looked at it and it may be published.
    #[serde(default)]
    pub checked: bool,
}

/// A project.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ad {
    /// Name shown in the list.
    pub name: String,
    /// The product photos, front first.
    #[serde(default)]
    pub photos: Vec<Photo>,
    /// Jobs that drew candidate scenes.
    #[serde(default)]
    pub backgrounds: Vec<u64>,
    /// The chosen one.
    #[serde(default)]
    pub background: Option<u64>,
    /// The job that animated the chosen scene.
    #[serde(default)]
    pub animation: Option<u64>,
    /// Where the product's foot stands, in fractions of the scene.
    pub anchor: (f32, f32),
    /// The product's height as a share of the scene's.
    pub tall: f32,
    /// Lines of text for each shot.
    #[serde(default)]
    pub captions: Vec<Vec<String>>,
    /// Words spoken over the video, in whatever language they are written; empty for none.
    #[serde(default)]
    pub voice: String,
    /// How they are spoken: `energetic`, `friendly` or `serious`; empty means friendly.
    #[serde(default)]
    pub style: String,
    /// `woman` or `man`; empty leaves it to the style.
    #[serde(default)]
    pub speaker: String,
}

/// Why something about an ad was refused.
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// No such project or photo.
    Missing,
    /// What was asked does not make sense.
    Invalid(String),
    /// Another ad is being rendered.
    Busy,
    /// A needed program is absent or failed.
    Tool(String),
    /// The files could not be read or written.
    Storage(String),
}

/// How a render stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Render {
    /// Frames done out of all.
    Working(u32, u32),
    /// The video is ready.
    Done,
    /// It stopped.
    Failed(String),
}

/// What a render is given besides the project.
pub struct Material {
    /// The chosen scene, a PNG.
    pub scene: PathBuf,
    /// Its animation, when there is one.
    pub clip: Option<PathBuf>,
    /// A transparent PNG per shot, where it has text.
    pub captions: Vec<Option<Vec<u8>>>,
}

/// The most photos a project holds.
const MOST_PHOTOS: usize = 6;

/// How the renders stand, shared with the rendering thread.
type Board = Arc<Mutex<BTreeMap<u32, Render>>>;

/// The ads under one folder.
pub struct Ads {
    root: PathBuf,
    tools: Arc<dyn Tools>,
    master: (u32, u32),
    output: (u32, u32),
    // Held while a project file is read and rewritten.
    writing: Mutex<()>,
    board: Board,
}

impl Ads {
    /// Ads kept under `root`, composed at `master` and rendered at `output` pixels.
    ///
    /// # Complexity
    /// O(1).
    pub fn new(root: &Path, tools: Arc<dyn Tools>, master: (u32, u32), output: (u32, u32)) -> Self {
        Self {
            root: root.to_path_buf(),
            tools,
            master,
            output,
            writing: Mutex::new(()),
            board: Board::default(),
        }
    }

    /// The outside programs.
    ///
    /// # Complexity
    /// O(1).
    pub(crate) fn programs(&self) -> &dyn Tools {
        self.tools.as_ref()
    }

    /// A new empty project; its number.
    ///
    /// # Complexity
    /// O(n) projects.
    pub fn create(&self, name: &str) -> Result<u32, Error> {
        let ad = Ad {
            name: name.to_owned(),
            photos: Vec::new(),
            backgrounds: Vec::new(),
            background: None,
            animation: None,
            anchor: (0.5, 0.65),
            tall: 0.32,
            captions: Vec::new(),
            voice: String::new(),
            style: String::new(),
            speaker: String::new(),
        };
        check(&ad)?;
        let _held = lock(&self.writing);
        let id = self.numbers()?.into_iter().max().unwrap_or(0) + 1;
        std::fs::create_dir_all(self.folder(id)).map_err(storage)?;
        self.write(id, &ad)?;
        Ok(id)
    }

    /// Every project's number and name, newest first.
    ///
    /// # Complexity
    /// O(n log n) projects.
    pub fn list(&self) -> Result<Vec<(u32, String)>, Error> {
        let mut numbers = self.numbers()?;
        numbers.sort_unstable_by(|a, b| b.cmp(a));
        Ok(numbers
            .into_iter()
            .filter_map(|id| self.get(id).ok().map(|ad| (id, ad.name)))
            .collect())
    }

    /// One project.
    ///
    /// # Complexity
    /// O(s) in its size.
    pub fn get(&self, id: u32) -> Result<Ad, Error> {
        let bytes = std::fs::read(self.folder(id).join("ad.json")).map_err(|_| Error::Missing)?;
        serde_json::from_slice(&bytes).map_err(|e| Error::Storage(e.to_string()))
    }

    /// Replaces a project's settings. Photos can be reordered or dropped, not invented.
    ///
    /// # Complexity
    /// O(s log s) in its size.
    pub fn save(&self, id: u32, ad: &Ad) -> Result<(), Error> {
        check(ad)?;
        let _held = lock(&self.writing);
        self.get(id)?;
        let mut given = BTreeSet::new();
        for photo in &ad.photos {
            // A removed photo's cut-out stays on disk, so that removing can be undone.
            if !self.cutout(id, photo.id).exists() || !given.insert(photo.id) {
                return invalid("a photo that is not in the project");
            }
        }
        self.write(id, ad)
    }

    /// Cuts the product out of a photo and adds it.
    ///
    /// # Complexity
    /// O(b) in the photo's bytes, plus the cutter's work.
    pub fn add_photo(&self, id: u32, bytes: &[u8]) -> Result<Ad, Error> {
        let png = bytes.starts_with(b"\x89PNG");
        let jpeg = bytes.starts_with(b"\xff\xd8\xff");
        let heic = bytes.get(4..8) == Some(b"ftyp");
        if !(png || jpeg || heic) {
            return invalid("a photo must be a PNG, JPEG or HEIC picture");
        }
        let _held = lock(&self.writing);
        let mut ad = self.get(id)?;
        if ad.photos.len() >= MOST_PHOTOS {
            return invalid("at most 6 photos");
        }
        // Never reuse a number: its files may still be on disk.
        let number = (1..)
            .find(|n| !self.cutout(id, *n).exists())
            .ok_or(Error::Missing)?;
        let source = self.folder(id).join(format!("{number}.src"));
        write_atomically(&source, bytes).map_err(storage)?;
        self.tools
            .cut(&source, &self.cutout(id, number))
            .map_err(Error::Tool)?;
        ad.photos.push(Photo {
            id: number,
            patches: Vec::new(),
            clean: true,
            checked: false,
        });
        self.write(id, &ad)?;
        Ok(ad)
    }

    /// The cutout of a photo as it will appear in the ad.
    ///
    /// # Complexity
    /// O(p) pixels.
    pub fn photo(&self, id: u32, photo: u32) -> Result<Vec<u8>, Error> {
        let ad = self.get(id)?;
        let wanted = ad.photos.iter().find(|p| p.id == photo);
        let made = self.prepared(id, wanted.ok_or(Error::Missing)?)?;
        picture::encode(made.width(), made.height(), made.data()).map_err(Error::Storage)
    }

    /// One frame from the middle of shot `shot`, as a PNG.
    ///
    /// # Complexity
    /// O(p) pixels.
    pub fn preview(&self, id: u32, scene: &Path, shot: usize) -> Result<Vec<u8>, Error> {
        let ad = self.get(id)?;
        let composed = self.compose(id, &ad, scene, Some(shot))?;
        let length = composed.shots.get(shot).ok_or(Error::Missing)?.frames;
        let half = (self.output.0 / 2, self.output.1 / 2);
        // The page only needs a small one; tests render tiny frames already.
        let size = if half.0 >= 270 { half } else { self.output };
        let made = frame(&composed, shot, length / 2, size).ok_or(Error::Missing)?;
        picture::encode(made.width(), made.height(), made.data()).map_err(Error::Storage)
    }

    /// A small picture of the project for lists, kept until the project changes.
    ///
    /// # Complexity
    /// O(1) once made, else O(p) pixels.
    pub fn thumbnail(&self, id: u32, scene: &Path) -> Result<Vec<u8>, Error> {
        let kept = self.folder(id).join("thumb.png");
        if let Ok(bytes) = std::fs::read(&kept) {
            return Ok(bytes);
        }
        let ad = self.get(id)?;
        // The second to last shot shows the product and the scene around it.
        let shot = template(ad.photos.len(), ad.anchor, ad.tall)
            .len()
            .saturating_sub(2);
        let composed = self.compose(id, &ad, scene, Some(shot))?;
        let size = (self.output.0.div_ceil(4), self.output.1.div_ceil(4));
        let made = frame(&composed, shot, 0, size).ok_or(Error::Missing)?;
        let bytes =
            picture::encode(made.width(), made.height(), made.data()).map_err(Error::Storage)?;
        // Drawing is done without the lock so that several can be drawn at once; the picture
        // is kept only if the project has not changed in the meantime.
        let _held = lock(&self.writing);
        if self.get(id)? == ad {
            write_atomically(&kept, &bytes).map_err(storage)?;
        }
        Ok(bytes)
    }

    /// Starts rendering on another thread.
    ///
    /// # Complexity
    /// O(s) to check the project; the render itself is O(f p).
    pub fn render(&self, id: u32, material: Material) -> Result<(), Error> {
        let ad = self.get(id)?;
        if ad.photos.is_empty() {
            return invalid("add a product photo first");
        }
        if ad.photos.iter().any(|p| !p.checked) {
            return invalid("check every photo before making the video");
        }
        {
            let mut board = lock(&self.board);
            if board.values().any(|r| matches!(r, Render::Working(..))) {
                return Err(Error::Busy);
            }
            board.insert(id, Render::Working(0, 1));
        }
        match self.prepare(id, &ad, &material) {
            Ok(job) => {
                let board = self.board.clone();
                std::thread::spawn(move || {
                    let end = match job.run(&board) {
                        Ok(()) => Render::Done,
                        Err(why) => Render::Failed(why),
                    };
                    lock(&board).insert(job.id, end);
                });
                Ok(())
            }
            Err(error) => {
                lock(&self.board).remove(&id);
                Err(error)
            }
        }
    }

    /// How the last render of a project stands.
    ///
    /// # Complexity
    /// O(log n).
    pub fn rendering(&self, id: u32) -> Option<Render> {
        lock(&self.board).get(&id).cloned()
    }

    /// The finished video, if any.
    ///
    /// # Complexity
    /// O(1).
    pub fn video(&self, id: u32) -> Option<PathBuf> {
        let path = self.folder(id).join("video.mp4");
        path.is_file().then_some(path)
    }

    /// Reads and composes everything a render needs, so that mistakes are told at once.
    ///
    /// # Complexity
    /// O(p) for the pixels of the scene and the photos.
    fn prepare(&self, id: u32, ad: &Ad, material: &Material) -> Result<Work, Error> {
        let mut scene = self.compose(id, ad, &material.scene, None)?;
        scene.captions = material
            .captions
            .iter()
            .map(|caption| caption.as_deref().map(read_picture).transpose())
            .collect::<Result<_, _>>()?;
        if let Some(clip) = &material.clip {
            // The animation is drawn small; two thirds of the output is its own size.
            let size = (self.output.0 * 2 / 3, self.output.1 * 2 / 3);
            scene.opening = self.tools.clip(clip, size).map_err(Error::Tool)?;
        }
        Ok(Work {
            id,
            scene,
            folder: self.folder(id),
            tools: self.tools.clone(),
            output: self.output,
            voice: ad.voice.trim().to_owned(),
            style: ad.style.clone(),
            speaker: ad.speaker.clone(),
        })
    }

    /// The scene with the product stood in it, once per photo that will be drawn: all of
    /// them for a video, or only the one shot `only` shows.
    ///
    /// # Complexity
    /// O(n p) for the n photos drawn; O(p) for one shot.
    fn compose(&self, id: u32, ad: &Ad, scene: &Path, only: Option<usize>) -> Result<Scene, Error> {
        let bytes = std::fs::read(scene).map_err(storage)?;
        let drawn = read_picture(&bytes)?;
        let whole = Area {
            x: 0.0,
            y: 0.0,
            width: drawn.width() as f32,
            height: drawn.height() as f32,
        };
        let empty = drawn.resample(whole, self.master.0, self.master.1);
        let shots = template(ad.photos.len(), ad.anchor, ad.tall);
        if shots.is_empty() {
            return invalid("add a product photo first");
        }
        let wanted = match only {
            Some(number) => match shots.get(number).ok_or(Error::Missing)?.source {
                Source::Product(photo) => Some(photo),
                Source::Opening => None,
            },
            None => None,
        };
        let stood = ad
            .photos
            .iter()
            .enumerate()
            .map(|(index, photo)| {
                if only.is_none() || wanted == Some(index) {
                    let cut = self.prepared(id, photo)?;
                    Ok(stand(&empty, &cut, ad.anchor, ad.tall))
                } else {
                    // Holds the place so that the shots still find theirs by number.
                    Ok(Picture::filled(1, 1, [0, 0, 0, 0]))
                }
            })
            .collect::<Result<Vec<_>, Error>>()?;
        Ok(Scene {
            empty,
            stood,
            opening: Vec::new(),
            captions: Vec::new(),
            shots,
        })
    }

    /// A cutout with its patches hidden and, if asked, its dust removed.
    ///
    /// # Complexity
    /// O(p) pixels.
    fn prepared(&self, id: u32, photo: &Photo) -> Result<Picture, Error> {
        let bytes = std::fs::read(self.cutout(id, photo.id)).map_err(storage)?;
        let mut made = hide(&read_picture(&bytes)?, &photo.patches);
        if photo.clean {
            made = despeckle(&made).0;
        }
        Ok(made)
    }

    /// The numbers of the projects on disk.
    ///
    /// # Complexity
    /// O(n).
    fn numbers(&self) -> Result<Vec<u32>, Error> {
        let entries = match std::fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(storage(error)),
        };
        Ok(entries
            .filter_map(|e| e.ok()?.file_name().to_str()?.parse().ok())
            .collect())
    }

    /// When the project was last worked on, in seconds since 1970: its settings or its video, whichever changed
    /// last.
    ///
    /// # Complexity
    /// O(1).
    pub fn touched(&self, id: u32) -> u64 {
        let folder = self.folder(id);
        crate::layout::latest_change(&[folder.join("ad.json"), folder.join("video.mp4")])
    }

    /// The folder of a project.
    ///
    /// # Complexity
    /// O(1).
    fn folder(&self, id: u32) -> PathBuf {
        self.root.join(id.to_string())
    }

    /// The file of a cutout.
    ///
    /// # Complexity
    /// O(1).
    fn cutout(&self, id: u32, photo: u32) -> PathBuf {
        self.folder(id).join(format!("{photo}.png"))
    }

    /// Stores a project file.
    ///
    /// # Complexity
    /// O(s) in its size.
    fn write(&self, id: u32, ad: &Ad) -> Result<(), Error> {
        let bytes = serde_json::to_vec_pretty(ad).map_err(|e| Error::Storage(e.to_string()))?;
        write_atomically(&self.folder(id).join("ad.json"), &bytes).map_err(storage)?;
        // The kept picture shows the project as it was; there may be none yet.
        let _ = std::fs::remove_file(self.folder(id).join("thumb.png"));
        Ok(())
    }
}

/// One render, owning all it needs.
struct Work {
    id: u32,
    scene: Scene,
    folder: PathBuf,
    tools: Arc<dyn Tools>,
    output: (u32, u32),
    voice: String,
    style: String,
    speaker: String,
}

impl Work {
    /// Writes the music, then every frame, then puts the video in place.
    ///
    /// # Complexity
    /// O(f p s) for f frames.
    fn run(&self, board: &Board) -> Result<(), String> {
        let video = self.folder.join("video.mp4");
        let partial = self.folder.join("video.part");
        let _ = std::fs::remove_file(&video);
        let total: u32 = self.scene.shots.iter().map(|s| s.frames).sum();
        let music = beat(total / FPS);
        let voice = (self.voice.as_str(), manner(&self.style, &self.speaker));
        let sound = soundtrack(self.tools.as_ref(), &self.folder, &music, voice)?;
        let mut encoder = self.tools.encoder(self.output, FPS, &sound, &partial)?;
        let mut done = 0;
        let ran = render(&self.scene, self.output, &mut |made| {
            encoder.frame(made.data())?;
            done += 1;
            lock(board).insert(self.id, Render::Working(done, total));
            Ok(())
        })
        .and_then(|()| encoder.finish())
        .and_then(|()| std::fs::rename(&partial, &video).map_err(|e| e.to_string()));
        if ran.is_err() {
            let _ = std::fs::remove_file(&partial);
        }
        ran
    }
}

/// The sound of a video, written into `folder`: `music`, with the words of `voice` spoken
/// over it in its manner when there are any.
///
/// # Complexity
/// O(n) samples; speaking is skipped when it was already done for the same script and narrator.
pub(crate) fn soundtrack(
    tools: &dyn Tools,
    folder: &Path,
    music: &[i16],
    (words, manner): (&str, &str),
) -> Result<PathBuf, String> {
    let under = folder.join("music.wav");
    write_atomically(&under, &wav::mono(RATE, music)).map_err(|e| e.to_string())?;
    if words.is_empty() {
        return Ok(under);
    }
    let spoken = folder.join("spoken.wav");
    let record = folder.join("spoken.txt");
    // Speaking takes far longer than anything else here, so it is done again only when the
    // manner, the words, the music or the narrator differ.
    let mut heard = 0u64;
    for sample in music {
        heard = heard
            .wrapping_mul(31)
            .wrapping_add(sample.unsigned_abs().into());
    }
    let narrator = tools.narrator_tag();
    let who = if narrator.is_empty() {
        String::new()
    } else {
        format!("{narrator}\n")
    };
    let script = format!("{manner}\n{who}{} {heard}\n{words}", music.len());
    let same = std::fs::read_to_string(&record).is_ok_and(|old| old == script);
    if !(same && spoken.is_file()) {
        let _ = std::fs::remove_file(&record);
        tools.narrate(words, manner, &under, &spoken)?;
        write_atomically(&record, script.as_bytes()).map_err(|e| e.to_string())?;
    }
    Ok(spoken)
}

/// The most characters a voice-over holds: about what fits in the video.
const MOST_SPOKEN: usize = 220;

/// The ways a voice-over can be spoken.
pub(crate) const STYLES: [&str; 3] = ["energetic", "friendly", "serious"];

/// Who can be asked to speak; empty leaves it to the style.
pub(crate) const SPEAKERS: [&str; 2] = ["woman", "man"];

/// The description of a voice given to the speech model.
///
/// # Complexity
/// O(1).
pub(crate) fn manner(style: &str, speaker: &str) -> &'static str {
    match (style, speaker) {
        ("energetic", "woman") => {
            "A young woman, energetic and excited advertising voice, fast pace"
        }
        ("energetic", _) => "A young man, energetic and excited advertising voice, fast pace",
        ("serious", "woman") => "A middle-aged woman, calm serious voice, confident, steady pace",
        ("serious", _) => "A middle-aged man, deep serious voice, confident, steady pace",
        (_, "man") => "A young man, friendly and warm voice, relaxed natural pace",
        _ => "A young woman, friendly and warm voice, relaxed natural pace",
    }
}

/// Refuses settings that could not be rendered or would not fit a frame.
///
/// # Complexity
/// O(s) in the size of the project.
fn check(ad: &Ad) -> Result<(), Error> {
    let share = |v: f32| (0.0..=1.0).contains(&v);
    if ad.name.trim().is_empty() || ad.name.chars().count() > 100 {
        return invalid("the name must have 1 to 100 characters");
    }
    if !(share(ad.anchor.0) && share(ad.anchor.1)) || !(0.05..=0.9).contains(&ad.tall) {
        return invalid("the product must stand inside the scene");
    }
    if ad
        .photos
        .iter()
        .any(|p| p.patches.len() > 20 || !p.patches.iter().flatten().all(|&v| share(v)))
    {
        return invalid("at most 20 hidden areas, inside the photo");
    }
    let long =
        |lines: &Vec<String>| lines.len() > 3 || lines.iter().any(|l| l.chars().count() > 60);
    if ad.captions.len() > 16 || ad.captions.iter().any(long) {
        return invalid("at most 3 lines of 60 characters a shot");
    }
    if ad.voice.chars().count() > MOST_SPOKEN {
        return invalid("the voice-over is limited to 220 characters");
    }
    if !(ad.speaker.is_empty() || SPEAKERS.contains(&ad.speaker.as_str())) {
        return invalid("the speaker is a woman or a man");
    }
    if !(ad.style.is_empty() || STYLES.contains(&ad.style.as_str())) {
        return invalid("the voice is energetic, friendly or serious");
    }
    Ok(())
}

/// A decoded PNG.
///
/// # Complexity
/// O(p) pixels.
fn read_picture(bytes: &[u8]) -> Result<Picture, Error> {
    let read = picture::decode(bytes).map_err(Error::Invalid)?;
    Picture::new(read.width, read.height, read.data)
        .ok_or_else(|| Error::Invalid("an empty picture".into()))
}

/// A refusal.
///
/// # Complexity
/// O(n) in the length of the reason.
fn invalid<T>(why: &str) -> Result<T, Error> {
    Err(Error::Invalid(why.to_owned()))
}

/// A storage failure.
///
/// # Complexity
/// O(n) in the length of its message.
fn storage(error: std::io::Error) -> Error {
    Error::Storage(error.to_string())
}

/// Locks, carrying on if another thread panicked: the data is only ever replaced whole.
///
/// # Complexity
/// O(1).
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::tools::Encoder;

    /// What the fake programs saw.
    #[derive(Default)]
    struct Seen {
        cut: Vec<Vec<u8>>,
        frames: u32,
        sound: u64,
        spoken: Vec<String>,
    }

    struct Fake {
        seen: Arc<Mutex<Seen>>,
        breaks: bool,
    }

    struct Sink(Arc<Mutex<Seen>>, PathBuf, bool);

    impl Encoder for Sink {
        fn frame(&mut self, rgba: &[u8]) -> Result<(), String> {
            assert_eq!(rgba.len(), 18 * 32 * 4);
            if self.2 {
                return Err("no space".into());
            }
            self.0.lock().unwrap().frames += 1;
            Ok(())
        }
        fn finish(self: Box<Self>) -> Result<(), String> {
            std::fs::write(&self.1, b"mp4").map_err(|e| e.to_string())
        }
    }

    impl Tools for Fake {
        fn narrate(
            &self,
            text: &str,
            manner: &str,
            music: &Path,
            out: &Path,
        ) -> Result<(), String> {
            let heard = std::fs::metadata(music).map_err(|e| e.to_string())?.len();
            assert!(heard > 0, "no music to speak over");
            self.seen
                .lock()
                .unwrap()
                .spoken
                .push(format!("{manner}|{text}"));
            std::fs::write(out, b"voice and music").map_err(|e| e.to_string())
        }
        fn join(&self, _: &[std::path::PathBuf], _: &Path, out: &Path) -> Result<(), String> {
            std::fs::write(out, b"mp4").map_err(|e| e.to_string())
        }
        fn resize(&self, _: &Path, _: u32, _: bool, out: &Path) -> Result<(), String> {
            std::fs::write(out, b"mp4").map_err(|e| e.to_string())
        }
        fn cut(&self, photo: &Path, out: &Path) -> Result<(), String> {
            let bytes = std::fs::read(photo).map_err(|e| e.to_string())?;
            self.seen.lock().unwrap().cut.push(bytes);
            let white = Picture::filled(10, 20, [250, 250, 250, 255]);
            let png = picture::encode(10, 20, white.data())?;
            std::fs::write(out, png).map_err(|e| e.to_string())
        }
        fn clip(&self, _: &Path, size: (u32, u32)) -> Result<Vec<Picture>, String> {
            Ok(vec![Picture::filled(size.0, size.1, [1, 2, 3, 255])])
        }
        fn encoder(
            &self,
            _: (u32, u32),
            _: u32,
            sound: &Path,
            out: &Path,
        ) -> Result<Box<dyn Encoder>, String> {
            self.seen.lock().unwrap().sound =
                std::fs::metadata(sound).map_err(|e| e.to_string())?.len();
            Ok(Box::new(Sink(
                self.seen.clone(),
                out.to_path_buf(),
                self.breaks,
            )))
        }
    }

    struct Bench {
        folder: PathBuf,
        ads: Ads,
        seen: Arc<Mutex<Seen>>,
    }

    fn bench(name: &str, breaks: bool) -> Bench {
        let folder =
            std::env::temp_dir().join(format!("sanggar-ads-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let seen = Arc::new(Mutex::new(Seen::default()));
        let tools = Arc::new(Fake {
            seen: seen.clone(),
            breaks,
        });
        let ads = Ads::new(&folder.join("ads"), tools, (36, 64), (18, 32));
        std::fs::create_dir_all(&folder).unwrap();
        let grey = picture::encode(9, 16, &[90, 90, 90, 255].repeat(9 * 16)).unwrap();
        std::fs::write(folder.join("scene.png"), grey).unwrap();
        Bench { folder, ads, seen }
    }

    impl Bench {
        fn material(&self) -> Material {
            Material {
                scene: self.folder.join("scene.png"),
                clip: Some(self.folder.join("clip.webm")),
                captions: Vec::new(),
            }
        }

        fn checked(&self) -> u32 {
            let id = self.ads.create("oli").unwrap();
            let mut ad = self.ads.add_photo(id, b"\x89PNG photo").unwrap();
            ad.photos[0].checked = true;
            self.ads.save(id, &ad).unwrap();
            id
        }

        fn wait(&self, id: u32) -> Render {
            for _ in 0..2000 {
                match self.ads.rendering(id) {
                    Some(Render::Working(..)) | None => {
                        std::thread::sleep(Duration::from_millis(10))
                    }
                    Some(end) => return end,
                }
            }
            panic!("the render never ended");
        }
    }

    #[test]
    fn a_project_survives_and_is_listed_newest_first() {
        let bench = bench("list", false);
        let first = bench.ads.create("satu").unwrap();
        let second = bench.ads.create("dua").unwrap();
        assert_eq!(
            bench.ads.list().unwrap(),
            vec![(second, "dua".into()), (first, "satu".into())]
        );
        let mut ad = bench.ads.get(first).unwrap();
        ad.background = Some(7);
        bench.ads.save(first, &ad).unwrap();
        assert_eq!(bench.ads.get(first).unwrap(), ad);
        assert_eq!(bench.ads.get(99), Err(Error::Missing));
    }

    #[test]
    fn settings_that_make_no_sense_are_refused() {
        let bench = bench("invalid", false);
        let id = bench.checked();
        let good = bench.ads.get(id).unwrap();
        let broken = [
            Ad {
                anchor: (1.5, 0.5),
                ..good.clone()
            },
            Ad {
                tall: 0.0,
                ..good.clone()
            },
            Ad {
                name: "x".repeat(200),
                ..good.clone()
            },
            Ad {
                captions: vec![vec!["a".repeat(100)]],
                ..good.clone()
            },
            Ad {
                photos: vec![Photo {
                    id: 42,
                    ..good.photos[0].clone()
                }],
                ..good.clone()
            },
        ];
        for ad in broken {
            assert!(
                matches!(bench.ads.save(id, &ad), Err(Error::Invalid(_))),
                "{ad:?}"
            );
        }
    }

    #[test]
    fn a_photo_is_cut_and_shown_with_its_patch_hidden() {
        let bench = bench("photo", false);
        let id = bench.ads.create("oli").unwrap();
        assert!(matches!(
            bench.ads.add_photo(id, b"text"),
            Err(Error::Invalid(_))
        ));
        let mut ad = bench.ads.add_photo(id, b"\xff\xd8\xff jpeg").unwrap();
        assert_eq!(
            bench.seen.lock().unwrap().cut,
            vec![b"\xff\xd8\xff jpeg".to_vec()]
        );
        assert!(!ad.photos[0].checked);
        let plain = picture::decode(&bench.ads.photo(id, ad.photos[0].id).unwrap()).unwrap();
        assert_eq!((plain.width, plain.height), (10, 20));
        ad.photos[0].patches = vec![[0.0, 0.0, 1.0, 0.5]];
        bench.ads.save(id, &ad).unwrap();
        assert!(bench.ads.photo(id, ad.photos[0].id).is_ok());
        assert_eq!(bench.ads.photo(id, 9), Err(Error::Missing));
    }

    #[test]
    fn a_removed_photo_can_be_put_back() {
        let bench = bench("undo", false);
        let id = bench.ads.create("oli").unwrap();
        let ad = bench.ads.add_photo(id, b"\x89PNG photo").unwrap();
        let without = Ad {
            photos: Vec::new(),
            ..ad.clone()
        };
        bench.ads.save(id, &without).unwrap();
        bench.ads.save(id, &ad).unwrap();
        assert_eq!(bench.ads.get(id).unwrap().photos, ad.photos);
    }

    #[test]
    fn written_words_are_spoken_over_the_music() {
        let bench = bench("voice", false);
        let id = bench.checked();
        bench.ads.render(id, bench.material()).unwrap();
        assert_eq!(bench.wait(id), Render::Done);
        let music_only = bench.seen.lock().unwrap().sound;
        assert!(bench.seen.lock().unwrap().spoken.is_empty());
        let ad = Ad {
            voice: "Ready to ride?".into(),
            style: "serious".into(),
            ..bench.ads.get(id).unwrap()
        };
        bench.ads.save(id, &ad).unwrap();
        bench.ads.render(id, bench.material()).unwrap();
        assert_eq!(bench.wait(id), Render::Done);
        let seen = bench.seen.lock().unwrap();
        assert_eq!(seen.spoken.len(), 1);
        assert!(seen.spoken[0].contains("serious"), "{}", seen.spoken[0]);
        assert!(seen.spoken[0].ends_with("|Ready to ride?"));
        assert_ne!(seen.sound, music_only, "the video got the music alone");
    }

    #[test]
    fn a_voice_over_has_to_fit_the_video() {
        let bench = bench("long-voice", false);
        let id = bench.checked();
        let good = bench.ads.get(id).unwrap();
        for ad in [
            Ad {
                voice: "a".repeat(221),
                ..good.clone()
            },
            Ad {
                style: "shouting".into(),
                ..good.clone()
            },
        ] {
            assert!(matches!(bench.ads.save(id, &ad), Err(Error::Invalid(_))));
        }
    }

    #[test]
    fn the_music_gives_way_to_the_voice() {
        let args =
            crate::tools::mix_args(Path::new("m.wav"), Path::new("v.wav"), Path::new("o.wav"));
        let line = args.join(" ");
        assert!(line.contains("-i m.wav -i v.wav"), "{line}");
        assert!(line.contains("sidechaincompress"), "{line}");
        assert!(line.contains("duration=first"), "{line}");
        assert!(line.ends_with("o.wav"), "{line}");
    }

    #[test]
    fn a_preview_reads_only_the_photo_it_shows() {
        let bench = bench("preview-one", false);
        let id = bench.checked();
        let second = bench.ads.add_photo(id, b"\x89PNG other").unwrap().photos[1].id;
        std::fs::remove_file(bench.ads.cutout(id, second)).unwrap();
        assert!(bench.ads.preview(id, &bench.material().scene, 1).is_ok());
    }

    #[test]
    fn a_thumbnail_is_drawn_once_until_the_project_changes() {
        let bench = bench("thumb", false);
        let id = bench.checked();
        let scene = bench.material().scene;
        let first = bench.ads.thumbnail(id, &scene).unwrap();
        let gone = bench.ads.cutout(id, 1);
        let kept = std::fs::read(&gone).unwrap();
        std::fs::remove_file(&gone).unwrap();
        assert_eq!(bench.ads.thumbnail(id, &scene).unwrap(), first);
        std::fs::write(&gone, kept).unwrap();
        let moved = Ad {
            anchor: (0.2, 0.9),
            ..bench.ads.get(id).unwrap()
        };
        bench.ads.save(id, &moved).unwrap();
        assert_ne!(bench.ads.thumbnail(id, &scene).unwrap(), first);
    }

    #[test]
    fn a_voice_is_recorded_again_only_when_the_words_change() {
        let bench = bench("voice-cache", false);
        let id = bench.checked();
        let say = |words: &str| {
            let ad = Ad {
                voice: words.into(),
                ..bench.ads.get(id).unwrap()
            };
            bench.ads.save(id, &ad).unwrap();
            bench.ads.render(id, bench.material()).unwrap();
            assert_eq!(bench.wait(id), Render::Done);
            bench.seen.lock().unwrap().spoken.len()
        };
        assert_eq!(say("one"), 1);
        assert_eq!(say("one"), 1);
        assert_eq!(say("two"), 2);
    }

    #[test]
    fn nothing_is_rendered_before_every_photo_is_checked() {
        let bench = bench("unchecked", false);
        let id = bench.ads.create("oli").unwrap();
        assert!(matches!(
            bench.ads.render(id, bench.material()),
            Err(Error::Invalid(_))
        ));
        bench.ads.add_photo(id, b"\x89PNG photo").unwrap();
        assert!(matches!(
            bench.ads.render(id, bench.material()),
            Err(Error::Invalid(_))
        ));
        assert_eq!(bench.ads.video(id), None);
    }

    #[test]
    fn a_checked_project_renders_fifteen_seconds_with_music() {
        let bench = bench("render", false);
        let id = bench.checked();
        let png = bench
            .ads
            .preview(id, &bench.folder.join("scene.png"), 1)
            .unwrap();
        assert_eq!(picture::decode(&png).unwrap().width, 18);
        bench.ads.render(id, bench.material()).unwrap();
        assert_eq!(bench.wait(id), Render::Done);
        assert_eq!(bench.seen.lock().unwrap().frames, 360);
        assert_eq!(bench.seen.lock().unwrap().sound, 44 + 15 * 44_100 * 2);
        assert_eq!(std::fs::read(bench.ads.video(id).unwrap()).unwrap(), b"mp4");
    }

    #[test]
    fn a_failed_render_says_why_and_leaves_no_video() {
        let bench = bench("broken", true);
        let id = bench.checked();
        bench.ads.render(id, bench.material()).unwrap();
        assert_eq!(bench.wait(id), Render::Failed("no space".into()));
        assert_eq!(bench.ads.video(id), None);
    }

    #[test]
    fn the_speaker_chooses_a_woman_or_a_man() {
        for style in STYLES.iter().copied().chain([""]) {
            assert!(manner(style, "woman").contains("woman"), "{style}");
            let man = manner(style, "man");
            assert!(man.contains(" man,") && !man.contains("woman"), "{style}");
        }
        // Left open, each style keeps the voice it always had.
        assert!(manner("friendly", "").contains("woman"));
        assert!(manner("serious", "").contains(" man,"));
        assert!(SPEAKERS.contains(&"woman") && !SPEAKERS.contains(&"robot"));
    }
}
