//! Explainer videos: projects kept as files, drawn from code on their own thread.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::ads::{Error, Render};
use crate::tools::Tools;

/// A project.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Explainer {
    /// Name shown in the list.
    pub name: String,
    /// `weight` or `number`.
    #[serde(default)]
    pub template: String,
    /// The language chosen on the page, kept so it can be shown again.
    #[serde(default)]
    pub language: String,
    /// What is said, one line for each beat.
    #[serde(default)]
    pub lines: Vec<String>,
    /// The words inside the picture.
    #[serde(default)]
    pub labels: Vec<String>,
    /// Whether the lines are spoken.
    #[serde(default)]
    pub voice: bool,
    /// How they are spoken; empty means friendly.
    #[serde(default)]
    pub tone: String,
    /// Whether a beat plays under it.
    #[serde(default)]
    pub music: bool,
    /// 1080 wide rather than 720.
    #[serde(default)]
    pub hd: bool,
}

/// The explainers under one folder.
pub struct Explainers;

impl Explainers {
    /// Explainers kept under `root`, drawn `size` large.
    ///
    /// # Complexity
    /// O(1).
    pub fn new(_root: &Path, _tools: Arc<dyn Tools>, _size: (u32, u32)) -> Self {
        Self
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
    pub fn get(&self, _id: u32) -> Result<Explainer, Error> {
        Err(Error::Missing)
    }

    /// Takes the words and choices of `asked`.
    ///
    /// # Complexity
    /// O(s) in its size.
    pub fn save(&self, _id: u32, _asked: &Explainer) -> Result<(), Error> {
        Err(Error::Missing)
    }

    /// A PNG of how the film looks while line `line` is shown.
    ///
    /// # Complexity
    /// O(s + p) for a frame of p pixels.
    pub fn preview(&self, _id: u32, _line: usize) -> Result<Vec<u8>, Error> {
        Err(Error::Missing)
    }

    /// Starts making the film on another thread.
    ///
    /// # Complexity
    /// O(s) to check; the film itself is O(f p).
    pub fn render(&self, _id: u32) -> Result<(), Error> {
        Err(Error::Missing)
    }

    /// How the last film of a project stands.
    ///
    /// # Complexity
    /// O(log n).
    pub fn rendering(&self, _id: u32) -> Option<Render> {
        None
    }

    /// The finished film, if any.
    ///
    /// # Complexity
    /// O(1).
    pub fn video(&self, _id: u32) -> Option<PathBuf> {
        None
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use sanggar_ad::raster::Picture;

    use super::*;
    use crate::tools::{Encoder, read_times};

    #[derive(Default)]
    struct Seen {
        spoken: Vec<Vec<String>>,
        mixed: usize,
        frames: usize,
        bytes: usize,
    }

    #[derive(Default, Clone)]
    struct Fake(Arc<Mutex<Seen>>);

    struct Frames(Arc<Mutex<Seen>>, PathBuf);

    impl Encoder for Frames {
        fn frame(&mut self, rgba: &[u8]) -> Result<(), String> {
            let mut seen = self.0.lock().unwrap();
            seen.frames += 1;
            seen.bytes = rgba.len();
            Ok(())
        }
        fn finish(self: Box<Self>) -> Result<(), String> {
            std::fs::write(&self.1, b"film").map_err(|e| e.to_string())
        }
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
            out: &Path,
        ) -> Result<Box<dyn Encoder>, String> {
            Ok(Box::new(Frames(self.0.clone(), out.to_path_buf())))
        }
        fn resize(&self, _: &Path, _: u32, _: bool, _: &Path) -> Result<(), String> {
            Err("not here".into())
        }
        fn narrate(&self, _: &str, _: &str, _: &Path, _: &Path) -> Result<(), String> {
            Err("not here".into())
        }
        fn join(&self, _: &[PathBuf], _: &Path, _: &Path) -> Result<(), String> {
            Err("not here".into())
        }
        fn speak_lines(
            &self,
            lines: &[String],
            _: &str,
            out: &Path,
        ) -> Result<Vec<(f64, f64)>, String> {
            self.0.lock().unwrap().spoken.push(lines.to_vec());
            std::fs::write(out, b"voice").map_err(|e| e.to_string())?;
            // Each line takes two seconds here.
            Ok((0..lines.len())
                .map(|n| (n as f64 * 2.0, n as f64 * 2.0 + 1.5))
                .collect())
        }
        fn mix(&self, _: &Path, _: &Path, out: &Path) -> Result<(), String> {
            self.0.lock().unwrap().mixed += 1;
            std::fs::write(out, b"mix").map_err(|e| e.to_string())
        }
    }

    fn home(name: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("sanggar-explain-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        path
    }

    fn two_lines() -> Explainer {
        Explainer {
            name: "Money".into(),
            template: "number".into(),
            lines: vec!["Pay later.".into(), "Pay late.".into()],
            labels: vec!["38%".into()],
            ..Explainer::default()
        }
    }

    fn finished(explainers: &Explainers, id: u32) -> Render {
        let begun = Instant::now();
        loop {
            match explainers.rendering(id) {
                Some(Render::Working(..)) => std::thread::sleep(Duration::from_millis(10)),
                Some(end) => return end,
                None => return Render::Failed("never started".into()),
            }
            assert!(begun.elapsed() < Duration::from_secs(120), "never finished");
        }
    }

    #[test]
    fn a_project_is_created_saved_and_listed() {
        let root = home("save");
        let explainers = Explainers::new(&root, Arc::new(Fake::default()), (72, 128));
        let id = explainers.create("Money").unwrap();
        assert_eq!(explainers.get(id).unwrap().template, "weight");
        assert!(explainers.get(id).unwrap().voice);
        explainers.save(id, &two_lines()).unwrap();
        assert_eq!(explainers.get(id).unwrap(), two_lines());
        assert_eq!(explainers.list().unwrap(), vec![(id, "Money".to_owned())]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn what_could_not_be_drawn_is_refused() {
        let root = home("refuse");
        let explainers = Explainers::new(&root, Arc::new(Fake::default()), (72, 128));
        let id = explainers.create("x").unwrap();
        for broken in [
            Explainer {
                template: "opera".into(),
                ..two_lines()
            },
            Explainer {
                lines: vec!["a".into(); 9],
                ..two_lines()
            },
            Explainer {
                lines: vec!["a".repeat(121)],
                ..two_lines()
            },
            Explainer {
                labels: vec!["a".repeat(25)],
                ..two_lines()
            },
        ] {
            assert!(matches!(
                explainers.save(id, &broken),
                Err(Error::Invalid(_))
            ));
        }
        // A draft may be unfinished, but a film may not be made of it.
        let draft = Explainer {
            lines: vec!["only one".into()],
            ..two_lines()
        };
        explainers.save(id, &draft).unwrap();
        assert!(matches!(explainers.render(id), Err(Error::Invalid(_))));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_silent_film_is_drawn_frame_by_frame() {
        let root = home("silent");
        let fake = Fake::default();
        let explainers = Explainers::new(&root, Arc::new(fake.clone()), (72, 128));
        let id = explainers.create("x").unwrap();
        explainers.save(id, &two_lines()).unwrap();
        explainers.render(id).unwrap();
        assert_eq!(finished(&explainers, id), Render::Done);
        assert!(explainers.video(id).is_some());
        let seen = fake.0.lock().unwrap();
        // Two lines of 1.2 s, the quiet around them, at 30 frames a second.
        assert_eq!(seen.frames, 112);
        assert_eq!(seen.bytes, 72 * 128 * 4);
        assert!(seen.spoken.is_empty() && seen.mixed == 0);
        drop(seen);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_spoken_film_lasts_as_long_as_its_voice_and_speaks_only_once() {
        let root = home("voice");
        let fake = Fake::default();
        let explainers = Explainers::new(&root, Arc::new(fake.clone()), (72, 128));
        let id = explainers.create("x").unwrap();
        let spoken = Explainer {
            voice: true,
            ..two_lines()
        };
        explainers.save(id, &spoken).unwrap();
        for music in [false, true] {
            explainers
                .save(
                    id,
                    &Explainer {
                        music,
                        ..spoken.clone()
                    },
                )
                .unwrap();
            fake.0.lock().unwrap().frames = 0;
            explainers.render(id).unwrap();
            assert_eq!(finished(&explainers, id), Render::Done);
            // The second line ends at 3.5 s, half a second later in the mix, and 0.8 s of rest.
            assert_eq!(fake.0.lock().unwrap().frames, 144);
        }
        let seen = fake.0.lock().unwrap();
        assert_eq!(seen.spoken.len(), 1);
        assert_eq!(seen.mixed, 2);
        drop(seen);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_line_can_be_looked_at_before_the_film_is_made() {
        let root = home("look");
        let explainers = Explainers::new(&root, Arc::new(Fake::default()), (72, 128));
        let id = explainers.create("x").unwrap();
        explainers.save(id, &two_lines()).unwrap();
        assert!(explainers.preview(id, 1).unwrap().starts_with(b"\x89PNG"));
        assert!(matches!(explainers.preview(id, 7), Err(Error::Missing)));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn line_times_are_read_from_the_voice_program() {
        assert_eq!(
            read_times("0.000 1.500\n1.850 3.000\n"),
            Some(vec![(0.0, 1.5), (1.85, 3.0)])
        );
        assert_eq!(read_times("0.0\n"), None);
        assert_eq!(read_times("2 1\n"), None);
        assert_eq!(read_times(""), None);
    }
}
