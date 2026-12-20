//! Where the studio keeps its files.

use std::path::{Path, PathBuf};

/// The folders and files under one data directory.
#[derive(Clone, Debug)]
pub struct Layout {
    root: PathBuf,
}

impl Layout {
    /// A studio kept under `root`.
    ///
    /// # Complexity
    /// O(n) in the length of the path.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// The folder itself.
    ///
    /// # Complexity
    /// O(1).
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Model files.
    ///
    /// # Complexity
    /// O(n) in the length of the path.
    pub fn models(&self) -> PathBuf {
        self.root.join("models")
    }

    /// Style and subject adapters.
    ///
    /// # Complexity
    /// O(n) in the length of the path.
    pub fn loras(&self) -> PathBuf {
        self.models().join("loras")
    }

    /// Images uploaded to be edited.
    ///
    /// # Complexity
    /// O(n) in the length of the path.
    pub fn inputs(&self) -> PathBuf {
        self.root.join("inputs")
    }

    /// Generated images.
    ///
    /// # Complexity
    /// O(n) in the length of the path.
    pub fn outputs(&self) -> PathBuf {
        self.root.join("outputs")
    }

    /// The job database.
    ///
    /// # Complexity
    /// O(n) in the length of the path.
    pub fn database(&self) -> PathBuf {
        self.root.join("jobs.db")
    }
}

/// When the newest of `files` last changed, in seconds since 1970; 0 when none can be read.
/// A project's own files tell when it was last worked on.
///
/// # Complexity
/// O(f) for f files.
pub fn latest_change(files: &[PathBuf]) -> u64 {
    files
        .iter()
        .filter_map(|file| std::fs::metadata(file).ok()?.modified().ok())
        .filter_map(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|since| since.as_secs())
        .max()
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, UNIX_EPOCH};

    fn kept_at(dir: &Path, name: &str, seconds: u64) -> PathBuf {
        let path = dir.join(name);
        let file = std::fs::File::create(&path).unwrap();
        file.set_modified(UNIX_EPOCH + Duration::from_secs(seconds))
            .unwrap();
        path
    }

    #[test]
    fn a_project_was_last_worked_on_when_its_newest_file_changed() {
        let dir = std::env::temp_dir().join(format!("sanggar-change-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let words = kept_at(&dir, "story.json", 1_000);
        let film = kept_at(&dir, "film.mp4", 5_000);
        let missing = dir.join("never-made.mp4");

        assert_eq!(latest_change(&[words.clone(), film.clone()]), 5_000);
        assert_eq!(
            latest_change(&[film, words.clone(), missing.clone()]),
            5_000
        );
        assert_eq!(latest_change(&[words]), 1_000);
        assert_eq!(
            latest_change(&[missing]),
            0,
            "nothing to read counts as never"
        );
        assert_eq!(latest_change(&[]), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
