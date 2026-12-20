//! Films of a real place made from one sentence: the studio runs its own program as
//! `film make "<request>" <folder>` on another thread, and the caller asks how it is going.
//! The program writes `progress.json` in the folder after every stage and a line in
//! `steps.log` for every search, choice and review, so a page can show what is being done
//! and a restart of the studio loses nothing. A film being made can be stopped; every film
//! kept can be listed and watched again.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde_json::Value;

/// How far a place film has come.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// A stage is under way: its words, which one it is (from 1) and how many there are.
    Working {
        /// What is being done.
        what: String,
        /// The stage, counted from 1.
        stage: usize,
        /// How many stages there are.
        of: usize,
    },
    /// The film is ready.
    Done,
    /// It stopped, and why.
    Failed(String),
}

/// The place films kept under one folder.
pub struct Places {
    root: PathBuf,
    home: PathBuf,
    program: PathBuf,
    board: Arc<Mutex<BTreeMap<u32, Option<State>>>>,
    /// The process of each film being made, and whether the person stopped it.
    running: Arc<Mutex<BTreeMap<u32, (u32, bool)>>>,
}

/// The longest request: a sentence, or the pasted text of a news report.
pub const LONGEST: usize = 4000;
/// What a film that the person stopped says of itself.
pub const STOPPED: &str = "stopped at your request";
/// What a film says of itself when the studio was closed while it was being made.
pub const INTERRUPTED: &str = "it was not finished: the studio was closed while it was made";

/// The board, even if a thread died while holding it.
///
/// # Complexity
/// O(1).
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Why a film program that ended without saying so stopped: the last thing it wrote in
/// `make.log`, cut to a line, or that it wrote nothing.
///
/// # Complexity
/// O(n) in the log.
fn last_words(log: &str) -> String {
    let last = log
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with("note: run with"));
    match last {
        Some(line) => format!(
            "the film stopped; the last it said (make.log): {}",
            line.chars().take(300).collect::<String>()
        ),
        None => "the film stopped and said nothing; see make.log".to_owned(),
    }
}

