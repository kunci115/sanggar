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
