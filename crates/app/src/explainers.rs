//! Explainer videos: projects kept as files, drawn from code on their own thread.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use sanggar_ad::music::{RATE, beat};
use sanggar_core::explain::{Piece, estimate_times, frame, length, needs};
use sanggar_media::file::write_atomically;
use sanggar_media::wav;
use serde::{Deserialize, Serialize};

use crate::ads::{Error, Render, STYLES, manner};
use crate::paint::{Ruler, pixels, png};
use crate::tools::{Tools, VOICE_DELAY, read_marks, read_times};

/// Frames in a second of film.
const FPS: u32 = 30;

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
    /// For `stage`, a few words over each line's scene.
    #[serde(default)]
    pub signs: Vec<String>,
    /// Whether a beat plays under it.
    #[serde(default)]
    pub music: bool,
    /// 1080 wide rather than 720.
    #[serde(default)]
    pub hd: bool,
}

/// The explainers under one folder.
pub struct Explainers {
    root: PathBuf,
    tools: Arc<dyn Tools>,
    size: (u32, u32),
    writing: Mutex<()>,
    board: Arc<Mutex<BTreeMap<u32, Render>>>,
}

impl Explainers {
    /// Explainers kept under `root`, drawn `size` large.
    ///
    /// # Complexity
    /// O(1).
    pub fn new(root: &Path, tools: Arc<dyn Tools>, size: (u32, u32)) -> Self {
        Self {
            root: root.to_path_buf(),
            tools,
            size,
            writing: Mutex::new(()),
            board: Arc::default(),
        }
    }

    /// A new empty project; its number.
    ///
    /// # Complexity
    /// O(n) projects.
    pub fn create(&self, name: &str) -> Result<u32, Error> {
        let new = Explainer {
            name: name.to_owned(),
            template: "weight".to_owned(),
            voice: true,
            ..Explainer::default()
        };
        check(&new)?;
        let _held = lock(&self.writing);
        let id = self.numbers()?.into_iter().next_back().unwrap_or(0) + 1;
        std::fs::create_dir_all(self.folder(id)).map_err(storage)?;
        self.write(id, &new)?;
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
            .filter_map(|id| self.get(id).ok().map(|one| (id, one.name)))
            .collect())
    }

    /// One project.
    ///
    /// # Complexity
    /// O(s) in its size.
    pub fn get(&self, id: u32) -> Result<Explainer, Error> {
        let path = self.folder(id).join("explainer.json");
        let bytes = std::fs::read(path).map_err(|_| Error::Missing)?;
        serde_json::from_slice(&bytes).map_err(|e| Error::Storage(e.to_string()))
    }

    /// Takes the words and choices of `asked`.
    ///
    /// # Complexity
    /// O(s) in its size.
    pub fn save(&self, id: u32, asked: &Explainer) -> Result<(), Error> {
        check(asked)?;
        let _held = lock(&self.writing);
        let old = self.get(id)?;
        // The name and the language chip are not in the film; everything else is.
        let seen = Explainer {
            name: asked.name.clone(),
            language: asked.language.clone(),
            ..old
        };
        if seen != *asked {
            if matches!(self.rendering(id), Some(Render::Working(..))) {
                return Err(Error::Busy);
            }
            match std::fs::remove_file(self.folder(id).join("film.mp4")) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                    return Err(storage(error));
                }
                _ => {}
            }
            lock(&self.board).remove(&id);
        }
        self.write(id, asked)
    }

    /// A PNG of how the film looks while line `line` is shown.
    ///
    /// # Complexity
    /// O(s + p) for a frame of p pixels.
    pub fn preview(&self, id: u32, line: usize) -> Result<Vec<u8>, Error> {
        let one = self.get(id)?;
        let times = estimate_times(&one.lines);
        let &(start, end) = times.get(line).ok_or(Error::Missing)?;
        let mut ruler = Ruler::default();
        let svg = frame(
            piece(&one, &[]),
            &times,
            start + (end - start) * 0.7,
            &mut |text, size| ruler.width(text, size),
        );
        // A third of the film's size is plenty to judge the look.
        let small = (self.size.0.div_ceil(2), self.size.1.div_ceil(2));
        png(&svg, small).map_err(Error::Storage)
    }

    /// Starts making the film on another thread.
    ///
    /// # Complexity
    /// O(s) to check; the film itself is O(f p).
    pub fn render(&self, id: u32) -> Result<(), Error> {
        let one = self.get(id)?;
        complete(&one)?;
        {
            let mut board = lock(&self.board);
            if board.values().any(|r| matches!(r, Render::Working(..))) {
                return Err(Error::Busy);
            }
            board.insert(id, Render::Working(0, 1));
        }
        let (board, tools, folder) = (self.board.clone(), self.tools.clone(), self.folder(id));
        let size = if one.hd {
            (self.size.0 * 3 / 2, self.size.1 * 3 / 2)
        } else {
            self.size
        };
        std::thread::spawn(move || {
            let progress = |done, of| {
                lock(&board).insert(id, Render::Working(done, of));
            };
            let end = match film(tools.as_ref(), &folder, &one, size, &progress) {
                Ok(()) => Render::Done,
                Err(why) => Render::Failed(why),
            };
            lock(&board).insert(id, end);
        });
        Ok(())
    }

    /// How the last film of a project stands.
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
    /// O(n log n).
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
    fn write(&self, id: u32, one: &Explainer) -> Result<(), Error> {
        let bytes = serde_json::to_vec_pretty(one).map_err(|e| Error::Storage(e.to_string()))?;
        write_atomically(&self.folder(id).join("explainer.json"), &bytes).map_err(storage)
    }
}

