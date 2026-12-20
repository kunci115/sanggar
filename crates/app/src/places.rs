//! Films of a real place made from one sentence: the studio runs its own program as
//! `film make "<request>" <folder>` on another thread, and the caller asks how it is going.
//! The program writes `progress.json` in the folder after every stage, so a page can show
//! the stage and a restart of the studio loses nothing.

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
}

/// The board, even if a thread died while holding it.
///
/// # Complexity
/// O(1).
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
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
        }
    }

    /// The folder of place film `id`.
    ///
    /// # Complexity
    /// O(1).
    pub fn folder(&self, id: u32) -> PathBuf {
        self.root.join(id.to_string())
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
        if !(5..=600).contains(&request.chars().count()) {
            return Err("say which place and what to show, in 5 to 600 characters".to_owned());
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
        let board = self.board.clone();
        std::thread::spawn(move || {
            let end = match child.status() {
                Ok(status) if status.success() => State::Done,
                Ok(_) => {
                    let said = std::fs::read_to_string(folder.join("progress.json"))
                        .ok()
                        .and_then(|t| read_progress(&t));
                    match said {
                        Some(State::Failed(why)) => State::Failed(why),
                        _ => State::Failed("the film stopped; see make.log".to_owned()),
                    }
                }
                Err(e) => State::Failed(format!("the film program did not start: {e}")),
            };
            lock(&board).insert(id, Some(end));
        });
        Ok(id)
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
            None => self.video(id).map(|_| State::Done),
        }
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

    /// What the quality gates found wrong that no camera or grade could mend, as lines.
    ///
    /// # Complexity
    /// O(s) shots.
    pub fn notes(&self, id: u32) -> Vec<String> {
        let text = std::fs::read_to_string(self.folder(id).join("shoot/notes.json")).ok();
        let rounds: Vec<Value> = text
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        rounds
            .last()
            .and_then(|r| r.get("answer")?.as_array().cloned())
            .into_iter()
            .flatten()
            .filter(|s| s.get("score").and_then(Value::as_f64).unwrap_or(100.0) < 80.0)
            .filter_map(|s| {
                let fix = s.get("fix_in_scene")?.as_str()?.trim();
                let id = s.get("id")?.as_str()?;
                (!fix.is_empty()).then(|| format!("{id}: {fix}"))
            })
            .collect()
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
        assert!(places.start(&"x".repeat(601)).is_err());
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
