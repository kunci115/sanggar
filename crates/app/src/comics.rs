//! Motion comics made from a topic: the agent writes the scenes, then they are drawn, voiced
//! and joined on another thread while the caller asks how it is going.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::comic::{instructions, read_draft, render, schema};
use crate::speech::Speech;
use crate::tools::Tools;

/// How far a comic has come.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// The agent is writing the scenes.
    Writing,
    /// The pictures are being drawn and joined: the scene at hand, of how many.
    Drawing {
        /// The scene being drawn, counted from 1; 0 before the first.
        scene: usize,
        /// How many scenes there are.
        of: usize,
    },
    /// The video is ready.
    Done,
    /// It stopped, and why.
    Failed(String),
}

/// The comics kept under one folder.
pub struct Comics {
    root: PathBuf,
    tools: Arc<dyn Tools>,
    speech: PathBuf,
    board: Arc<Mutex<BTreeMap<u32, State>>>,
}

/// The board, even if a thread died while holding it.
///
/// # Complexity
/// O(1).
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Comics {
    /// Comics kept under `root`, written by the agent behind `tools` and read by the voice
    /// chosen in the file `speech`.
    ///
    /// # Complexity
    /// O(1).
    pub fn new(root: &Path, tools: Arc<dyn Tools>, speech: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            tools,
            speech: speech.to_path_buf(),
            board: Arc::new(Mutex::new(BTreeMap::new())),
        }
    }

    /// The folder of comic `id`.
    ///
    /// # Complexity
    /// O(1).
    fn folder(&self, id: u32) -> PathBuf {
        self.root.join(id.to_string())
    }

    /// The next free number, one above the highest folder.
    ///
    /// # Complexity
    /// O(n) in the comics kept.
    fn free(&self) -> u32 {
        std::fs::read_dir(&self.root)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok())
            .max()
            .map_or(1, |most| most + 1)
    }

    /// Starts a comic about `topic`, made with the `ffmpeg` at that path. Only one is made at a
    /// time, because drawing uses every core.
    ///
    /// # Complexity
    /// O(1) to start; the comic itself is O(f p) for f frames of p pixels.
    pub fn start(
        &self,
        topic: &str,
        lines: &[String],
        reference: Option<&str>,
        ffmpeg: PathBuf,
    ) -> Result<u32, String> {
        let mut topic = topic.trim().to_owned();
        // With lines of their own the person needs no writer, and the topic is only a title.
        if lines.iter().all(|l| l.trim().is_empty()) {
            if !(3..=500).contains(&topic.chars().count()) {
                return Err("say what the story is about, in 3 to 500 characters".to_owned());
            }
        } else {
            crate::comic::from_lines(&topic, lines)?;
        }
        if let Some(seen) = reference.map(str::trim).filter(|r| !r.is_empty()) {
            topic.push_str("\n\n");
            topic.extend(seen.chars().take(1500));
        }
        let id = {
            let mut board = lock(&self.board);
            if board
                .values()
                .any(|s| matches!(s, State::Writing | State::Drawing { .. }))
            {
                return Err("another comic is being made".to_owned());
            }
            let id = self.free();
            board.insert(id, State::Writing);
            id
        };
        let (board, tools, folder) = (self.board.clone(), self.tools.clone(), self.folder(id));
        let lines = lines.to_vec();
        let speech = Speech::load(&self.speech);
        std::thread::spawn(move || {
            let end = match make(
                tools.as_ref(),
                &board,
                id,
                (&topic, &lines),
                (&speech, &ffmpeg),
                &folder,
            ) {
                Ok(()) => State::Done,
                Err(why) => State::Failed(why),
            };
            lock(&board).insert(id, end);
        });
        Ok(id)
    }

    /// How comic `id` stands; `None` if there is none.
    ///
    /// # Complexity
    /// O(log n).
    pub fn state(&self, id: u32) -> Option<State> {
        let known = lock(&self.board).get(&id).cloned();
        known.or_else(|| self.video(id).map(|_| State::Done))
    }

    /// Reads the reference video in `bytes`, which is kept only while it is read.
    ///
    /// # Complexity
    /// O(f p) for f frames of p pixels.
    pub fn read_reference(
        &self,
        bytes: &[u8],
        ffmpeg: &Path,
    ) -> Result<crate::reference::Reference, String> {
        std::fs::create_dir_all(&self.root).map_err(|e| e.to_string())?;
        let file = self
            .root
            .join(format!("reference-{}.tmp", std::process::id()));
        std::fs::write(&file, bytes).map_err(|e| e.to_string())?;
        let read = crate::reference::analyze(ffmpeg, &file);
        let _ = std::fs::remove_file(&file);
        read
    }

    /// What measuring the finished video of comic `id` found.
    ///
    /// # Complexity
    /// O(f p) for f frames of p pixels.
    pub fn check(&self, id: u32) -> Result<crate::review::Report, String> {
        let video = self.video(id).ok_or("the comic is not made yet")?;
        let mut report = crate::review::read(&self.tools.inspect(&video)?);
        // A comic made with no voice is silent on purpose; that is not a loudness fault.
        if self.folder(id).join(SILENT).is_file() {
            report.issues.retain(|issue| issue.code != "loudness");
        }
        Ok(report)
    }

    /// A contact sheet of the finished video of comic `id`, kept beside it.
    ///
    /// # Complexity
    /// O(f p) for f frames of p pixels.
    pub fn sheet(&self, id: u32) -> Result<PathBuf, String> {
        let video = self.video(id).ok_or("the comic is not made yet")?;
        let out = self.folder(id).join("sheet.png");
        let seconds = self.check(id).map_or(0.0, |r| r.seconds);
        self.tools.sheet(&video, seconds, &out)?;
        Ok(out)
    }

    /// The finished video of comic `id`, if there is one.
    ///
    /// # Complexity
    /// O(1).
    pub fn video(&self, id: u32) -> Option<PathBuf> {
        Some(self.folder(id).join("comic.mp4")).filter(|path| path.is_file())
    }
}