/// What the templates draw from a project and from what was heard of its voice.
///
/// # Complexity
/// O(1).
fn piece<'a>(one: &'a Explainer, marks: &'a [Vec<(f64, f64)>]) -> Piece<'a> {
    Piece {
        template: &one.template,
        lines: &one.lines,
        labels: &one.labels,
        marks,
        signs: &one.signs,
    }
}

/// The sound of a film, when each line is shown, and when its words were heard.
struct Sound {
    path: PathBuf,
    times: Vec<(f64, f64)>,
    marks: Vec<Vec<(f64, f64)>>,
}

/// Makes the sound of the film, speaking only if the kept voice no longer fits.
///
/// # Complexity
/// O(n) in the length of the sound.
fn sound(tools: &dyn Tools, folder: &Path, one: &Explainer) -> Result<Sound, String> {
    let mut marks = Vec::new();
    let voice = folder.join("voice.wav");
    let times = if one.voice {
        let noted = folder.join("voice.times");
        let record = folder.join("voice.txt");
        let how = manner(&one.tone);
        // Speaking takes far longer than drawing, so it is done again only when the words
        // or the manner differ.
        let script = format!("{how}\n{}", one.lines.join("\n"));
        let kept = std::fs::read_to_string(&record)
            .is_ok_and(|old| old == script)
            .then(|| std::fs::read_to_string(&noted).ok())
            .flatten()
            .and_then(|text| {
                marks = read_marks(&text);
                read_times(&text)
            })
            .filter(|_| voice.is_file());
        let spoken = match kept {
            Some(times) => times,
            None => {
                let _ = std::fs::remove_file(&record);
                let _ = std::fs::remove_file(&noted);
                let times = tools.speak_lines(&one.lines, how, &voice)?;
                // The voice program may have noted what it heard; that is kept too.
                let heard = std::fs::read_to_string(&noted).unwrap_or_default();
                marks = read_marks(&heard);
                let text: String = times
                    .iter()
                    .enumerate()
                    .map(|(n, (a, b))| {
                        let said = marks.get(n).into_iter().flatten();
                        let said: String =
                            said.map(|(at, share)| format!(" {at}:{share}")).collect();
                        format!("{a} {b}{said}\n")
                    })
                    .collect();
                write_atomically(&noted, text.as_bytes()).map_err(|e| e.to_string())?;
                write_atomically(&record, script.as_bytes()).map_err(|e| e.to_string())?;
                times
            }
        };
        let shifted = spoken.into_iter();
        shifted
            .map(|(a, b)| (a + VOICE_DELAY, b + VOICE_DELAY))
            .collect()
    } else {
        estimate_times(&one.lines)
    };
    let seconds = length(&times).ceil() as u32;
    let music = if one.music {
        beat(seconds)
    } else {
        vec![0; seconds as usize * RATE as usize]
    };
    let under = folder.join("music.wav");
    write_atomically(&under, &wav::mono(RATE, &music)).map_err(|e| e.to_string())?;
    for (at, _) in marks.iter_mut().flatten() {
        *at += VOICE_DELAY;
    }
    if !one.voice {
        return Ok(Sound {
            path: under,
            times,
            marks: Vec::new(),
        });
    }
    let mixed = folder.join("sound.wav");
    tools.mix(&under, &voice, &mixed)?;
    Ok(Sound {
        path: mixed,
        times,
        marks,
    })
}