/// What `progress.json` says, as a state; `None` when it says nothing usable.
///
/// # Complexity
/// O(1).
pub fn read_progress(text: &str) -> Option<State> {
    let said: Value = serde_json::from_str(text).ok()?;
    let number = |key: &str| said.get(key).and_then(Value::as_u64).map(|n| n as usize);
    let words = |key: &str| {
        said.get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    match said.get("state").and_then(Value::as_str)? {
        "working" => Some(State::Working {
            what: words("what"),
            stage: number("stage")?,
            of: number("of")?,
        }),
        "done" => Some(State::Done),
        "failed" => Some(State::Failed(words("note"))),
        _ => None,
    }
}

impl Places {
    /// Place films kept under `root`, made by `program` with the studio folder `home`.
    ///
    /// # Complexity
    /// O(1).
    pub fn new(root: &Path, home: &Path, program: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            home: home.to_path_buf(),
            program: program.to_path_buf(),
            board: Arc::new(Mutex::new(BTreeMap::new())),
            running: Arc::new(Mutex::new(BTreeMap::new())),
        }
    }

    /// The folder of place film `id`.
    ///
    /// # Complexity
    /// O(1).
    pub fn folder(&self, id: u32) -> PathBuf {
        self.root.join(id.to_string())
    }

    /// When the project was last worked on, in seconds since 1970: its request, its progress or its film, whichever changed
    /// last.
    ///
    /// # Complexity
    /// O(1).
    pub fn touched(&self, id: u32) -> u64 {
        let folder = self.folder(id);
        crate::layout::latest_change(&[
            folder.join("request.txt"),
            folder.join("progress.json"),
            folder.join("film.mp4"),
        ])
    }

    /// The next free number, one above the highest folder.
    ///
    /// # Complexity
    /// O(n) in the films kept.
    fn free(&self) -> u32 {
        std::fs::read_dir(&self.root)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok())
            .max()
            .map_or(1, |most| most + 1)
    }

    /// Starts a film about the place in `request`. Only one is made at a time, because
    /// rendering uses every core.
    ///
    /// # Complexity
    /// O(1) to start; the film itself is O(s) shots, rendering dominating.
    pub fn start(&self, request: &str) -> Result<u32, String> {
        let request = request.trim().to_owned();
        if !(5..=LONGEST).contains(&request.chars().count()) {
            return Err(format!(
                "say which place and what to show, in 5 to {LONGEST} characters"
            ));
        }
        let id = {
            let mut board = lock(&self.board);
            if board.values().any(Option::is_none) {
                return Err("another film of a place is being made".to_owned());
            }
            let id = self.free();
            board.insert(id, None);
            id
        };
        let folder = self.folder(id);
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        // What was asked is kept beside the film, so the list of films can say it.
        std::fs::write(folder.join("request.txt"), &request).map_err(|e| e.to_string())?;
        let log = std::fs::File::create(folder.join("make.log")).map_err(|e| e.to_string())?;
        let again = log.try_clone().map_err(|e| e.to_string())?;
        let mut child = Command::new(&self.program);
        // The request goes as one argument, never through a shell.
        child
            .args(["film", "make", &request])
            .arg(&folder)
            .env("SANGGAR_HOME", &self.home)
            .stdin(Stdio::null())
            .stdout(Stdio::from(log))
            .stderr(Stdio::from(again));
        // A group of its own: stopping the film also stops the Blender it started.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut child, 0);
        let mut made = match child.spawn() {
            Ok(made) => made,
            Err(e) => {
                let why = format!("the film program did not start: {e}");
                lock(&self.board).insert(id, Some(State::Failed(why)));
                return Ok(id);
            }
        };
        lock(&self.running).insert(id, (made.id(), false));
        let (board, running) = (self.board.clone(), self.running.clone());
        std::thread::spawn(move || {
            let ended = made.wait();
            let stopped = lock(&running)
                .remove(&id)
                .is_some_and(|(_, stopped)| stopped);
            let end = match ended {
                Ok(status) if status.success() => State::Done,
                Ok(_) if stopped => State::Failed(STOPPED.to_owned()),
                Ok(_) => {
                    let said = std::fs::read_to_string(folder.join("progress.json"))
                        .ok()
                        .and_then(|t| read_progress(&t));
                    match said {
                        Some(State::Failed(why)) => State::Failed(why),
                        _ => State::Failed(last_words(
                            &std::fs::read_to_string(folder.join("make.log")).unwrap_or_default(),
                        )),
                    }
                }
                Err(e) => State::Failed(format!("the film program was lost: {e}")),
            };
            // Said in the folder too, so the film is not taken for one still being made.
            if let State::Failed(why) = &end {
                let note = serde_json::json!({"state": "failed", "note": why});
                let _ = std::fs::write(folder.join("progress.json"), note.to_string());
            }
            lock(&board).insert(id, Some(end));
        });
        Ok(id)
    }

    /// Stops film `id` while it is being made: the film program and everything it started.
    ///
    /// # Complexity
    /// O(1).
    pub fn stop(&self, id: u32) -> Result<(), String> {
        let process = {
            let mut running = lock(&self.running);
            let entry = running.get_mut(&id).ok_or("that film is not being made")?;
            entry.1 = true;
            entry.0
        };
        // A minus before the number means the whole group of the process.
        let killed = Command::new("/bin/kill")
            .args(["-TERM", "--", &format!("-{process}")])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| format!("the film could not be stopped: {e}"))?;
        if killed.success() {
            Ok(())
        } else {
            Err("the film could not be stopped".to_owned())
        }
    }

    /// How film `id` stands; `None` if there is none.
    ///
    /// # Complexity
    /// O(1).
    pub fn state(&self, id: u32) -> Option<State> {
        let known = lock(&self.board).get(&id).cloned();
        match known {
            Some(Some(end)) => Some(end),
            Some(None) => Some(
                std::fs::read_to_string(self.folder(id).join("progress.json"))
                    .ok()
                    .and_then(|t| read_progress(&t))
                    .filter(|s| matches!(s, State::Working { .. }))
                    .unwrap_or(State::Working {
                        what: "Starting".to_owned(),
                        stage: 0,
                        of: 6,
                    }),
            ),
            // A film of an earlier run of the studio: finished, or left unfinished.
            None => self.video(id).map(|_| State::Done).or_else(|| {
                let said = std::fs::read_to_string(self.folder(id).join("progress.json")).ok()?;
                Some(match read_progress(&said) {
                    Some(State::Failed(why)) => State::Failed(why),
                    _ => State::Failed(INTERRUPTED.to_owned()),
                })
            }),
        }
    }

    /// What is known of film `id` besides how far it is: its title (the director's, else
    /// the first words of the request), what was asked, and whether it is a news film.
    ///
    /// # Complexity
    /// O(n) in the direction and the request.
    pub fn about(&self, id: u32) -> Value {
        let folder = self.folder(id);
        let request = std::fs::read_to_string(folder.join("request.txt")).unwrap_or_default();
        let direction: Value = std::fs::read_to_string(folder.join("direction.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or(Value::Null);
        let lines: Vec<&str> = direction
            .get("title")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect();
        let asked = direction
            .get("place")
            .and_then(Value::as_str)
            .unwrap_or(request.trim());
        let title = if lines.is_empty() {
            let short: String = asked.chars().take(60).collect();
            if short.is_empty() {
                format!("Film {id}")
            } else {
                short
            }
        } else {
            lines.join(" · ")
        };
        serde_json::json!({
            "title": title,
            "request": request.trim().chars().take(LONGEST).collect::<String>(),
            "kind": direction.get("kind").and_then(Value::as_str).unwrap_or("place"),
        })
    }

    /// Every film kept, the newest first: its number, how far it is, and what is known of
    /// it ([`Places::about`]).
    ///
    /// # Complexity
    /// O(n log n) in the films kept.
    pub fn list(&self) -> Vec<(u32, State, Value)> {
        let mut ids: Vec<u32> = std::fs::read_dir(&self.root)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok())
            .collect();
        ids.sort_unstable_by(|a, b| b.cmp(a));
        ids.into_iter()
            .filter_map(|id| Some((id, self.state(id)?, self.about(id))))
            .collect()
    }

    /// The last lines of what film `id` said it was doing, the oldest first.
    ///
    /// # Complexity
    /// O(n) in the log.
    pub fn steps(&self, id: u32) -> Vec<String> {
        let text = std::fs::read_to_string(self.folder(id).join("steps.log")).unwrap_or_default();
        let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        lines
            .iter()
            .skip(lines.len().saturating_sub(80))
            .map(|line| (*line).to_owned())
            .collect()
    }

    /// Who made the models film `id` downloaded: lines to copy beside the film when it is
    /// shown to others.
    ///
    /// # Complexity
    /// O(n) in the plan of the film.
    pub fn credits(&self, id: u32) -> Vec<String> {
        std::fs::read_to_string(self.folder(id).join("spec.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|spec| spec.get("credits")?.as_array().cloned())
            .into_iter()
            .flatten()
            .filter_map(|line| line.as_str().map(str::to_owned))
            .collect()
    }

    /// A picture of film `id` for a list: the first frame of its second shot (the first on
    /// the ground), else of its first.
    ///
    /// # Complexity
    /// O(s log s) for s shots.
    pub fn thumb(&self, id: u32) -> Option<PathBuf> {
        let mut shots: Vec<PathBuf> = std::fs::read_dir(self.folder(id).join("frames"))
            .ok()?
            .flatten()
            .map(|entry| entry.path().join("f_0001.png"))
            .filter(|frame| frame.is_file())
            .collect();
        shots.sort();
        shots.get(1).or(shots.first()).cloned()
    }

    /// The finished film `id`, if there is one.
    ///
    /// # Complexity
    /// O(1).
    pub fn video(&self, id: u32) -> Option<PathBuf> {
        Some(self.folder(id).join("film.mp4")).filter(|path| path.is_file())
    }

    /// The picture of the colour review, every shot side by side after grading, if it was made.
    ///
    /// # Complexity
    /// O(1).
    pub fn sheet(&self, id: u32) -> Option<PathBuf> {
        Some(self.folder(id).join("grade/after.png")).filter(|path| path.is_file())
    }

    /// What the quality gates found wrong that no camera or grade could mend, as lines,
    /// after what the film lacks or shows only roughly.
    ///
    /// # Complexity
    /// O(s) shots.
    pub fn notes(&self, id: u32) -> Vec<String> {
        let lacking: Vec<String> = std::fs::read_to_string(self.folder(id).join("spec.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|spec| spec.get("notes")?.as_array().cloned())
            .into_iter()
            .flatten()
            .filter_map(|note| note.as_str().map(str::to_owned))
            .filter(|note| note.starts_with("the film has no") || note.contains("rough stand-in"))
            .collect();
        let text = std::fs::read_to_string(self.folder(id).join("shoot/notes.json")).ok();
        let rounds: Vec<Value> = text
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        // The film keeps, for every shot, the camera of the round that scored best: what is
        // said of a shot is what was said of that round, not of the last one.
        let mut kept: Vec<(String, f64, String)> = Vec::new();
        for answer in rounds
            .iter()
            .filter_map(|round| round.get("answer")?.as_array())
            .flatten()
        {
            let Some(shot) = answer.get("id").and_then(Value::as_str) else {
                continue;
            };
            let score = answer.get("score").and_then(Value::as_f64).unwrap_or(100.0);
            let fix = answer
                .get("fix_in_scene")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_owned();
            match kept.iter_mut().find(|(known, _, _)| known == shot) {
                Some(best) if score > best.1 => *best = (shot.to_owned(), score, fix),
                Some(_) => {}
                None => kept.push((shot.to_owned(), score, fix)),
            }
        }
        let gate = kept
            .into_iter()
            .filter(|(_, score, fix)| *score < 80.0 && !fix.is_empty())
            .map(|(shot, _, fix)| format!("{shot}: {fix}"));
        lacking.into_iter().chain(gate).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("sanggar_places_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    fn wait(places: &Places, id: u32) -> State {
        for _ in 0..200 {
            if let Some(state @ (State::Done | State::Failed(_))) = places.state(id) {
                return state;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        State::Failed("timed out".to_owned())
    }

    #[test]
    fn progress_is_read_as_a_stage_a_success_or_a_failure_and_nothing_else_is_believed() {
        let working = r#"{"state":"working","stage":3,"of":6,"what":"Checking"}"#;
        assert_eq!(
            read_progress(working),
            Some(State::Working {
                what: "Checking".to_owned(),
                stage: 3,
                of: 6
            })
        );
        assert_eq!(read_progress(r#"{"state":"done"}"#), Some(State::Done));
        assert_eq!(
            read_progress(r#"{"state":"failed","note":"no map"}"#),
            Some(State::Failed("no map".to_owned()))
        );
        assert_eq!(read_progress(r#"{"state":"dancing"}"#), None);
        assert_eq!(read_progress("not json"), None);
    }

    #[test]
    fn a_request_must_name_a_place_and_only_one_film_is_made_at_a_time() {
        let root = scratch("one");
        let places = Places::new(&root, &root, Path::new("/bin/sleep"));
        assert!(places.start("hi").is_err());
        assert!(places.start(&"x".repeat(LONGEST + 1)).is_err());
        // `sleep film make ...` fails at once, but the first start holds the board until then.
        let first = places.start("Malioboro at dusk, shops and a becak");
        assert!(first.is_ok());
        if let Ok(id) = first {
            assert!(matches!(wait(&places, id), State::Failed(_)));
        }
        assert!(places.video(99).is_none());
    }

    #[test]
    fn a_program_that_fails_is_reported_with_its_reason_from_progress() {
        let root = scratch("fail");
        let places = Places::new(&root, &root, Path::new("/usr/bin/false"));
        let started = places.start("Malioboro at dusk, shops and a becak");
        let id = started.unwrap_or(0);
        assert!(matches!(wait(&places, id), State::Failed(why) if why.contains("make.log")));
        assert_eq!(places.state(404), None);
    }

    #[test]
    fn a_film_that_dies_without_a_word_in_progress_is_explained_from_its_log() {
        let log = "Saved: 'x.png'\n\nthread 'main' panicked at f64.rs:1643:9:\nmin > max, or \
                   either was NaN. min = 164.9, max = 120.0\nnote: run with `RUST_BACKTRACE=1` \
                   environment variable to display a backtrace\n\n";
        assert_eq!(
            last_words(log),
            "the film stopped; the last it said (make.log): min > max, or either was NaN. \
             min = 164.9, max = 120.0"
        );
        assert!(last_words(" \n").contains("said nothing"));
        assert!(last_words(&"x".repeat(900)).chars().count() < 360);
    }

    #[test]
    fn a_film_being_made_can_be_stopped_and_says_so() {
        let root = scratch("stop");
        // A program that would run for a minute: `sleep 60` whatever it is asked to make.
        let program = root.join("slow.sh");
        let _ = std::fs::write(&program, "#!/bin/sh\nsleep 60\n");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755));
        }
        let places = Places::new(&root.join("films"), &root, &program);
        let id = places
            .start("Malioboro at dusk, shops and a becak")
            .unwrap_or(0);
        assert!(matches!(places.state(id), Some(State::Working { .. })));
        assert!(places.stop(99).is_err(), "no such film is being made");
        assert_eq!(places.stop(id), Ok(()));
        assert_eq!(wait(&places, id), State::Failed(STOPPED.to_owned()));
        // It is said in the folder too, so a later run of the studio knows.
        let again = Places::new(&root.join("films"), &root, &program);
        assert_eq!(again.state(id), Some(State::Failed(STOPPED.to_owned())));
        assert!(places.stop(id).is_err(), "it is not being made any more");
    }

    #[test]
    fn every_film_kept_is_listed_with_what_was_asked_and_what_it_is_called() {
        let root = scratch("list");
        let places = Places::new(&root, &root, Path::new("/usr/bin/false"));
        // A finished film of an earlier run, with the director's title.
        let old = places.folder(3);
        let _ = std::fs::create_dir_all(old.join("frames/s01_aerial"));
        let _ = std::fs::create_dir_all(old.join("frames/s02_street"));
        let _ = std::fs::write(old.join("frames/s01_aerial/f_0001.png"), "a");
        let _ = std::fs::write(old.join("frames/s02_street/f_0001.png"), "b");
        let _ = std::fs::write(old.join("film.mp4"), "v");
        let _ = std::fs::write(
            old.join("request.txt"),
            " Berita: sesuatu terjadi di Depok \n",
        );
        let _ = std::fs::write(
            old.join("direction.json"),
            r#"{"kind":"news","place":"Depok","title":["Tersangka ditetapkan"," Kasus di Depok "]}"#,
        );
        let _ = std::fs::write(
            old.join("spec.json"),
            r#"{"credits":["Police car: model by Ana, CC Attribution, https://x/y"],
                "notes":["the film has no 'Evidence table': it could not be found or built","other"]}"#,
        );
        let _ = std::fs::write(old.join("steps.log"), "00:01  one\n\n00:02  two\n");
        // A film that was being made when the studio was closed.
        let cut = places.folder(4);
        let _ = std::fs::create_dir_all(&cut);
        let _ = std::fs::write(
            cut.join("progress.json"),
            r#"{"state":"working","stage":4,"of":6}"#,
        );
        let listed = places.list();
        let ids: Vec<u32> = listed.iter().map(|(id, _, _)| *id).collect();
        assert_eq!(ids, [4, 3], "the newest first");
        assert_eq!(
            listed.first().map(|(_, state, _)| state.clone()),
            Some(State::Failed(INTERRUPTED.to_owned()))
        );
        let about = listed
            .get(1)
            .map(|(_, _, about)| about.clone())
            .unwrap_or_default();
        assert_eq!(about["title"], "Tersangka ditetapkan · Kasus di Depok");
        assert_eq!(about["request"], "Berita: sesuatu terjadi di Depok");
        assert_eq!(about["kind"], "news");
        assert_eq!(places.about(4)["title"], "Film 4");
        assert_eq!(places.steps(3), ["00:01  one", "00:02  two"]);
        assert_eq!(places.credits(3).len(), 1);
        assert_eq!(
            places.notes(3).len(),
            1,
            "what the film lacks, not every note"
        );
        assert!(
            places
                .thumb(3)
                .is_some_and(|p| p.ends_with("s02_street/f_0001.png"))
        );
        assert!(places.thumb(4).is_none() && places.steps(4).is_empty());
    }

    #[test]
    fn what_is_said_of_a_shot_is_what_was_said_of_the_camera_the_film_kept() {
        let root = scratch("kept");
        let places = Places::new(&root, &root, Path::new("/bin/true"));
        let folder = places.folder(2).join("shoot");
        let _ = std::fs::create_dir_all(&folder);
        // Shot a was better in round 1 (kept); shot b got good in round 2.
        let rounds = r#"[{"round":1,"answer":[
            {"id":"a","score":68,"fix_in_scene":"add the car"},
            {"id":"b","score":30,"fix_in_scene":"empty street"}]},
          {"round":2,"answer":[
            {"id":"a","score":2,"fix_in_scene":"the picture is blank"},
            {"id":"b","score":85,"fix_in_scene":""}]}]"#;
        let _ = std::fs::write(folder.join("notes.json"), rounds);
        assert_eq!(places.notes(2), ["a: add the car"]);
    }

    #[test]
    fn what_no_camera_could_mend_is_listed_for_shots_scored_below_eighty() {
        let root = scratch("notes");
        let places = Places::new(&root, &root, Path::new("/bin/true"));
        let folder = places.folder(7).join("shoot");
        let _ = std::fs::create_dir_all(&folder);
        let rounds = r#"[{"round":1,"answer":[
            {"id":"a","score":40,"fix_in_scene":"add a crowd"},
            {"id":"b","score":90,"fix_in_scene":"nothing"},
            {"id":"c","score":30,"fix_in_scene":""}]}]"#;
        let _ = std::fs::write(folder.join("notes.json"), rounds);
        assert_eq!(places.notes(7), ["a: add a crowd"]);
    }
}
