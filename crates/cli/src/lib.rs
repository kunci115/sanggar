//! Pieces of the headless `sanggar` command.

pub mod args;

use std::path::PathBuf;

/// The first candidate that is a file.
///
/// # Complexity
/// O(c) for c candidates.
pub fn find_engine(candidates: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    candidates.into_iter().find(|path| path.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_first_engine_that_exists() {
        let here = std::env::current_exe().unwrap();
        let found = find_engine([PathBuf::from("/nope"), here.clone()]);
        assert_eq!(found, Some(here));
        assert_eq!(find_engine([std::env::temp_dir()]), None);
    }
}
