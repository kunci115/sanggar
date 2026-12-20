//! Films told in scenes: projects kept as files, joined on their own thread.
//!
//! The pictures and clips are ordinary jobs; a project only remembers their numbers.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use sanggar_ad::music::{RATE, beat};
use sanggar_core::story::{caption_chunks, look};
use sanggar_media::file::write_atomically;
use serde::{Deserialize, Serialize};

use crate::ads::{Error, Render, SPEAKERS, STYLES, manner, soundtrack};
use crate::tools::{CLIP_SECONDS, FADE, Tools, VOICE_DELAY, read_times};

/// The most scenes a film holds.
pub const MOST_SCENES: usize = 15;

/// The most characters of one scene's narration.
const MOST_SPOKEN: usize = 120;

/// One scene.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scene {
    /// What is seen.
    pub text: String,
    /// What moves; empty for gentle movement.
    #[serde(default)]
    pub moves: String,
    /// What the narrator says as the scene starts; empty for silence.
    #[serde(default)]
    pub say: String,
    /// How far the picture may leave the first one, in percent; 0 means the usual.
    #[serde(default)]
    pub change: u8,
    /// The job that drew it.
    #[serde(default)]
    pub still: Option<u64>,
    /// The job that set it in motion.
    #[serde(default)]
    pub clip: Option<u64>,
    /// A clip made outside the queue (a still held, or one made online): its file in the
    /// project's folder. When there is one it is used instead of `clip`.
    #[serde(default)]
    pub moved: Option<String>,
}

/// How a clip made outside the queue is going.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Moving {
    /// Being made.
    Working,
    /// It came to nothing, and why.
    Failed(String),
}

/// One scene to set in motion online: its number, its picture and what moves.
#[derive(Debug, Clone)]
pub struct Online {
    /// Which scene.
    pub number: usize,
    /// Its picture, a PNG.
    pub picture: PathBuf,
    /// What the clip shows.
    pub prompt: String,
}

/// A project.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Story {
    /// Name shown in the list.
    pub name: String,
    /// One of the looks.
    #[serde(default)]
    pub look: String,
    /// Upright (9:16) rather than wide.
    #[serde(default)]
    pub tall: bool,
    /// What is in every scene.
    #[serde(default)]
    pub always: String,
    /// How the camera moves in every shot.
    #[serde(default)]
    pub camera: String,
    /// Keep people and vehicles out of scenes that mention none.
    #[serde(default)]
    pub alone: bool,
    /// Lay a short whoosh over the sound at each cut.
    #[serde(default)]
    pub whoosh: bool,
    /// Words set as an animated card after the last scene; empty for none.
    #[serde(default)]
    pub card: String,
    /// The scenes in order.
    #[serde(default)]
    pub scenes: Vec<Scene>,
    /// The job that drew the picture all others start from.
    #[serde(default)]
    pub anchor: Option<u64>,
    /// Clips of about 720p rather than 480p.
    #[serde(default)]
    pub hd: bool,
    /// How they are spoken; empty means friendly.
    #[serde(default)]
    pub tone: String,
    /// `woman` or `man`; empty leaves it to the tone.
    #[serde(default)]
    pub speaker: String,
    /// Whether a beat plays under it.
    #[serde(default)]
    pub music: bool,
}

/// What the agent drafts for a film: who is in every scene, and the scenes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Draft {
    /// What is in every scene: the recurring characters, described the same way each time.
    pub always: String,
    /// The scenes in order, with only their words filled in.
    pub scenes: Vec<Scene>,
}

/// How to write a short film told in painted scenes.
///
/// # Complexity
/// O(1).
pub fn instructions() -> String {
    "You write a short vertical animated film that tells a true or invented story, one \
     painted picture per scene, about two seconds each. Answer with JSON only: 'always' is one \
     sentence describing the recurring characters (age, hair, clothes, one trait) so every \
     picture draws them the same way. Say what each one is by its species and body, such as 'a mouse, a small grey furry \
     animal with round ears'; never write the words person, people or human for an animal, \
     because the painter then draws one; 'scenes' is 6 to 15 items. Each scene has 'text', what \
     is SEEN in one still picture: one clear subject, a dramatic angle or a close-up of the \
     main character in an extreme pose or mood (never write the word face), the place and what is happening, never a list of \
     events; 'moves', how the camera or the subject moves (the camera always moves: push in, \
     track sideways, crane up, whip pan); and 'say', what the narrator says as the scene \
     starts: a very short sentence of at most 6 words, because a scene lasts only two seconds and speech runs at about two and a half words a second, in exactly the language the request is \
     written in and never another. The first scene is the most dramatic moment of the story \
     and the last one is the twist or the lesson. Name places and things plainly so they can \
     be drawn."
        .to_owned()
}

/// The shape the agent's answer must have.
///
/// # Complexity
/// O(1).
pub fn schema() -> serde_json::Value {
    let text = |most: u32| serde_json::json!({ "type": "string", "maxLength": most });
    serde_json::json!({
        "type": "object",
        "required": ["always", "scenes"],
        "properties": {
            "always": text(250),
            "scenes": {
                "type": "array", "minItems": 3, "maxItems": MOST_SCENES,
                "items": {
                    "type": "object",
                    "required": ["text", "moves", "say"],
                    "properties": { "text": text(250), "moves": text(120), "say": text(110) }
                }
            }
        }
    })
}

/// The draft in the agent's answer, every text cut to what a film allows.
///
/// # Complexity
/// O(n) in the length of the answer.
pub fn read_draft(answer: &str) -> Result<Draft, String> {
    let found: serde_json::Value =
        serde_json::from_str(answer).map_err(|_| "the agent did not answer with JSON")?;
    let tidy = |value: Option<&serde_json::Value>, most: usize| -> String {
        let words = value.and_then(serde_json::Value::as_str).unwrap_or("");
        words
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(most)
            .collect()
    };
    let scenes: Vec<Scene> = found
        .get("scenes")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .map(|one| Scene {
            text: tidy(one.get("text"), 250),
            moves: tidy(one.get("moves"), 120),
            say: tidy(one.get("say"), MOST_SPOKEN),
            ..Scene::default()
        })
        .filter(|scene| !scene.text.is_empty())
        .take(MOST_SCENES)
        .collect();
    if scenes.len() < 2 {
        return Err("the agent wrote too little; try describing the story again".to_owned());
    }
    Ok(Draft {
        always: tidy(found.get("always"), 250),
        scenes,
    })
}

