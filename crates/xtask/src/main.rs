//! Command line entry point of the guard rails.
//!
//! `cargo xtask complexity` checks every source file under `crates/`.
//! `cargo xtask commit <subject> <previous subject> <diff file>` prints the commit kind.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use xtask::commit::{self, Kind};
use xtask::complexity::missing_complexity;

/// Dispatches the subcommand.
///
/// # Complexity
/// O(n) in the total size of the files read.
fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["complexity"] => check_complexity(Path::new("crates")),
        ["commit", subject, previous, diff] => check_commit(subject, previous, Path::new(diff)),
        _ => Err("usage: xtask complexity | commit <subject> <previous> <diff file>".to_owned()),
    };
    match result.and_then(|output| writeln!(io::stdout(), "{output}").map_err(|e| e.to_string())) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            // Nothing is left to report to when stderr itself fails.
            let _ = writeln!(io::stderr(), "{message}");
            ExitCode::FAILURE
        }
    }
}

/// Reports every function without a complexity note.
///
/// # Complexity
/// O(n) in the total size of the Rust files under `root`.
fn check_complexity(root: &Path) -> Result<String, String> {
    let mut files = Vec::new();
    rust_files(root, &mut files).map_err(|e| format!("{}: {e}", root.display()))?;
    let mut problems = Vec::new();
    for file in &files {
        let at = |e: &dyn std::fmt::Display| format!("{}: {e}", file.display());
        let source = std::fs::read_to_string(file).map_err(|e| at(&e))?;
        for name in missing_complexity(&source).map_err(|e| at(&e))? {
            problems.push(format!(
                "{}: `{name}` has no `# Complexity` O(..)",
                file.display()
            ));
        }
    }
    if problems.is_empty() {
        Ok(format!("complexity notes: {} files ok", files.len()))
    } else {
        Err(problems.join("\n"))
    }
}

/// Collects the `.rs` files below `dir`, leaving out integration tests and build output.
///
/// # Complexity
/// O(e) in the number of directory entries.
fn rust_files(dir: &Path, found: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            if !path.ends_with("tests") && !path.ends_with("target") {
                rust_files(&path, found)?;
            }
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            found.push(path);
        }
    }
    Ok(())
}

/// Validates a commit and prints `red` or `green`: what the test run must show.
///
/// # Complexity
/// O(n) in the size of the staged diff.
fn check_commit(subject: &str, previous: &str, diff: &Path) -> Result<String, String> {
    match commit::classify(subject)? {
        Kind::Red => Ok("red".to_owned()),
        Kind::Other => Ok("green".to_owned()),
        Kind::NeedsTest => {
            let diff = std::fs::read(diff).map_err(|e| e.to_string())?;
            if commit::has_test_evidence(previous, &String::from_utf8_lossy(&diff)) {
                Ok("green".to_owned())
            } else {
                Err("feat/fix/perf needs a test: commit `test(red):` first or add one".to_owned())
            }
        }
    }
}
