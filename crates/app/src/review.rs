//! A look at a finished film before a person spends time watching it: what `ffmpeg` says about
//! dead stretches, black frames, cuts and loudness becomes a short list of problems, each with
//! the way to mend it. The idea is taken from the `check` of givemotion (MIT).

use serde::Serialize;

/// The loudness short videos are mixed to, in LUFS.
pub const TARGET_LUFS: f64 = -16.0;

/// One thing worth fixing.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Issue {
    /// A stable short name.
    pub code: &'static str,
    /// What is wrong, with the seconds.
    pub message: String,
    /// What to do about it.
    pub fix: &'static str,
}

/// What was found in a film.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Report {
    /// How long the film runs, in seconds.
    pub seconds: f64,
    /// Seconds at which the picture changes sharply.
    pub cuts: Vec<f64>,
    /// How loud it is, in LUFS, when it has sound.
    pub loudness: Option<f64>,
    /// Problems, worst first.
    pub issues: Vec<Issue>,
}

/// The report for a film whose number of shots is known, not guessed from changes in the picture:
/// a 3D scene in one place changes little between scenes, so the guess runs far too slow.
///
/// # Complexity
/// O(i) for i issues.
#[must_use]
pub fn with_shots(mut report: Report, shots: usize) -> Report {
    report.issues.retain(|issue| issue.code != "slow-cuts");
    let each = report.seconds / shots.max(1) as f64;
    if report.seconds > 6.0 && each > 4.5 {
        let at = report
            .issues
            .iter()
            .position(|i| i.code == "loudness")
            .unwrap_or(report.issues.len());
        report.issues.insert(
            at,
            Issue {
                code: "slow-cuts",
                message: format!("{each:.1} s a scene on average"),
                fix: "use more, shorter scenes",
            },
        );
    }
    report
}

/// The `ffmpeg` arguments that make the report text: freeze, black, cuts and loudness in one pass.
///
/// # Complexity
/// O(1).
pub fn inspect_args(video: &std::path::Path) -> Vec<String> {
    let filter = "freezedetect=n=0.003:d=1.2,blackdetect=d=0.25:pix_th=0.1,\
                  select='gt(scene,0.12)',showinfo";
    let mut args: Vec<String> = ["-hide_banner", "-nostats", "-i"]
        .map(str::to_owned)
        .to_vec();
    args.push(video.display().to_string());
    args.extend(["-vf", filter, "-af", "ebur128", "-f", "null", "-"].map(str::to_owned));
    args
}

/// The number after `key` in `line`, when there is one.
///
/// # Complexity
/// O(n) in the length of the line.
fn after(line: &str, key: &str) -> Option<f64> {
    let rest = line.split(key).nth(1)?.trim_start();
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
        .unwrap_or(rest.len());
    rest[..end].parse().ok()
}

/// Reads what `ffmpeg` printed into a report.
///
/// # Complexity
/// O(n) in the length of the text.
pub fn read(text: &str) -> Report {
    let mut seconds = 0.0;
    let (mut cuts, mut freezes, mut blacks) = (Vec::new(), Vec::new(), Vec::new());
    let mut open: Option<f64> = None;
    let mut loudness = None;
    for line in text.lines() {
        if let Some(rest) = line.trim().strip_prefix("Duration:") {
            let clock = rest.trim().split(',').next().unwrap_or("");
            let parts: Vec<f64> = clock.split(':').filter_map(|p| p.parse().ok()).collect();
            if let [h, m, s] = parts[..] {
                seconds = h * 3600.0 + m * 60.0 + s;
            }
        }
        if let Some(start) = after(line, "freeze_start:") {
            open = Some(start);
        }
        if let Some(length) = after(line, "freeze_duration:") {
            freezes.push((open.take().unwrap_or(0.0), length));
        }
        if let (Some(start), Some(length)) =
            (after(line, "black_start:"), after(line, "black_duration:"))
        {
            blacks.push((start, length));
        }
        if let (true, Some(at)) = (line.contains("showinfo"), after(line, "pts_time:")) {
            cuts.push(at);
        }
        if line.trim_start().starts_with("I:") && line.contains("LUFS") {
            loudness = after(line, "I:");
        }
    }
    let issues = judge(seconds, &cuts, &freezes, &blacks, loudness);
    Report {
        seconds,
        cuts,
        loudness,
        issues,
    }
}