/// The films under one folder.
pub struct Stories {
    root: PathBuf,
    tools: Arc<dyn Tools>,
    writing: Arc<Mutex<()>>,
    board: Arc<Mutex<BTreeMap<u32, Render>>>,
    moving: Arc<Mutex<BTreeMap<(u32, usize), Moving>>>,
}

impl Stories {
    /// Films kept under `root`.
    ///
    /// # Complexity
    /// O(1).
    pub fn new(root: &Path, tools: Arc<dyn Tools>) -> Self {
        Self {
            root: root.to_path_buf(),
            tools,
            writing: Arc::default(),
            board: Arc::default(),
            moving: Arc::default(),
        }
    }

    /// A new empty project; its number.
    ///
    /// # Complexity
    /// O(n) projects.
    pub fn create(&self, name: &str) -> Result<u32, Error> {
        let story = Story {
            name: name.to_owned(),
            look: "film".to_owned(),
            tall: true,
            alone: true,
            ..Story::default()
        };
        check(&story)?;
        let _held = lock(&self.writing);
        let id = self.numbers()?.into_iter().max().unwrap_or(0) + 1;
        std::fs::create_dir_all(self.folder(id)).map_err(storage)?;
        self.write(id, &story)?;
        Ok(id)
    }

    /// Every project's number and name, newest first.
    ///
    /// # Complexity
    /// O(n log n) projects.
    pub fn list(&self) -> Result<Vec<(u32, String)>, Error> {
        Ok(self
            .numbers()?
            .into_iter()
            .rev()
            .filter_map(|id| self.get(id).ok().map(|story| (id, story.name)))
            .collect())
    }

    /// One project.
    ///
    /// # Complexity
    /// O(s) in its size.
    pub fn get(&self, id: u32) -> Result<Story, Error> {
        let path = self.folder(id).join("story.json");
        let bytes = std::fs::read(path).map_err(|_| Error::Missing)?;
        serde_json::from_slice(&bytes).map_err(|e| Error::Storage(e.to_string()))
    }

    /// Takes the words and choices of `asked`, keeping the work that still matches them.
    ///
    /// # Complexity
    /// O(s log s) in its size.
    pub fn save(&self, id: u32, asked: &Story) -> Result<Story, Error> {
        check(asked)?;
        let _held = lock(&self.writing);
        let old = self.get(id)?;
        // Another look, shape or subject means every picture has to be drawn again.
        let redraw = (&old.look, old.tall, &old.always, old.alone)
            != (&asked.look, asked.tall, &asked.always, asked.alone);
        let refilm = (old.hd, &old.camera) != (asked.hd, &asked.camera);
        let mut known: BTreeMap<String, Vec<Scene>> = BTreeMap::new();
        if !redraw {
            for scene in old.scenes.into_iter().rev() {
                known.entry(scene.text.clone()).or_default().push(scene);
            }
        }
        // Job numbers come only from what is kept here, never from what was sent. A picture
        // is kept while its words and freedom are; its clip while the movement and size are.
        let scenes = asked
            .scenes
            .iter()
            .map(|scene| {
                let kept = known.get_mut(&scene.text).and_then(Vec::pop);
                let still = kept
                    .as_ref()
                    .filter(|k| k.change == scene.change)
                    .and_then(|k| k.still);
                let motion = kept.filter(|k| still.is_some() && k.moves == scene.moves && !refilm);
                Scene {
                    still,
                    clip: motion.as_ref().and_then(|k| k.clip),
                    moved: motion.and_then(|k| k.moved),
                    ..scene.clone()
                }
            })
            .collect();
        let story = Story {
            scenes,
            anchor: old.anchor.filter(|_| !redraw),
            ..asked.clone()
        };
        self.write(id, &story)?;
        Ok(story)
    }

    /// Records a job: `change` is applied to the project as it is now.
    ///
    /// # Complexity
    /// O(s) in its size.
    pub fn record(&self, id: u32, change: impl FnOnce(&mut Story)) -> Result<Story, Error> {
        let _held = lock(&self.writing);
        let mut story = self.get(id)?;
        change(&mut story);
        self.write(id, &story)?;
        Ok(story)
    }

    /// The same films, to be used from another thread.
    ///
    /// # Complexity
    /// O(1).
    fn twin(&self) -> Self {
        Self {
            root: self.root.clone(),
            tools: self.tools.clone(),
            writing: self.writing.clone(),
            board: self.board.clone(),
            moving: self.moving.clone(),
        }
    }

