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

/// Options of `sanggar serve`.
#[derive(Debug, PartialEq, Eq)]
pub struct Serve {
    /// Data folder.
    pub home: PathBuf,
    /// Path of `sd-server`, when given.
    pub engine: Option<PathBuf>,
    /// Port of the interface.
    pub port: u16,
    /// Open the page in the browser.
    pub open: bool,
}

/// Reads the options of `serve`; `default_home` is used without `--home`.
///
/// # Complexity
/// O(n) in the number of arguments.
pub fn parse_serve(
    args: impl IntoIterator<Item = String>,
    default_home: Option<PathBuf>,
) -> Result<Serve, String> {
    let mut args = args.into_iter();
    let (mut home, mut engine, mut port, mut open) = (default_home, None, 18788, false);
    while let Some(name) = args.next() {
        if name == "--open" {
            open = true;
            continue;
        }
        let value = args.next().ok_or_else(|| format!("{name} needs a value"))?;
        match name.as_str() {
            "--home" => home = Some(PathBuf::from(value)),
            "--engine" => engine = Some(PathBuf::from(value)),
            "--port" => port = number(&name, &value)?,
            _ => return Err(format!("unknown option {name}")),
        }
    }
    Ok(Serve {
        home: home.ok_or("--home is required")?,
        engine,
        port,
        open,
    })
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

    fn served(line: &str) -> Result<Serve, String> {
        parse_serve(
            line.split_whitespace().map(str::to_owned),
            Some(PathBuf::from("/h")),
        )
    }

    #[test]
    fn serves_with_no_options_at_all() {
        let serve = served("").unwrap();
        assert_eq!((serve.port, serve.open), (18788, false));
        assert_eq!((serve.home, serve.engine), (PathBuf::from("/h"), None));
    }

    #[test]
    fn reads_the_serve_options() {
        let serve = served("--open --home /x --engine e --port 5").unwrap();
        assert_eq!((serve.port, serve.open), (5, true));
        assert_eq!(serve.home, PathBuf::from("/x"));
        assert_eq!(serve.engine, Some(PathBuf::from("e")));
        assert!(served("--what 1").is_err());
        assert!(served("--port").is_err());
        assert!(parse_serve(Vec::new(), None).is_err());
    }
}