/// Makes the film: the sound first, then every frame, handed on as soon as it is painted.
///
/// # Complexity
/// O(f (s + p)) time for f frames, shared among k threads; O(k p) memory.
fn film(
    tools: &dyn Tools,
    folder: &Path,
    one: &Explainer,
    size: (u32, u32),
    progress: &dyn Fn(u32, u32),
) -> Result<(), String> {
    let Sound { path, times, marks } = sound(tools, folder, one)?;
    let frames = (length(&times) * f64::from(FPS) + 1e-6).floor() as usize;
    let part = folder.join("film.part");
    let video = folder.join("film.mp4");
    let made = (|| {
        let mut encoder = tools.encoder(size, FPS, &path, &part)?;
        let mut ruler = Ruler::default();
        let together = std::thread::available_parallelism().map_or(1, |n| n.get().min(6));
        let mut next = 0;
        while next < frames {
            let drawings: Vec<String> = (next..frames.min(next + together))
                .map(|n| {
                    frame(
                        piece(one, &marks),
                        &times,
                        n as f64 / f64::from(FPS),
                        &mut |text, at| ruler.width(text, at),
                    )
                })
                .collect();
            // Only this batch is ever held, and it leaves in order.
            let painted: Vec<Result<Vec<u8>, String>> = std::thread::scope(|scope| {
                let working: Vec<_> = drawings
                    .iter()
                    .map(|svg| scope.spawn(move || pixels(svg, size)))
                    .collect();
                working
                    .into_iter()
                    .map(|w| {
                        w.join()
                            .unwrap_or_else(|_| Err("painting failed".to_owned()))
                    })
                    .collect()
            });
            for rgba in painted {
                encoder.frame(&rgba?)?;
            }
            next += drawings.len();
            progress(next as u32, frames as u32);
        }
        encoder.finish()?;
        std::fs::rename(&part, &video).map_err(|e| e.to_string())
    })();
    if made.is_err() {
        // A half-made file is of no use; it may not even exist.
        let _ = std::fs::remove_file(&part);
    }
    made
}

/// Refuses what could not be drawn or spoken. A draft may still be unfinished.
///
/// # Complexity
/// O(s) in the size of the project.
fn check(one: &Explainer) -> Result<(), Error> {
    let refuse = |why: &str| Err(Error::Invalid(why.to_owned()));
    if one.name.trim().is_empty() || one.name.chars().count() > 60 {
        return refuse("the name has 1 to 60 characters");
    }
    let Some(needs) = needs(&one.template) else {
        return refuse("the template is weight or number");
    };
    if one.lines.len() > needs.most || one.labels.len() > needs.labels {
        return refuse("more lines or labels than this template holds");
    }
    if one.lines.iter().any(|line| line.chars().count() > 120) {
        return refuse("a line is limited to 120 characters");
    }
    if one.labels.iter().any(|label| label.chars().count() > 24) {
        return refuse("a label is limited to 24 characters");
    }
    if one.language.chars().count() > 20 {
        return refuse("the language name is too long");
    }
    if !(one.tone.is_empty() || STYLES.contains(&one.tone.as_str())) {
        return refuse("the voice is energetic, friendly or serious");
    }
    Ok(())
}