/// Turns what was measured into problems.
///
/// # Complexity
/// O(c) for c cuts.
fn judge(
    seconds: f64,
    cuts: &[f64],
    freezes: &[(f64, f64)],
    blacks: &[(f64, f64)],
    loudness: Option<f64>,
) -> Vec<Issue> {
    let mut issues = Vec::new();
    if blacks.iter().any(|(start, _)| *start < 0.3) {
        issues.push(Issue {
            code: "empty-start",
            message: "the film opens on black".to_owned(),
            fix: "the first frame is the thumbnail and the hook: start on the first scene",
        });
    }
    for (start, length) in blacks.iter().filter(|(start, _)| *start >= 0.3) {
        issues.push(Issue {
            code: "black-stretch",
            message: format!("black for {length:.1} s from {start:.1} s"),
            fix: "a scene probably failed to draw: draw it again",
        });
    }
    for (start, length) in freezes {
        issues.push(Issue {
            code: "still",
            message: format!("the picture does not move for {length:.1} s from {start:.1} s"),
            fix: "give that scene more motion, or draw it again with a stronger verb",
        });
    }
    let shots = cuts.len() + 1;
    if seconds > 6.0 && seconds / shots as f64 > 3.0 {
        issues.push(Issue {
            code: "slow-cuts",
            message: format!("{:.1} s a shot on average", seconds / shots as f64),
            fix: "short films hold attention with a cut every 2 s or less: use more, shorter scenes",
        });
    }
    match loudness {
        Some(i) if (i - TARGET_LUFS).abs() > 3.0 => issues.push(Issue {
            code: "loudness",
            message: format!("{i:.1} LUFS, the target is {TARGET_LUFS:.0}"),
            fix: "level the sound: the music or voice is too loud or too quiet",
        }),
        None if seconds > 0.0 => issues.push(Issue {
            code: "no-sound",
            message: "the film has no sound".to_owned(),
            fix: "add a voice or a beat on the Video step",
        }),
        _ => {}
    }
    issues
}

/// The `ffmpeg` arguments that draw a contact sheet of about twelve moments of a film.
///
/// # Complexity
/// O(1).
pub fn sheet_args(video: &std::path::Path, seconds: f64, out: &std::path::Path) -> Vec<String> {
    let step = (seconds / 12.0).max(0.25);
    let filter = format!("fps=1/{step:.3},scale=-2:320,tile=6x2");
    let mut args: Vec<String> = ["-v", "error", "-y", "-i"].map(str::to_owned).to_vec();
    args.push(video.display().to_string());
    args.extend(["-vf".to_owned(), filter]);
    args.extend(["-frames:v", "1"].map(str::to_owned));
    args.push(out.display().to_string());
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPORT: &str = "  Duration: 00:00:15.04, start: 0.000000, bitrate: 900 kb/s\n\
[blackdetect @ 0x1] black_start:0 black_end:0.6 black_duration:0.6\n\
[freezedetect @ 0x2] lavfi.freezedetect.freeze_start: 4.5\n\
[freezedetect @ 0x2] lavfi.freezedetect.freeze_duration: 2.9\n\
[Parsed_showinfo_3 @ 0x3] n:   0 pts:  47 pts_time:1.96 duration: 1\n\
[Parsed_showinfo_3 @ 0x3] n:   1 pts:  94 pts_time:3.92 duration: 1\n\
  Integrated loudness:\n    I:         -23.4 LUFS\n    Threshold: -33.4 LUFS\n";

    #[test]
    fn a_report_names_the_dead_stretch_the_black_start_and_the_quiet_sound() {
        let report = read(REPORT);
        assert_eq!(report.seconds, 15.04);
        assert_eq!(report.cuts, vec![1.96, 3.92]);
        assert_eq!(report.loudness, Some(-23.4));
        let codes: Vec<_> = report.issues.iter().map(|i| i.code).collect();
        assert_eq!(codes, ["empty-start", "still", "slow-cuts", "loudness"]);
    }

    #[test]
    fn a_fast_loud_film_that_opens_on_a_picture_has_nothing_to_mend() {
        let cuts: String = (1..8)
            .map(|n| format!("[Parsed_showinfo_3 @ 0x3] pts_time:{}.0\n", n * 2))
            .collect();
        let text = format!("  Duration: 00:00:15.00, start: 0\n{cuts}    I:         -16.4 LUFS\n");
        assert_eq!(read(&text).issues, vec![]);
    }

    #[test]
    fn cuts_between_pictures_of_one_look_are_found_at_a_low_threshold() {
        // Measured on two cartoon films: 0.3 found none of their cuts, 0.12 found every one.
        let args = inspect_args(std::path::Path::new("a.mp4")).join(" ");
        assert!(args.contains("gt(scene,0.12)"), "{args}");
    }

    #[test]
    fn a_film_without_sound_is_said_to_have_none() {
        let text = "  Duration: 00:00:04.00, start: 0\n";
        assert_eq!(read(text).issues[0].code, "no-sound");
    }

    #[test]
    fn the_contact_sheet_takes_about_twelve_moments() {
        let args = sheet_args(
            std::path::Path::new("a.mp4"),
            24.0,
            std::path::Path::new("s.png"),
        );
        assert!(args.contains(&"fps=1/2.000,scale=-2:320,tile=6x2".to_owned()));
        assert_eq!(args.last().map(String::as_str), Some("s.png"));
    }

    #[test]
    fn a_known_shot_count_replaces_the_guess_from_the_picture() {
        let report = read(REPORT);
        assert!(report.issues.iter().any(|i| i.code == "slow-cuts"));
        let fast = with_shots(report.clone(), 6);
        assert!(
            !fast.issues.iter().any(|i| i.code == "slow-cuts"),
            "2.5 s a scene is fast"
        );
        let slow = with_shots(report, 2);
        let found = slow.issues.iter().find(|i| i.code == "slow-cuts").unwrap();
        assert_eq!(found.message, "7.5 s a scene on average");
    }
}
