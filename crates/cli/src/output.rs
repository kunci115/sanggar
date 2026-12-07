//! Writing results so that a crash never leaves half a file.

use std::fs::File;
use std::io::{self, Write};
use std::path::Path;

/// Writes `bytes` next to `path` and renames them into place.
///
/// # Complexity
/// O(n) in the number of bytes.
pub fn write_atomically(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let partial = path.with_extension("part");
    let mut file = File::create(&partial)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    std::fs::rename(partial, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("sanggar-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn leaves_only_the_finished_file() {
        let dir = scratch("atomic");
        write_atomically(&dir.join("a.png"), b"image").unwrap();
        assert_eq!(std::fs::read(dir.join("a.png")).unwrap(), b"image");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reports_a_folder_that_does_not_exist() {
        let path = scratch("missing").join("nope").join("a.png");
        assert!(write_atomically(&path, b"x").is_err());
    }
}