/// Refuses a film that is not finished being written.
///
/// # Complexity
/// O(s) in the size of the project.
fn complete(one: &Explainer) -> Result<(), Error> {
    let blank = |text: &String| text.trim().is_empty() || text.contains(['\n', '\r']);
    let whole = needs(&one.template)
        .is_some_and(|needs| one.lines.len() >= needs.fewest && one.labels.len() == needs.labels);
    if !whole || one.lines.iter().any(blank) || one.labels.iter().any(blank) {
        return Err(Error::Invalid(
            "every line and label needs its words first".to_owned(),
        ));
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

    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use sanggar_ad::raster::Picture;

    use super::*;
    use crate::tools::{Encoder, read_marks, read_times};

    #[derive(Default)]
    struct Seen {
        spoken: Vec<Vec<String>>,
        mixed: usize,
        frames: usize,
        bytes: usize,
        jobs: Vec<String>,
        corner: Vec<u8>,
        left: usize,
    }

    #[derive(Default, Clone)]
    struct Fake(Arc<Mutex<Seen>>);

    struct Frames(Arc<Mutex<Seen>>, PathBuf);

    impl Encoder for Frames {
        fn frame(&mut self, rgba: &[u8]) -> Result<(), String> {
            let mut seen = self.0.lock().unwrap();
            seen.frames += 1;
            seen.bytes = rgba.len();
            seen.corner = rgba.get(..4).unwrap_or_default().to_vec();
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
        fn stage(
            &self,
            job: &str,
            folder: &Path,
            frame: &mut dyn FnMut(&Path) -> Result<(), String>,
        ) -> Result<(), String> {
            self.0.lock().unwrap().jobs.push(job.to_owned());
            let asked: serde_json::Value = serde_json::from_str(job).map_err(|e| e.to_string())?;
            let side = |at: usize| asked["size"][at].as_u64().unwrap() as u32;
            // A blue picture stands in for the 3D render.
            let blue = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}"><rect width="{w}" height="{h}" fill="#0000ff"/></svg>"##,
                w = side(0),
                h = side(1)
            );
            let picture = crate::paint::png(&blue, (side(0), side(1)))?;
            for n in asked["frames"].as_array().unwrap() {
                let path = folder.join(format!("{n}.png"));
                std::fs::write(&path, &picture).map_err(|e| e.to_string())?;
                frame(&path)?;
                if path.exists() {
                    self.0.lock().unwrap().left += 1;
                }
            }
            Ok(())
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

    fn on_stage() -> Explainer {
        Explainer {
            name: "Gold".into(),
            template: "stage".into(),
            lines: vec!["Dig here?".into(), "Not yet.".into()],
            labels: vec!["walk".into(), "dig".into()],
            signs: vec!["GOLD".into()],
            ..Explainer::default()
        }
    }

    #[test]
    fn a_stage_film_lays_the_words_over_rendered_frames() {
        let root = home("stage");
        let fake = Fake::default();
        let explainers = Explainers::new(&root, Arc::new(fake.clone()), (72, 128));
        let id = explainers.create("Gold").unwrap();
        explainers.save(id, &on_stage()).unwrap();
        explainers.render(id).unwrap();
        assert_eq!(finished(&explainers, id), Render::Done);
        let seen = fake.0.lock().unwrap();
        let job: serde_json::Value = serde_json::from_str(seen.jobs.first().unwrap()).unwrap();
        assert_eq!(job["scenes"][0]["kind"], "walk");
        assert_eq!(job["scenes"][1]["kind"], "dig");
        // The second scene begins where the first ends.
        assert_eq!(job["scenes"][0]["end"], job["scenes"][1]["start"]);
        assert_eq!(seen.frames, job["frames"].as_array().unwrap().len());
        assert_eq!(seen.bytes, 72 * 128 * 4);
        assert_eq!(seen.corner, vec![0, 0, 255, 255]);
        // Each rendered picture is removed once it is in the film.
        assert_eq!(seen.left, 0);
        drop(seen);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_still_of_a_scene_is_rendered_once() {
        let root = home("still");
        let fake = Fake::default();
        let explainers = Explainers::new(&root, Arc::new(fake.clone()), (72, 128));
        let id = explainers.create("Gold").unwrap();
        explainers.save(id, &on_stage()).unwrap();
        assert!(explainers.preview(id, 0).unwrap().starts_with(b"\x89PNG"));
        assert!(explainers.preview(id, 0).unwrap().starts_with(b"\x89PNG"));
        assert_eq!(fake.0.lock().unwrap().jobs.len(), 1);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_line_needs_a_scene_that_exists() {
        let root = home("noscene");
        let explainers = Explainers::new(&root, Arc::new(Fake::default()), (72, 128));
        let id = explainers.create("Gold").unwrap();
        for labels in [vec!["walk"], vec!["walk", "volcano"]] {
            let asked = Explainer {
                labels: labels.into_iter().map(str::to_owned).collect(),
                ..on_stage()
            };
            explainers.save(id, &asked).unwrap();
            assert!(matches!(explainers.render(id), Err(Error::Invalid(_))));
        }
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
    fn a_film_never_outlives_the_words_it_was_made_from() {
        let root = home("stale");
        let explainers = Explainers::new(&root, Arc::new(Fake::default()), (72, 128));
        let id = explainers.create("x").unwrap();
        explainers.save(id, &two_lines()).unwrap();
        explainers.render(id).unwrap();
        assert_eq!(finished(&explainers, id), Render::Done);
        explainers.save(id, &two_lines()).unwrap();
        assert!(explainers.video(id).is_some(), "nothing changed");
        let renamed = Explainer {
            name: "Other name".into(),
            ..two_lines()
        };
        explainers.save(id, &renamed).unwrap();
        assert!(
            explainers.video(id).is_some(),
            "a name is not in the picture"
        );
        let rewritten = Explainer {
            lines: vec!["Changed.".into(), "Pay late.".into()],
            ..two_lines()
        };
        explainers.save(id, &rewritten).unwrap();
        assert!(explainers.video(id).is_none());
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
    fn heard_words_are_read_after_the_line_times() {
        let noted = "0.000 1.500 0.000:0 0.700:0.5\n1.850 3.000\n";
        assert_eq!(read_times(noted), Some(vec![(0.0, 1.5), (1.85, 3.0)]));
        assert_eq!(
            read_marks(noted),
            vec![vec![(0.0, 0.0), (0.7, 0.5)], Vec::new()]
        );
        // A mark that makes no sense is left out rather than believed.
        assert_eq!(
            read_marks("0 1 x:y 0.5:2 0.4:0.3\n"),
            vec![vec![(0.4, 0.3)]]
        );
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