    /// A new file name for a clip of scene `number` made outside the queue.
    ///
    /// # Complexity
    /// O(1).
    fn moved_name(number: usize) -> String {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_millis());
        format!("moved-{number}-{stamp}.mp4")
    }

    /// The clip of scene `number` that was made outside the queue, if its file is there.
    ///
    /// # Complexity
    /// O(1).
    #[must_use]
    pub fn moved_file(&self, id: u32, scene: &Scene) -> Option<PathBuf> {
        let name = scene.moved.as_deref()?;
        let plain = name.starts_with("moved-")
            && name.ends_with(".mp4")
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-.".contains(c));
        let path = self.folder(id).join(name);
        (plain && path.is_file()).then_some(path)
    }

    /// How the clips of project `id` made outside the queue are going, by scene number.
    ///
    /// # Complexity
    /// O(m) for m clips in the making.
    #[must_use]
    pub fn moving(&self, id: u32) -> BTreeMap<usize, Moving> {
        lock(&self.moving)
            .iter()
            .filter(|((story, _), _)| *story == id)
            .map(|((_, number), state)| (*number, state.clone()))
            .collect()
    }

    /// Keeps scene `number` as a still picture: a clip of the usual length in which nothing
    /// moves, so the film can be made with no motion model at all.
    ///
    /// # Complexity
    /// O(f p) for the frames of one clip.
    pub fn hold(&self, id: u32, number: usize, picture: &Path) -> Result<(), Error> {
        let name = Self::moved_name(number);
        self.tools
            .fit_clip(picture, true, &self.folder(id).join(&name))
            .map_err(Error::Tool)?;
        self.record(id, |story| {
            if let Some(scene) = story.scenes.get_mut(number) {
                scene.moved = Some(name);
                scene.clip = None;
            }
        })?;
        Ok(())
    }

    /// Sets scenes in motion online, one after the other on another thread: each picture and
    /// its prompt go to the service, and the clip that comes back is cut to the usual length.
    /// A scene that fails says why and the others still go on. Costs credits at the service.
    ///
    /// # Complexity
    /// O(s) here; the service takes minutes a clip.
    pub fn move_online(
        &self,
        id: u32,
        asked: Vec<Online>,
        key: String,
        clip: crate::elevenclip::Clip,
    ) {
        {
            let mut moving = lock(&self.moving);
            for one in &asked {
                moving.insert((id, one.number), Moving::Working);
            }
        }
        let films = self.twin();
        std::thread::spawn(move || {
            for one in asked {
                let end = films.one_online(id, &one, &key, &clip);
                let mut moving = lock(&films.moving);
                match end {
                    Ok(()) => moving.remove(&(id, one.number)),
                    Err(why) => moving.insert((id, one.number), Moving::Failed(why)),
                };
            }
        });
    }

    /// Makes one clip online and records it.
    ///
    /// # Complexity
    /// O(p) for the picture; the service dominates.
    fn one_online(
        &self,
        id: u32,
        one: &Online,
        key: &str,
        clip: &crate::elevenclip::Clip,
    ) -> Result<(), String> {
        use base64::Engine as _;
        let bytes = std::fs::read(&one.picture).map_err(|e| e.to_string())?;
        let picture = base64::engine::general_purpose::STANDARD.encode(bytes);
        let folder = self.folder(id);
        let raw = folder.join(format!("online-{}.mp4", one.number));
        clip.make(key, &one.prompt, Some(("image/png", &picture)), &raw)?;
        let name = Self::moved_name(one.number);
        let cut = self.tools.fit_clip(&raw, false, &folder.join(&name));
        let _ = std::fs::remove_file(&raw);
        cut?;
        self.record(id, |story| {
            if let Some(scene) = story.scenes.get_mut(one.number) {
                scene.moved = Some(name);
                scene.clip = None;
            }
        })
        .map(|_| ())
        .map_err(|e| format!("{e:?}"))
    }

    /// Has the agent draft the scenes of a film about `topic`. Nothing is saved: the person
    /// reads and changes it first.
    ///
    /// # Complexity
    /// O(n) in the answer; the model dominates.
    pub fn direct(&self, topic: &str) -> Result<Draft, Error> {
        if !(3..=500).contains(&topic.trim().chars().count()) {
            return Err(Error::Invalid(
                "say what the story is about, in 3 to 500 characters".to_owned(),
            ));
        }
        let answer = self
            .tools
            .write(&instructions(), topic.trim(), &schema())
            .map_err(Error::Tool)?;
        read_draft(&answer).map_err(Error::Tool)
    }

    /// Starts joining `clips` into the film on another thread.
    ///
    /// # Complexity
    /// O(s) to check; the film itself is O(f p).
    pub fn render(&self, id: u32, clips: Vec<PathBuf>) -> Result<(), Error> {
        let story = self.get(id)?;
        if clips.is_empty() || clips.len() != story.scenes.len() {
            return Err(Error::Invalid(
                "every scene needs its clip first".to_owned(),
            ));
        }
        {
            let mut board = lock(&self.board);
            if board.values().any(|r| matches!(r, Render::Working(..))) {
                return Err(Error::Busy);
            }
            board.insert(id, Render::Working(0, 1));
        }
        let (board, tools, folder) = (self.board.clone(), self.tools.clone(), self.folder(id));
        std::thread::spawn(move || {
            let end = match film(tools.as_ref(), &folder, &story, &clips) {
                Ok(()) => Render::Done,
                Err(why) => Render::Failed(why),
            };
            lock(&board).insert(id, end);
        });
        Ok(())
    }

    /// How the last join of a project stands.
    ///
    /// # Complexity
    /// O(log n).
    pub fn rendering(&self, id: u32) -> Option<Render> {
        lock(&self.board).get(&id).cloned()
    }

    /// The finished film, if any.
    ///
    /// # Complexity
    /// O(1).
    pub fn video(&self, id: u32) -> Option<PathBuf> {
        let path = self.folder(id).join("film.mp4");
        path.is_file().then_some(path)
    }

    /// Whether the film was made before the project last changed: a scene was redone or its
    /// words were written again since the film was put together. False when there is no film.
    ///
    /// # Complexity
    /// O(1).
    pub fn film_is_old(&self, id: u32) -> bool {
        let film = self.film_made(id);
        film != 0 && crate::layout::latest_change(&[self.folder(id).join("story.json")]) > film
    }

    /// When the film was put together, in seconds since 1970; 0 when there is none.
    ///
    /// # Complexity
    /// O(1).
    pub fn film_made(&self, id: u32) -> u64 {
        crate::layout::latest_change(&[self.folder(id).join("film.mp4")])
    }

    /// When the project was last worked on, in seconds since 1970: its words or its film, whichever changed
    /// last.
    ///
    /// # Complexity
    /// O(1).
    pub fn touched(&self, id: u32) -> u64 {
        let folder = self.folder(id);
        crate::layout::latest_change(&[folder.join("story.json"), folder.join("film.mp4")])
    }

    /// The picture the film starts from, when the person gave one.
    ///
    /// # Complexity
    /// O(1).
    pub fn reference(&self, id: u32) -> Option<PathBuf> {
        ["png", "jpg"]
            .iter()
            .map(|kind| self.folder(id).join(format!("reference.{kind}")))
            .find(|path| path.is_file())
    }

    /// Keeps a picture the film's first scene is drawn from; empty bytes take it away.
    ///
    /// # Complexity
    /// O(s) in the size of the picture.
    pub fn set_reference(&self, id: u32, bytes: &[u8]) -> Result<(), Error> {
        self.get(id)?;
        for kind in ["png", "jpg"] {
            let _ = std::fs::remove_file(self.folder(id).join(format!("reference.{kind}")));
        }
        if bytes.is_empty() {
            return Ok(());
        }
        if bytes.len() > MOST_REFERENCE {
            return Err(Error::Invalid("the picture is larger than 8 MB".to_owned()));
        }
        let kind = if bytes.starts_with(b"\x89PNG") {
            "png"
        } else if bytes.starts_with(b"\xff\xd8\xff") {
            "jpg"
        } else {
            return Err(Error::Invalid(
                "a starting picture must be a PNG or JPEG".to_owned(),
            ));
        };
        write_atomically(&self.folder(id).join(format!("reference.{kind}")), bytes).map_err(storage)
    }

    /// Looks over a finished film and lists what is worth mending.
    ///
    /// # Complexity
    /// O(f p) for f frames of p pixels.
    pub fn check(&self, id: u32) -> Result<crate::review::Report, String> {
        let video = self.video(id).ok_or("the film is not made yet")?;
        Ok(crate::review::read(&self.tools.inspect(&video)?))
    }

    /// A contact sheet of a finished film, drawn when asked for and kept beside it.
    ///
    /// # Complexity
    /// O(f p) for f frames of p pixels.
    pub fn sheet(&self, id: u32) -> Result<PathBuf, String> {
        let video = self.video(id).ok_or("the film is not made yet")?;
        let out = self.folder(id).join("sheet.png");
        let seconds = self.check(id).map(|r| r.seconds).unwrap_or(0.0);
        self.tools.sheet(&video, seconds, &out)?;
        Ok(out)
    }

    /// Where a project keeps its files.
    ///
    /// # Complexity
    /// O(1).
    fn folder(&self, id: u32) -> PathBuf {
        self.root.join(id.to_string())
    }

    /// The numbers of the projects on disk.
    ///
    /// # Complexity
    /// O(n).
    fn numbers(&self) -> Result<BTreeSet<u32>, Error> {
        let entries = match std::fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(BTreeSet::new());
            }
            Err(error) => return Err(storage(error)),
        };
        Ok(entries
            .filter_map(Result::ok)
            .filter_map(|entry| entry.file_name().to_str()?.parse().ok())
            .collect())
    }

    /// Replaces a project file whole.
    ///
    /// # Complexity
    /// O(s) in its size.
    fn write(&self, id: u32, story: &Story) -> Result<(), Error> {
        let bytes = serde_json::to_vec_pretty(story).map_err(|e| Error::Storage(e.to_string()))?;
        write_atomically(&self.folder(id).join("story.json"), &bytes).map_err(storage)
    }
}

