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
    /// Number of images to add; 0 only finishes what is waiting.
    pub count: u32,
    /// Queue database.
    pub db: PathBuf,
    /// Width and height in pixels.
    pub size: u32,
    /// Loopback port of the engine.
    pub port: u16,
}

/// Reads `--name value` pairs.
///
/// # Complexity
/// O(n) in the number of arguments.
pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let mut args = args.into_iter();
    let (mut engine, mut models, mut out, mut db) = (None, None, None, None);
    let (mut count, mut size, mut port) = (1, 512, 18787);
    while let Some(name) = args.next() {
        let value = args.next().ok_or_else(|| format!("{name} needs a value"))?;
        match name.as_str() {
            "--engine" => engine = Some(PathBuf::from(value)),
            "--models" => models = Some(PathBuf::from(value)),
            "--out" => out = Some(PathBuf::from(value)),
            "--db" => db = Some(PathBuf::from(value)),
            "--count" => count = number(&name, &value)?,
            "--size" => size = number(&name, &value)?,
            "--port" => port = number(&name, &value)?,
            _ => return Err(format!("unknown option {name}")),
        }
    }
    let required = |value: Option<PathBuf>, name| value.ok_or(format!("{name} is required"));
    let out = required(out, "--out")?;
    Ok(Args {
        db: db.unwrap_or_else(|| out.join("jobs.db")),
        engine: required(engine, "--engine")?,
        models: required(models, "--models")?,
        out,
        count,
        size,
        port,
    })
}

/// Parses a numeric option.
///
/// # Complexity
/// O(n) in the length of the value.
fn number<T: std::str::FromStr>(name: &str, value: &str) -> Result<T, String> {
    value
        .parse()
        .map_err(|_| format!("{name} expects a number, got {value}"))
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

    #[test]
    fn keeps_the_queue_beside_the_images_unless_told_otherwise() {
        let args = parsed("--engine e --models m --out o").unwrap();
        assert_eq!(args.db, PathBuf::from("o/jobs.db"));
        let args = parsed("--engine e --models m --out o --db q.db").unwrap();
        assert_eq!(args.db, PathBuf::from("q.db"));
    }
}
