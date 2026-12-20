//! What a film in the making is doing, said in plain lines for whoever waits. `film make`
//! names a file once ([`to`]); every stage, search, choice and review then says a line
//! ([`say`]), which is added to the file with the time since the film began. A page reads the
//! end of the file ([`last`]) and shows it, so a film that takes half an hour is not a
//! silent wait. A command run on its own names no file and says nothing.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Instant;

/// The file the steps go to, and when the film began.
static LOG: OnceLock<(PathBuf, Instant)> = OnceLock::new();

/// The most letters of one line: a reason an agent gives can run to a paragraph.
const MOST: usize = 260;

/// Names the file the steps of this film are written to, and starts its clock. The first
/// call counts; a film has one log.
///
/// # Complexity
/// O(1).
pub fn to(file: &Path) {
    let _ = LOG.set((file.to_path_buf(), Instant::now()));
}

/// One line of the log: minutes and seconds since the film began, then the words on a
/// single line, cut to [`MOST`] letters. Two spaces before the words are kept: they mark a
/// step inside a step.
///
/// # Complexity
/// O(n) in the text.
pub fn line(elapsed: u64, text: &str) -> String {
    let inside = if text.starts_with("  ") { "  " } else { "" };
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut: String = flat.chars().take(MOST).collect();
    let more = if flat.chars().count() > MOST {
        "…"
    } else {
        ""
    };
    format!(
        "{:02}:{:02}  {inside}{cut}{more}",
        elapsed / 60,
        elapsed % 60
    )
}

/// Says one step of the film being made. Nothing happens when no file was named.
///
/// # Complexity
/// O(n) in the text; one append to the file.
pub fn say(text: &str) {
    let Some((file, began)) = LOG.get() else {
        return;
    };
    if let Ok(mut log) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)
    {
        let _ = writeln!(log, "{}", line(began.elapsed().as_secs(), text));
    }
}

/// The last `most` lines of the text of a steps file that say something.
///
/// # Complexity
/// O(n) in the text.
pub fn last(text: &str, most: usize) -> Vec<String> {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    lines
        .iter()
        .skip(lines.len().saturating_sub(most))
        .map(|l| (*l).to_owned())
        .collect()
}

/// The shot whose frame Blender says it saved in `line` (`Saved: '.../frames/<shot>/f_0001.png'`),
/// `None` for any other line.
///
/// # Complexity
/// O(n) in the line.
pub fn shot_of_saved(line: &str) -> Option<&str> {
    let path = line.split("Saved: '").nth(1)?.split('\'').next()?;
    let mut parts = path.rsplit('/');
    let frame = parts.next()?;
    let shot = parts.next()?;
    (frame.starts_with("f_") && !shot.is_empty()).then_some(shot)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_is_one_timed_line_however_long_the_reason() {
        assert_eq!(line(0, "Directing the film"), "00:00  Directing the film");
        assert_eq!(line(754, " two\nlines\t here "), "12:34  two lines here");
        assert_eq!(line(61, "  inside a step"), "01:01    inside a step");
        let long = line(5, &"word ".repeat(200));
        assert!(long.ends_with('…') && long.chars().count() < MOST + 12);
    }

    #[test]
    fn the_page_is_given_the_end_of_the_log() {
        let text = "00:01  one\n\n00:02  two\n00:03  three\n";
        assert_eq!(last(text, 2), ["00:02  two", "00:03  three"]);
        assert_eq!(last(text, 9).len(), 3);
        assert!(last("", 5).is_empty());
    }

    #[test]
    fn the_shot_being_rendered_is_read_from_what_blender_says() {
        let said =
            "00:01.421  render           | Saved: '/x/places/3/frames/s02_street/f_0012.png'";
        assert_eq!(shot_of_saved(said), Some("s02_street"));
        assert_eq!(shot_of_saved("Saved: '/x/still/s02_street.png'"), None);
        assert_eq!(shot_of_saved("Fra:12 Mem:80M | Syncing"), None);
    }
}