/// Makes the film of `story` from its clips.
///
/// # Complexity
/// O(f p) for f frames of p pixels.
fn film(tools: &dyn Tools, folder: &Path, story: &Story, clips: &[PathBuf]) -> Result<(), String> {
    let count = clips.len() as f64;
    let seconds = (count * CLIP_SECONDS - (count - 1.0) * FADE).ceil() as u32;
    let music = if story.music {
        beat(seconds)
    } else {
        vec![0; seconds as usize * RATE as usize]
    };
    let script = script(story);
    let voice = (script.as_str(), manner(&story.tone, &story.speaker));
    let sound = soundtrack(tools, folder, &music, voice)?;
    let part = folder.join("film.part");
    let video = folder.join("film.mp4");
    let made = tools
        .join(clips, &sound, &part)
        .and_then(|()| burn_captions(tools, story, &part))
        .and_then(|()| add_whoosh(tools, story, &part))
        .and_then(|()| add_card(tools, story, &part))
        .and_then(|()| std::fs::rename(&part, &video).map_err(|e| e.to_string()));
    if made.is_err() {
        // A half-made file is of no use; it may not even exist.
        let _ = std::fs::remove_file(&part);
    }
    made
}

/// Burns the narration into the film as short captions, each shown while it is spoken: when
/// the voice wrote down when it said each line, the captions follow it, and when it did not,
/// they take about 0.4 s a word from the start of their scene. A film that cannot be captioned
/// stays as it is.
///
/// # Complexity
/// O(w) for w narrated words, and the video pass O(f p).
fn burn_captions(tools: &dyn Tools, story: &Story, film: &Path) -> Result<(), String> {
    let mut said = spoken_times(story, film).into_iter().flatten();
    let mut cards = Vec::new();
    for (number, scene) in story.scenes.iter().enumerate() {
        let start = number as f64 * (CLIP_SECONDS - FADE);
        let chunks = caption_chunks(&scene.say);
        let room = CLIP_SECONDS - FADE;
        let words = scene.say.split_whitespace().count().max(1) as f64;
        // About 0.4 s a word, squeezed into the scene when it would not fit.
        let guess = (start, start + (room / words).min(0.4) * words);
        let (from, until) = if chunks.is_empty() {
            guess
        } else {
            said.next().unwrap_or(guess)
        };
        let mut at = from;
        for chunk in chunks {
            let length = (until - from) * chunk.split_whitespace().count() as f64 / words;
            cards.push((chunk, at, at + length));
            at += length;
        }
    }
    if cards.is_empty() {
        return Ok(());
    }
    let captioned = film.with_extension("captioned");
    if tools.caption(film, &cards, &captioned).is_ok() {
        std::fs::rename(&captioned, film).map_err(|e| e.to_string())?;
    }
    let _ = std::fs::remove_file(&captioned);
    Ok(())
}

