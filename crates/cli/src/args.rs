//! Command line options.

use std::path::PathBuf;

/// Options of one run.
#[derive(Debug, PartialEq, Eq)]
pub struct Args {
    /// Path of `sd-server`.
    pub engine: PathBuf,
    /// Folder holding the model files.
    pub models: PathBuf,
    /// Folder for the images.
    pub out: PathBuf,
    /// Number of images.
    pub count: u32,
    /// Width and height in pixels.
    pub size: u32,
    /// Loopback port of the engine.
    pub port: u16,
}

/// Reads `--name value` pairs.
///
/// # Complexity
/// O(n) in the number of arguments.
pub fn parse(_args: impl IntoIterator<Item = String>) -> Result<Args, String> {
    Err(String::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(line: &str) -> Result<Args, String> {
        parse(line.split_whitespace().map(str::to_owned))
    }

    #[test]
    fn fills_defaults() {
        let args = parsed("--engine e --models m --out o").unwrap();
        assert_eq!((args.count, args.size, args.port), (1, 512, 18787));
    }

    #[test]
    fn reads_every_option() {
        let args = parsed("--engine e --models m --out o --count 3 --size 1024 --port 9").unwrap();
        assert_eq!((args.count, args.size, args.port), (3, 1024, 9));
        assert_eq!(args.engine, PathBuf::from("e"));
    }

    #[test]
    fn names_what_is_wrong() {
        for (line, word) in [
            ("--models m --out o", "--engine"),
            ("--engine e --models m --out o --count x", "--count"),
            ("--engine e --models m --out o --colour red", "--colour"),
            ("--engine", "--engine"),
        ] {
            let error = parsed(line).unwrap_err();
            assert!(error.contains(word), "{line}: {error}");
        }
    }
}