/// The file that says a comic was made with no voice.
const SILENT: &str = "no-voice";

/// Writes, draws and joins one comic.
///
/// # Complexity
/// O(f p) for f frames of p pixels; the agent and the voice dominate.
fn make(
    tools: &dyn Tools,
    board: &Mutex<BTreeMap<u32, State>>,
    id: u32,
    (topic, lines): (&str, &[String]),
    (speech, ffmpeg): (&Speech, &Path),
    folder: &Path,
) -> Result<(), String> {
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    if speech.is_off() {
        std::fs::write(folder.join(SILENT), "").map_err(|e| e.to_string())?;
    }
    let comic = if lines.iter().any(|l| !l.trim().is_empty()) {
        crate::comic::from_lines(topic, lines)?
    } else {
        let answer = tools.write(&instructions(), topic, &schema())?;
        std::fs::write(folder.join("script.json"), &answer).map_err(|e| e.to_string())?;
        read_draft(&answer)?
    };
    let mut comic = comic;
    let mended = crate::critic::review(tools, &mut comic, ffmpeg, folder);
    if !mended.is_empty() {
        let _ = std::fs::write(folder.join("mended.txt"), mended.join("\n"));
    }
    let of = comic.scenes.len();
    lock(board).insert(id, State::Drawing { scene: 0, of });
    let mut progress = |scene: usize| {
        lock(board).insert(id, State::Drawing { scene, of });
    };
    render(
        &comic,
        speech,
        ffmpeg,
        folder,
        &folder.join("comic.mp4"),
        &mut progress,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::Encoder;
    use sanggar_ad::raster::Picture;

    /// A writer that answers with whatever it was given, and tools that do nothing else.
    struct Fake(&'static str);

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
        fn narrate(&self, _: &str, _: &str, _: &Path, _: &Path) -> Result<(), String> {
            Err("not here".into())
        }
        fn join(&self, _: &[PathBuf], _: &Path, _: &Path) -> Result<(), String> {
            Err("not here".into())
        }
        fn write(&self, _: &str, _: &str, _: &serde_json::Value) -> Result<String, String> {
            Ok(self.0.to_owned())
        }
    }

    fn comics(name: &str, answer: &'static str) -> Comics {
        let root =
            std::env::temp_dir().join(format!("sanggar-comics-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        Comics::new(&root, Arc::new(Fake(answer)), &root.join("speech.json"))
    }

    #[test]
    fn a_topic_too_short_or_an_unknown_comic_is_refused() {
        let comics = comics("short", "{}");
        assert!(
            comics
                .start("a", &[], None, PathBuf::from("ffmpeg"))
                .is_err()
        );
        assert_eq!(comics.state(9), None);
        assert_eq!(comics.video(9), None);
    }

    #[test]
    fn a_comic_made_with_no_voice_is_marked_so_its_silence_is_not_a_fault() {
        let comics = comics("quiet", "{}");
        let folder = comics.folder(1);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("comic.mp4"), b"x").unwrap();
        // The fake tools cannot inspect, so the check fails; the marker is what is tested.
        assert!(!folder.join(SILENT).is_file());
        let speech = Speech {
            provider: "off".into(),
            ..Speech::default()
        };
        let _ = make(
            &Fake("{}"),
            &Mutex::new(BTreeMap::new()),
            1,
            ("", &["Satu.".to_owned()]),
            (&speech, Path::new("ffmpeg")),
            &folder,
        );
        assert!(folder.join(SILENT).is_file());
    }

    #[test]
    fn lines_of_ones_own_need_no_writer_and_too_many_are_refused() {
        // The writer answers nothing usable, yet lines of one's own still start a comic.
        let comics = comics("own", "not json");
        let lines = vec!["Hujan turun.".to_owned(), "Warga bersorak.".to_owned()];
        assert!(
            comics
                .start("", &lines, None, PathBuf::from("ffmpeg"))
                .is_ok()
        );
        let many = vec!["a".to_owned(); 17];
        let other = self::comics("many", "{}");
        assert!(
            other
                .start("", &many, None, PathBuf::from("ffmpeg"))
                .is_err()
        );
    }

    #[test]
    fn a_video_that_is_not_one_is_refused_and_nothing_is_kept() {
        let comics = comics("ref", "{}");
        let read = comics.read_reference(b"not a video", Path::new("/nonexistent/ffmpeg"));
        assert!(read.is_err());
        let left = std::fs::read_dir(&comics.root)
            .map(|d| d.flatten().count())
            .unwrap_or(0);
        assert_eq!(left, 0);
    }

    #[test]
    fn an_answer_that_is_not_a_comic_ends_as_a_failure_with_its_reason() {
        let comics = comics("bad", "not json");
        let id = comics
            .start("a story about rain", &[], None, PathBuf::from("ffmpeg"))
            .unwrap();
        let mut state = comics.state(id);
        for _ in 0..200 {
            if !matches!(state, Some(State::Writing)) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
            state = comics.state(id);
        }
        assert_eq!(
            state,
            Some(State::Failed("the agent did not answer with JSON".into()))
        );
    }
}