/// When each narrated line is heard in the film, if the voice wrote it down beside its sound:
/// one pair for every scene that has words, in order, and none when they do not add up.
///
/// # Complexity
/// O(s) in the size of the project.
fn spoken_times(story: &Story, film: &Path) -> Option<Vec<(f64, f64)>> {
    let times = read_times(&std::fs::read_to_string(film.with_file_name("spoken.times")).ok()?)?;
    let lines = story
        .scenes
        .iter()
        .filter(|s| !s.say.trim().is_empty())
        .count();
    // The voice is held back in the mix, so what it wrote down is that much later in the film.
    (times.len() == lines).then(|| {
        times
            .into_iter()
            .map(|(a, b)| (a + VOICE_DELAY, b + VOICE_DELAY))
            .collect()
    })
}

/// The seconds at which one scene gives way to the next.
///
/// # Complexity
/// O(s) scenes.
pub fn cut_times(scenes: usize) -> Vec<f64> {
    (1..scenes)
        .map(|n| n as f64 * (CLIP_SECONDS - FADE))
        .collect()
}

/// Lays a whoosh over each cut when the story asks for it. A film that cannot be given them stays
/// as it is.
///
/// # Complexity
/// O(f p) for f frames of p pixels.
fn add_whoosh(tools: &dyn Tools, story: &Story, film: &Path) -> Result<(), String> {
    if !story.whoosh || story.scenes.len() < 2 {
        return Ok(());
    }
    let sounded = film.with_extension("whooshed");
    if tools
        .whoosh(film, &cut_times(story.scenes.len()), &sounded)
        .is_ok()
    {
        std::fs::rename(&sounded, film).map_err(|e| e.to_string())?;
    }
    let _ = std::fs::remove_file(&sounded);
    Ok(())
}

/// Sets the story's closing words as an animated card after the film. A film that cannot be
/// given one (no Chrome, no Node) stays as it is.
///
/// # Complexity
/// O(f p) for f frames of p pixels.
fn add_card(tools: &dyn Tools, story: &Story, film: &Path) -> Result<(), String> {
    let words: String = story.card.chars().take(MOST_CARD).collect();
    if words.trim().is_empty() {
        return Ok(());
    }
    let carded = film.with_extension("carded");
    if tools.end_card(film, words.trim(), &carded).is_ok() {
        std::fs::rename(&carded, film).map_err(|e| e.to_string())?;
    }
    let _ = std::fs::remove_file(&carded);
    Ok(())
}

/// The most bytes of a starting picture.
pub const MOST_REFERENCE: usize = 8 * 1024 * 1024;

/// The most characters an end card carries.
pub const MOST_CARD: usize = 80;

/// What the voice program is given: a line for each scene that has words, with the second
/// its scene starts.
///
/// # Complexity
/// O(s) in the size of the project.
fn script(story: &Story) -> String {
    let lines = story
        .scenes
        .iter()
        .enumerate()
        .filter_map(|(number, scene)| {
            let words = scene.say.split_whitespace().collect::<Vec<_>>().join(" ");
            let starts = number as f64 * (CLIP_SECONDS - FADE);
            (!words.is_empty()).then(|| format!("@{starts:.2} {words}"))
        });
    lines.collect::<Vec<_>>().join("\n")
}

