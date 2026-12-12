//! Clips made at ElevenLabs on another thread, each kept with a label that says what made it,
//! so one made there can be set beside one made on this Mac.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde_json::json;

use crate::elevenclip::Clip;

/// How a cloud clip is going.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Sent, and being made at the service.
    Working,
    /// Saved and ready to watch.
    Done,
    /// Stopped, and why.
    Failed(String),
}

/// The cloud clips kept under one folder.
pub struct CloudClips {
    root: PathBuf,
    board: Arc<Mutex<BTreeMap<u32, Stage>>>,
}

/// The board, even if a thread died while holding it.
///
/// # Complexity
/// O(1).
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The label of a clip: what made it, in words a person can read next to the video.
///
/// # Complexity
/// O(1).
#[must_use]
pub fn label_of(clip: &Clip) -> String {
    format!(
        "ElevenLabs · {} · {} s · {} · {}",
        clip.model, clip.seconds, clip.resolution, clip.aspect
    )
}

/// What to tell the person when the service refuses a key without the video permission.
///
/// # Complexity
/// O(n) in the message.
#[must_use]
pub fn explained(why: &str) -> String {
    if why.contains("image_video_generation") {
        "Your ElevenLabs key lacks the Image & Video permission. Switch it on for the key in your ElevenLabs API key settings. Nothing was charged.".to_owned()
    } else if why.contains("paid_plan_required") || why.contains("(402)") {
        "ElevenLabs video needs a Pro plan or above. Nothing was charged.".to_owned()
    } else {
        why.to_owned()
    }
}

impl CloudClips {
    /// Cloud clips kept under `root`.
    ///
    /// # Complexity
    /// O(1).
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            board: Arc::new(Mutex::new(BTreeMap::new())),
        }
    }

    /// The folder of clip `id`.
    ///
    /// # Complexity
    /// O(1).
    fn folder(&self, id: u32) -> PathBuf {
        self.root.join(id.to_string())
    }

    /// Starts `clip` for `prompt`, with the key read from the variable named `key_variable`.
    /// Costs credits at the service when it works.
    ///
    /// # Complexity
    /// O(1) here; the service takes minutes on its own thread.
    pub fn start(&self, clip: Clip, prompt: &str, key_variable: &str) -> Result<u32, String> {
        let prompt = prompt.trim().to_owned();
        if !(3..=2000).contains(&prompt.chars().count()) {
            return Err("describe the clip in 3 to 2000 characters".to_owned());
        }
        let key = std::env::var(key_variable)
            .ok()
            .filter(|k| !k.trim().is_empty())
            .ok_or_else(|| format!("ElevenLabs needs its key in the {key_variable} variable"))?;
        let id = {
            let mut board = lock(&self.board);
            if board.values().any(|s| *s == Stage::Working) {
                return Err("another clip is being made at ElevenLabs".to_owned());
            }
            let id = std::fs::read_dir(&self.root)
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok())
                .max()
                .map_or(1, |most| most + 1);
            board.insert(id, Stage::Working);
            id
        };
        let (board, folder) = (self.board.clone(), self.folder(id));
        std::thread::spawn(move || {
            let begun = std::time::Instant::now();
            let made = std::fs::create_dir_all(&folder)
                .map_err(|e| e.to_string())
                .and_then(|()| {
                    let label = json!({ "label": label_of(&clip), "prompt": prompt });
                    std::fs::write(folder.join("label.json"), label.to_string())
                        .map_err(|e| e.to_string())?;
                    clip.make(key.trim(), &prompt, None, &folder.join("clip.mp4"))
                });
            let stage = match made {
                Ok(()) => {
                    let took = json!({ "label": label_of(&clip), "prompt": prompt, "seconds": begun.elapsed().as_secs() });
                    let _ = std::fs::write(folder.join("label.json"), took.to_string());
                    Stage::Done
                }
                Err(why) => Stage::Failed(explained(&why)),
            };
            lock(&board).insert(id, stage);
        });
        Ok(id)
    }

    /// How clip `id` is going, if it was started in this run.
    ///
    /// # Complexity
    /// O(log n) in the clips.
    pub fn state(&self, id: u32) -> Option<Stage> {
        lock(&self.board).get(&id).cloned()
    }

    /// The video of clip `id`, if it is ready.
    ///
    /// # Complexity
    /// O(1).
    pub fn video(&self, id: u32) -> Option<PathBuf> {
        Some(self.folder(id).join("clip.mp4")).filter(|p| p.is_file())
    }

    /// The label of clip `id`: what made it.
    ///
    /// # Complexity
    /// O(1).
    pub fn label(&self, id: u32) -> Option<String> {
        let kept = std::fs::read_to_string(self.folder(id).join("label.json")).ok()?;
        serde_json::from_str::<serde_json::Value>(&kept)
            .ok()?
            .get("label")?
            .as_str()
            .map(str::to_owned)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clip_is_labelled_with_what_made_it() {
        let label = label_of(&Clip::default());
        assert_eq!(
            label,
            "ElevenLabs · veo-3.1-fast-generate-001 · 4 s · 720p · 9:16"
        );
    }

    #[test]
    fn a_missing_permission_or_plan_is_explained_and_not_charged() {
        let denied =
            explained("ElevenLabs refused (401): missing the permission image_video_generation");
        assert!(
            denied.contains("Image & Video permission") && denied.contains("Nothing was charged")
        );
        assert!(explained("ElevenLabs refused (402): paid_plan_required").contains("Pro plan"));
        assert_eq!(
            explained("the clip took too long"),
            "the clip took too long"
        );
    }

    #[test]
    fn a_clip_needs_a_prompt_and_a_key() {
        let folder = std::env::temp_dir().join("sanggar-cloudclips-test");
        let clips = CloudClips::new(&folder);
        assert!(
            clips
                .start(Clip::default(), "ab", "SANGGAR_NO_SUCH_KEY")
                .is_err()
        );
        let why = clips
            .start(Clip::default(), "a woman on a bench", "SANGGAR_NO_SUCH_KEY")
            .unwrap_err();
        assert!(why.contains("SANGGAR_NO_SUCH_KEY"));
        assert_eq!(clips.state(1), None);
    }
}
