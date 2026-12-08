//! Films told in scenes: projects kept as files, joined on their own thread.
//!
//! The pictures and clips are ordinary jobs; a project only remembers their numbers.

#![allow(dead_code, unused_imports)] // red: not written yet

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use sanggar_core::story::look;
use sanggar_media::file::write_atomically;
use serde::{Deserialize, Serialize};

use crate::ads::{Error, Render, STYLES};
use crate::tools::Tools;

/// The most scenes a film holds.
pub const MOST_SCENES: usize = 15;

/// The most characters spoken over a film.
const MOST_SPOKEN: usize = 600;

/// One scene.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scene {
    /// What is seen, then optionally `|` and what moves.
    pub text: String,
    /// The job that drew it.
    #[serde(default)]
    pub still: Option<u64>,
    /// The job that set it in motion.
    #[serde(default)]
    pub clip: Option<u64>,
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
    /// The scenes in order.
    #[serde(default)]
    pub scenes: Vec<Scene>,
    /// The job that drew the picture all others start from.
    #[serde(default)]
    pub anchor: Option<u64>,
    /// Words spoken over the film; empty for none.
    #[serde(default)]
    pub voice: String,
    /// How they are spoken; empty means friendly.
    #[serde(default)]
    pub tone: String,
    /// Whether a beat plays under it.
    #[serde(default)]
    pub music: bool,
}

/// The films under one folder.
pub struct Stories {
    root: PathBuf,
    tools: Arc<dyn Tools>,
    writing: Mutex<()>,
    board: Arc<Mutex<BTreeMap<u32, Render>>>,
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
            writing: Mutex::new(()),
            board: Arc::default(),
        }
    }

    /// A new empty project; its number.
    ///
    /// # Complexity
    /// O(n) projects.
    pub fn create(&self, _name: &str) -> Result<u32, Error> {
        Err(Error::Missing)
    }

    /// Every project's number and name, newest first.
    ///
    /// # Complexity
    /// O(n log n) projects.
    pub fn list(&self) -> Result<Vec<(u32, String)>, Error> {
        Err(Error::Missing)
    }

    /// One project.
    ///
    /// # Complexity
    /// O(s) in its size.
    pub fn get(&self, _id: u32) -> Result<Story, Error> {
        Err(Error::Missing)
    }

    /// Takes the words and choices of `asked`, keeping the work that still matches them.
    ///
    /// # Complexity
    /// O(s log s) in its size.
    pub fn save(&self, _id: u32, _asked: &Story) -> Result<Story, Error> {
        Err(Error::Missing)
    }

    /// Records a job: `change` is applied to the project as it is now.
    ///
    /// # Complexity
    /// O(s) in its size.
    pub fn record(&self, _id: u32, _change: impl FnOnce(&mut Story)) -> Result<Story, Error> {
        Err(Error::Missing)
    }

    /// Starts joining `clips` into the film on another thread.
    ///
    /// # Complexity
    /// O(s) to check; the film itself is O(f p).
    pub fn render(&self, _id: u32, _clips: Vec<PathBuf>) -> Result<(), Error> {
        Err(Error::Missing)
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
        let path = self.root.join(id.to_string()).join("film.mp4");
        path.is_file().then_some(path)
    }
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
        spoken: Mutex<u32>,
    }

    impl Tools for Fake {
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
        fn narrate(&self, _: &str, _: &str, _: &Path, out: &Path) -> Result<(), String> {
            *self.spoken.lock().unwrap() += 1;
            std::fs::write(out, b"voice").map_err(|e| e.to_string())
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
                voice: "a".repeat(MOST_SPOKEN + 1),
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
            .record(id, |story| story.voice = "hello".into())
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
        assert_eq!(*tools.spoken.lock().unwrap(), 1);
    }

    #[test]
    fn clips_cross_fade_one_into_the_next() {
        let clips: Vec<PathBuf> = vec!["a".into(), "b".into(), "c".into()];
        let line = join_args(&clips, Path::new("s.wav"), Path::new("o")).join(" ");
        assert!(line.contains("offset=1.7917"), "{line}");
        assert!(line.contains("offset=3.5833"), "{line}");
        assert!(line.contains("-map 3:a"), "{line}");
        let one = join_args(&clips[..1], Path::new("s.wav"), Path::new("o")).join(" ");
        assert!(!one.contains("xfade"), "{one}");
    }
}