/// Refuses what could not be drawn, filmed or spoken.
///
/// # Complexity
/// O(s) in the size of the project.
fn check(story: &Story) -> Result<(), Error> {
    let refuse = |why: &str| Err(Error::Invalid(why.to_owned()));
    let name = story.name.chars().count();
    if story.name.trim().is_empty() || name > 60 {
        return refuse("the name has 1 to 60 characters");
    }
    if look(&story.look).is_none() {
        return refuse("the look is film, tv, retro, ink or real");
    }
    if story.scenes.len() > MOST_SCENES {
        return refuse("at most 15 scenes");
    }
    let long = |text: &str| text.chars().count() > 300;
    if long(&story.always) || long(&story.camera) || story.scenes.iter().any(|s| long(&s.text)) {
        return refuse("a scene is limited to 300 characters");
    }
    if story.scenes.iter().any(|s| long(&s.moves)) {
        return refuse("a movement is limited to 300 characters");
    }
    if story
        .scenes
        .iter()
        .any(|s| s.say.chars().count() > MOST_SPOKEN)
    {
        return refuse("a line of narration is limited to 120 characters");
    }
    if story.scenes.iter().any(|s| s.change > 100) {
        return refuse("the change goes up to 100");
    }
    if story.scenes.iter().any(|s| s.text.trim().is_empty()) {
        return refuse("a scene needs words");
    }

    if !(story.speaker.is_empty() || SPEAKERS.contains(&story.speaker.as_str())) {
        return refuse("the speaker is a woman or a man");
    }
    if !(story.tone.is_empty() || STYLES.contains(&story.tone.as_str())) {
        return refuse("the voice is energetic, friendly or serious");
    }
    Ok(())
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
    #![allow(clippy::unwrap_used)]

    use std::time::{Duration, Instant};

    use sanggar_ad::raster::Picture;

    use super::*;
    use crate::tools::{Encoder, join_args};

    #[derive(Default)]
    struct Fake {
        joined: Mutex<Vec<(usize, u64)>>,
        spoken: Mutex<Vec<String>>,
        carded: Mutex<Vec<String>>,
        whooshed: Mutex<Vec<Vec<f64>>>,
        /// Who reads the narration, as the tools say it.
        narrator: Mutex<String>,
        /// What the voice writes down of when it spoke each line, if it does.
        times: Mutex<Option<String>>,
        /// The captions burnt into each film.
        captioned: Mutex<Vec<Vec<(String, f64, f64)>>>,
    }

    impl Tools for Fake {
        fn fit_clip(&self, _: &Path, _: bool, out: &Path) -> Result<(), String> {
            std::fs::write(out, b"clip").map_err(|e| e.to_string())
        }
        fn cut(&self, _: &Path, _: &Path) -> Result<(), String> {
            Err("not here".into())
        }
        fn clip(&self, _: &Path, _: (u32, u32)) -> Result<Vec<Picture>, String> {
            Err("not here".into())
        }
        fn encoder(
            &self,
            _: (u32, u32),
            _: u32,
            _: &Path,
            _: &Path,
        ) -> Result<Box<dyn Encoder>, String> {
            Err("not here".into())
        }
        fn resize(&self, _: &Path, _: u32, _: bool, _: &Path) -> Result<(), String> {
            Err("not here".into())
        }
        fn narrate(&self, words: &str, _: &str, _: &Path, out: &Path) -> Result<(), String> {
            self.spoken.lock().unwrap().push(words.to_owned());
            let noted = out.with_extension("times");
            match self.times.lock().unwrap().as_deref() {
                Some(times) => std::fs::write(&noted, times).map_err(|e| e.to_string())?,
                None => {
                    let _ = std::fs::remove_file(&noted);
                }
            }
            std::fs::write(out, b"voice").map_err(|e| e.to_string())
        }
        fn narrator_tag(&self) -> String {
            self.narrator.lock().unwrap().clone()
        }
        fn caption(
            &self,
            video: &Path,
            cards: &[(String, f64, f64)],
            out: &Path,
        ) -> Result<(), String> {
            self.captioned.lock().unwrap().push(cards.to_vec());
            std::fs::copy(video, out)
                .map(|_| ())
                .map_err(|e| e.to_string())
        }
        fn whoosh(&self, film: &Path, cuts: &[f64], out: &Path) -> Result<(), String> {
            self.whooshed.lock().unwrap().push(cuts.to_vec());
            std::fs::copy(film, out)
                .map(|_| ())
                .map_err(|e| e.to_string())
        }
        fn end_card(&self, film: &Path, words: &str, out: &Path) -> Result<(), String> {
            self.carded.lock().unwrap().push(words.to_owned());
            std::fs::copy(film, out)
                .map(|_| ())
                .map_err(|e| e.to_string())
        }
        fn join(&self, clips: &[PathBuf], sound: &Path, out: &Path) -> Result<(), String> {
            let size = std::fs::metadata(sound).map_err(|e| e.to_string())?.len();
            self.joined.lock().unwrap().push((clips.len(), size));
            std::fs::write(out, b"film").map_err(|e| e.to_string())
        }
    }

    fn stories(name: &str) -> (Stories, Arc<Fake>) {
        let root =
            std::env::temp_dir().join(format!("sanggar-story-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let tools = Arc::new(Fake::default());
        (Stories::new(&root, tools.clone()), tools)
    }

    #[test]
    fn a_scene_held_still_gets_a_clip_file_and_gives_up_its_job() {
        let dir = std::env::temp_dir().join(format!("sanggar-held-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let stories = Stories::new(&dir, Arc::new(Fake::default()));
        let id = stories.create("still").unwrap();
        stories
            .record(id, |story| {
                story.scenes = vec![Scene {
                    clip: Some(7),
                    ..scene("a")
                }];
            })
            .unwrap();
        stories.hold(id, 0, Path::new("picture.png")).unwrap();
        let kept = stories.get(id).unwrap();
        let held = kept.scenes.first().unwrap();
        assert_eq!(
            held.clip, None,
            "the queue's clip is no longer the one used"
        );
        assert!(stories.moved_file(id, held).is_some(), "{:?}", held.moved);
        let odd = Scene {
            moved: Some("../story.json".into()),
            ..scene("a")
        };
        assert!(
            stories.moved_file(id, &odd).is_none(),
            "only its own clip files are served"
        );
    }

    fn scene(text: &str) -> Scene {
        Scene {
            text: text.into(),
            ..Scene::default()
        }
    }

    fn drawn(stories: &Stories) -> u32 {
        let id = stories.create("ride").unwrap();
        let mut story = stories.get(id).unwrap();
        story.scenes = vec![scene("one"), scene("two")];
        stories.save(id, &story).unwrap();
        stories
            .record(id, |story| {
                story.anchor = Some(1);
                for (number, scene) in (10..).zip(&mut story.scenes) {
                    scene.still = Some(number);
                    scene.clip = Some(number + 10);
                }
            })
            .unwrap();
        id
    }

    #[test]
    fn a_new_film_is_listed_and_upright_anime() {
        let (stories, _) = stories("new");
        let id = stories.create("ride").unwrap();
        let story = stories.get(id).unwrap();
        assert_eq!((story.look.as_str(), story.tall), ("film", true));
        assert_eq!(stories.list().unwrap(), vec![(id, "ride".to_owned())]);
    }

    #[test]
    fn changing_one_scene_keeps_the_work_of_the_others() {
        let (stories, _) = stories("edit");
        let id = drawn(&stories);
        let mut asked = stories.get(id).unwrap();
        asked.scenes = vec![scene("two"), scene("three")];
        let kept = stories.save(id, &asked).unwrap();
        assert_eq!(
            (kept.scenes[0].still, kept.scenes[0].clip),
            (Some(11), Some(21))
        );
        assert_eq!((kept.scenes[1].still, kept.scenes[1].clip), (None, None));
        assert_eq!(kept.anchor, Some(1));
    }

    #[test]
    fn only_what_a_change_touches_is_made_again() {
        let (stories, _) = stories("touch");
        let id = drawn(&stories);
        let mut asked = stories.get(id).unwrap();
        asked.scenes[0].moves = "turning left".into();
        asked.scenes[1].say = "hello".into();
        let kept = stories.save(id, &asked).unwrap();
        assert_eq!(
            (kept.scenes[0].still, kept.scenes[0].clip),
            (Some(10), None)
        );
        assert_eq!(
            (kept.scenes[1].still, kept.scenes[1].clip),
            (Some(11), Some(21))
        );
        asked.camera = "riding forward".into();
        let kept = stories.save(id, &asked).unwrap();
        assert!(
            kept.scenes
                .iter()
                .all(|s| s.still.is_some() && s.clip.is_none())
        );
        asked.hd = true;
        let kept = stories.save(id, &asked).unwrap();
        assert!(
            kept.scenes
                .iter()
                .all(|s| s.still.is_some() && s.clip.is_none())
        );
        asked.scenes[0].change = 90;
        let kept = stories.save(id, &asked).unwrap();
        assert_eq!(kept.scenes[0].still, None);
    }

    #[test]
    fn another_look_starts_the_drawing_over() {
        let (stories, _) = stories("look");
        let id = drawn(&stories);
        let mut asked = stories.get(id).unwrap();
        asked.look = "tv".into();
        let kept = stories.save(id, &asked).unwrap();
        assert_eq!(kept.anchor, None);
        assert!(
            kept.scenes
                .iter()
                .all(|s| s.still.is_none() && s.clip.is_none())
        );
    }

    #[test]
    fn the_page_cannot_name_jobs_of_its_own() {
        let (stories, _) = stories("claim");
        let id = stories.create("x").unwrap();
        let mut asked = stories.get(id).unwrap();
        asked.anchor = Some(99);
        asked.scenes = vec![Scene {
            text: "a".into(),
            still: Some(5),
            clip: Some(6),
            ..Scene::default()
        }];
        let kept = stories.save(id, &asked).unwrap();
        assert_eq!(kept.anchor, None);
        assert_eq!(kept.scenes, vec![scene("a")]);
    }

    #[test]
    fn what_cannot_be_filmed_is_refused() {
        let (stories, _) = stories("refuse");
        let id = stories.create("x").unwrap();
        let good = stories.get(id).unwrap();
        for bad in [
            Story {
                look: "oil".into(),
                ..good.clone()
            },
            Story {
                scenes: vec![scene("a"); MOST_SCENES + 1],
                ..good.clone()
            },
            Story {
                scenes: vec![scene("  ")],
                ..good.clone()
            },
            Story {
                scenes: vec![Scene {
                    say: "a".repeat(MOST_SPOKEN + 1),
                    ..scene("a")
                }],
                ..good.clone()
            },
            Story {
                scenes: vec![Scene {
                    change: 101,
                    ..scene("a")
                }],
                ..good.clone()
            },
            Story {
                tone: "angry".into(),
                ..good.clone()
            },
        ] {
            assert!(matches!(stories.save(id, &bad), Err(Error::Invalid(_))));
        }
    }

    #[test]
    fn the_clips_are_joined_over_sound_and_the_voice_is_kept() {
        let (stories, tools) = stories("join");
        let id = drawn(&stories);
        stories
            .record(id, |story| story.scenes[1].say = "hello".into())
            .unwrap();
        for _ in 0..2 {
            stories
                .render(id, vec!["a.webm".into(), "b.webm".into()])
                .unwrap();
            let start = Instant::now();
            while stories.rendering(id) != Some(Render::Done) {
                assert!(start.elapsed() < Duration::from_secs(10));
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        assert!(stories.video(id).is_some());
        assert_eq!(tools.joined.lock().unwrap().len(), 2);
        // Said once for two identical films, at the moment its scene starts.
        assert_eq!(
            *tools.spoken.lock().unwrap(),
            vec!["@1.96 hello".to_owned()]
        );
    }

    /// Makes the film of `id` and waits until it is made.
    fn made(stories: &Stories, id: u32) {
        stories
            .render(id, vec!["a.webm".into(), "b.webm".into()])
            .unwrap();
        let start = Instant::now();
        while stories.rendering(id) != Some(Render::Done) {
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn captions_follow_the_voice_when_it_wrote_down_when_it_spoke() {
        let (stories, tools) = stories("heard");
        let id = drawn(&stories);
        stories
            .record(id, |story| {
                story.scenes[0].say = "Satu dua tiga empat".into();
                story.scenes[1].say = "lima enam".into();
            })
            .unwrap();
        // The voice wrote down: the first line from 0 to 1.6 s, the second from 1.96 to 3 s.
        *tools.times.lock().unwrap() = Some("0.000 1.600\n1.960 3.000\n".into());
        made(&stories, id);
        let cards = tools.captioned.lock().unwrap()[0].clone();
        let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
        let held = VOICE_DELAY;
        let [(first, a, b), (second, c, d), (third, e, f)] = &cards[..] else {
            panic!("{cards:?}");
        };
        assert_eq!(
            (first.as_str(), second.as_str(), third.as_str()),
            ("Satu dua", "tiga empat", "lima enam")
        );
        // The first line fills what the voice took, split by the words of each caption.
        assert!(
            near(*a, held) && near(*b, held + 0.8) && near(*c, held + 0.8) && near(*d, held + 1.6)
        );
        assert!(near(*e, 1.96 + held) && near(*f, 3.0 + held), "{cards:?}");
    }

    #[test]
    fn captions_take_a_guess_when_the_voice_wrote_nothing_down() {
        let (stories, tools) = stories("guessed");
        let id = drawn(&stories);
        stories
            .record(id, |story| story.scenes[1].say = "lima enam".into())
            .unwrap();
        made(&stories, id);
        let cards = tools.captioned.lock().unwrap()[0].clone();
        // 0.4 s a word from the second the scene starts.
        assert_eq!(cards.len(), 1, "{cards:?}");
        let (words, from, until) = &cards[0];
        assert_eq!(words, "lima enam");
        assert!((from - (CLIP_SECONDS - FADE)).abs() < 1e-9 && (until - from - 0.8).abs() < 1e-9);
    }

    #[test]
    fn times_that_do_not_add_up_to_the_lines_are_not_trusted() {
        let (stories, tools) = stories("stale");
        let id = drawn(&stories);
        stories
            .record(id, |story| story.scenes[1].say = "lima enam".into())
            .unwrap();
        // Two lines were written down, one is spoken.
        *tools.times.lock().unwrap() = Some("0.000 1.000\n2.000 3.000\n".into());
        made(&stories, id);
        let (_, from, _) = tools.captioned.lock().unwrap()[0][0].clone();
        assert!((from - (CLIP_SECONDS - FADE)).abs() < 1e-9, "{from}");
    }

    #[test]
    fn a_film_is_spoken_again_when_another_narrator_is_to_read_it() {
        let (stories, tools) = stories("narrator");
        let id = drawn(&stories);
        stories
            .record(id, |story| story.scenes[1].say = "hello".into())
            .unwrap();
        made(&stories, id);
        made(&stories, id);
        assert_eq!(
            tools.spoken.lock().unwrap().len(),
            1,
            "the same voice is not asked twice"
        );
        *tools.narrator.lock().unwrap() = "elevenlabs abc".into();
        made(&stories, id);
        made(&stories, id);
        assert_eq!(
            tools.spoken.lock().unwrap().len(),
            2,
            "a new voice speaks it once more"
        );
    }

    #[test]
    fn a_closing_card_is_added_only_when_the_story_has_words_for_one() {
        let (stories, tools) = stories("card");
        let id = drawn(&stories);
        for words in ["", "No act of kindness is ever wasted"] {
            stories
                .record(id, |story| story.card = words.into())
                .unwrap();
            stories
                .render(id, vec!["a.webm".into(), "b.webm".into()])
                .unwrap();
            let start = Instant::now();
            while stories.rendering(id) != Some(Render::Done) {
                assert!(start.elapsed() < Duration::from_secs(10));
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        assert_eq!(
            *tools.carded.lock().unwrap(),
            vec!["No act of kindness is ever wasted".to_owned()]
        );
    }

    #[test]
    fn clips_cross_fade_one_into_the_next() {
        let clips: Vec<PathBuf> = vec!["a".into(), "b".into(), "c".into()];
        let line = join_args(&clips, Path::new("s.wav"), Path::new("o")).join(" ");
        assert!(line.contains("offset=1.9617"), "{line}");
        assert!(line.contains("offset=3.9233"), "{line}");
        assert!(line.contains("-map 3:a"), "{line}");
        let one = join_args(&clips[..1], Path::new("s.wav"), Path::new("o")).join(" ");
        assert!(!one.contains("xfade"), "{one}");
    }

    #[test]
    fn the_agents_story_is_cut_to_what_a_film_allows() {
        let long = "word ".repeat(100);
        let answer = serde_json::json!({
            "always": "Two brothers",
            "scenes": [
                { "text": "  a  workshop ", "moves": "push in", "say": long },
                { "text": "", "moves": "x", "say": "skipped for having no picture" },
                { "text": "a dune", "moves": "track", "say": "It flew." }
            ]
        })
        .to_string();
        let draft = read_draft(&answer).unwrap();
        assert_eq!(draft.always, "Two brothers");
        assert_eq!(draft.scenes.len(), 2);
        assert_eq!(draft.scenes[0].text, "a workshop");
        assert!(draft.scenes[0].say.chars().count() <= MOST_SPOKEN);
        assert!(read_draft("{\"scenes\": []}").is_err());
        assert!(read_draft("not json").is_err());
        assert!(instructions().contains("exactly the language the request is written in"));
    }

    #[test]
    fn the_agent_is_told_to_describe_an_animal_by_its_body_without_the_word_person() {
        let told = instructions();
        assert!(told.contains("by its species and body"), "{told}");
        assert!(
            told.contains("never write the words person, people or human"),
            "{told}"
        );
    }

    #[test]
    fn the_agent_is_asked_for_narration_that_fits_a_two_second_scene() {
        let told = instructions();
        assert!(told.contains("at most 6 words"), "{told}");
        assert!(!told.contains("at most 12 words"), "{told}");
    }

    #[test]
    fn a_starting_picture_is_kept_checked_and_taken_away_again() {
        let (stories, _) = stories("reference");
        let id = stories.create("ride").unwrap();
        assert!(stories.reference(id).is_none());
        assert!(stories.set_reference(id, b"not a picture").is_err());
        stories.set_reference(id, b"\x89PNG....").unwrap();
        assert!(
            stories
                .reference(id)
                .is_some_and(|p| p.ends_with("reference.png"))
        );
        stories.set_reference(id, b"\xff\xd8\xff....").unwrap();
        assert!(
            stories
                .reference(id)
                .is_some_and(|p| p.ends_with("reference.jpg"))
        );
        assert!(
            stories
                .set_reference(id, &vec![0x89; MOST_REFERENCE + 1])
                .is_err()
        );
        stories.set_reference(id, b"").unwrap();
        assert!(stories.reference(id).is_none());
    }

    #[test]
    fn the_agent_is_not_asked_for_faces_which_a_painter_draws_as_human_ones() {
        let told = instructions();
        assert!(!told.contains("close-up of a face"), "{told}");
        assert!(told.contains("never write the word face"), "{told}");
    }

    #[test]
    fn a_whoosh_goes_on_every_cut_when_asked_and_nowhere_when_not() {
        let (stories, tools) = stories("whoosh");
        let id = drawn(&stories);
        for on in [false, true] {
            stories.record(id, |story| story.whoosh = on).unwrap();
            stories
                .render(id, vec!["a.webm".into(), "b.webm".into()])
                .unwrap();
            let start = Instant::now();
            while stories.rendering(id) != Some(Render::Done) {
                assert!(start.elapsed() < Duration::from_secs(10));
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        // Two scenes have one cut, a scene's length less the fade after the first.
        assert_eq!(
            *tools.whooshed.lock().unwrap(),
            vec![vec![CLIP_SECONDS - FADE]]
        );
    }
}
