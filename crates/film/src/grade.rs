//! Colour grading of a finished picture, as data. The 3D picture is graded in the cut, not in
//! Blender, so a grade can be tried again in seconds on frames that are already rendered: an
//! agent that can see looks at one frame of every shot, says what is wrong with the colour and
//! gives new numbers, and the numbers are tried on the same frames until it finds nothing
//! wrong. Whatever the numbers cannot mend (a flat grey sky) is reported as a fix for the
//! scene, never faked.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

/// How a picture is graded. A neutral grade changes nothing.
#[derive(Debug, Clone, PartialEq)]
pub struct Grade {
    /// Contrast: 1 is unchanged.
    pub contrast: f64,
    /// Brightness added after contrast: 0 is unchanged.
    pub brightness: f64,
    /// Colour strength: 1 is unchanged, 0 is grey.
    pub saturation: f64,
    /// Gamma: above 1 lifts the mid tones.
    pub gamma: f64,
    /// Warmth: above 0 warms (red up, blue down), below 0 cools.
    pub warmth: f64,
    /// A tint added to the shadows, red green blue.
    pub shadows: [f64; 3],
    /// A tint added to the highlights, red green blue.
    pub highlights: [f64; 3],
}

impl Default for Grade {
    /// The neutral grade.
    ///
    /// # Complexity
    /// O(1).
    fn default() -> Self {
        Self {
            contrast: 1.0,
            brightness: 0.0,
            saturation: 1.0,
            gamma: 1.0,
            warmth: 0.0,
            shadows: [0.0; 3],
            highlights: [0.0; 3],
        }
    }
}

/// A number of `v` between `low` and `high`, or `usual` when it is missing or not a number.
///
/// # Complexity
/// O(1).
fn within(v: Option<&Value>, (low, high): (f64, f64), usual: f64) -> f64 {
    v.and_then(Value::as_f64)
        .filter(|n| n.is_finite())
        .map_or(usual, |n| n.clamp(low, high))
}

/// Three numbers of `v` between -0.3 and 0.3.
///
/// # Complexity
/// O(1).
fn tint(v: Option<&Value>) -> [f64; 3] {
    let part = |i: usize| within(v.and_then(|t| t.get(i)), (-0.3, 0.3), 0.0);
    [part(0), part(1), part(2)]
}

/// The grade an agent answered, every number held inside what a natural picture can bear so a
/// wild answer cannot wreck the film.
///
/// # Complexity
/// O(1).
pub fn clean_grade(v: &Value) -> Grade {
    Grade {
        contrast: within(v.get("contrast"), (0.7, 1.5), 1.0),
        brightness: within(v.get("brightness"), (-0.15, 0.15), 0.0),
        saturation: within(v.get("saturation"), (0.5, 1.6), 1.0),
        gamma: within(v.get("gamma"), (0.7, 1.4), 1.0),
        warmth: within(v.get("warmth"), (-0.4, 0.4), 0.0),
        shadows: tint(v.get("shadows")),
        highlights: tint(v.get("highlights")),
    }
}

/// The grade as JSON, as it is kept in `grade.json`.
///
/// # Complexity
/// O(1).
pub fn to_json(g: &Grade) -> Value {
    json!({"contrast": g.contrast, "brightness": g.brightness, "saturation": g.saturation,
        "gamma": g.gamma, "warmth": g.warmth, "shadows": g.shadows, "highlights": g.highlights})
}

/// The ffmpeg filter that applies the grade; empty when the grade is neutral.
///
/// # Complexity
/// O(1).
pub fn filter(g: &Grade) -> String {
    if *g == Grade::default() {
        return String::new();
    }
    let w = g.warmth;
    let (s, h) = (g.shadows, g.highlights);
    let clamp = |v: f64| v.clamp(-1.0, 1.0);
    format!(
        "eq=contrast={:.3}:brightness={:.3}:saturation={:.3}:gamma={:.3},\
         colorbalance=rs={:.3}:gs={:.3}:bs={:.3}:rm={:.3}:bm={:.3}:rh={:.3}:gh={:.3}:bh={:.3}",
        g.contrast,
        g.brightness,
        g.saturation,
        g.gamma,
        clamp(s[0]),
        clamp(s[1]),
        clamp(s[2]),
        clamp(w * 0.4),
        clamp(-w * 0.4),
        clamp(h[0] + w * 0.2),
        clamp(h[1]),
        clamp(h[2] - w * 0.2),
    )
}

/// The words that tell the agent what a good grade is and what to answer.
pub const GRADE_SKILL: &str = "You are the colourist of a short vertical film made of 3D \
shots. You are given a contact sheet: one frame of every shot, in order, left to right, with \
the grade now applied, and numbers measured from the same frames. Judge the colour as a \
colourist would: one consistent look across the shots; a clean daylight feel that suits the \
light named; skies that read as sky (blue or warm, never flat grey); no muddy brown or green \
cast over the whole picture; white walls near white; enough contrast to read shapes; skin \
and signs not oversaturated; no shot much darker or brighter than its neighbours. List what \
is wrong in `problems`. Give the whole grade you want next in `grade` (absolute numbers, not \
changes): contrast 0.7 to 1.5 (1 unchanged), brightness -0.15 to 0.15 (0 unchanged), \
saturation 0.5 to 1.6 (1 unchanged), gamma 0.7 to 1.4 (1 unchanged), warmth -0.4 to 0.4 \
(above 0 warms), shadows and highlights as [red, green, blue] tints from -0.3 to 0.3. \
Make small steps, never more than a third of the range at once. Set `good` to true only when \
you list no problem that a grade could mend. What a grade cannot mend (a flat sky, boxy \
buildings, a missing object) goes in `scene_fixes`, not in `problems`.";

/// The JSON schema of the colourist's answer.
///
/// # Complexity
/// O(1).
pub fn review_schema() -> Value {
    let number = json!({"type": "number"});
    let tint = json!({"type": "array", "items": {"type": "number"}});
    json!({"type": "object", "additionalProperties": false,
        "required": ["good", "problems", "scene_fixes", "grade"],
        "properties": {
            "good": {"type": "boolean"},
            "problems": {"type": "array", "items": {"type": "string"}},
            "scene_fixes": {"type": "array", "items": {"type": "string"}},
            "grade": {"type": "object", "additionalProperties": false,
                "required": ["contrast", "brightness", "saturation", "gamma", "warmth", "shadows", "highlights"],
                "properties": {"contrast": number, "brightness": number, "saturation": number,
                    "gamma": number, "warmth": number, "shadows": tint, "highlights": tint}}}})
}

/// The middle frame of every shot rendered under `out/frames`, in the order of `ids`.
///
/// # Complexity
/// O(s log f) for s shots of f frames.
pub fn middle_frames(out: &Path, ids: &[String]) -> Vec<PathBuf> {
    ids.iter()
        .filter_map(|id| {
            let mut frames: Vec<PathBuf> = std::fs::read_dir(out.join("frames").join(id))
                .ok()?
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|e| e == "png"))
                .collect();
            frames.sort();
            frames.get(frames.len() / 2).cloned()
        })
        .collect()
}

/// The mean luma and mean red, green and blue (0 to 1) of a picture.
///
/// # Complexity
/// O(p) for p pixels.
pub fn means(file: &Path) -> Option<[f64; 4]> {
    let image = image::open(file).ok()?.to_rgb8();
    let count = f64::from(image.width()) * f64::from(image.height());
    if count == 0.0 {
        return None;
    }
    let mut sum = [0.0f64; 3];
    for pixel in image.pixels() {
        for (total, value) in sum.iter_mut().zip(pixel.0) {
            *total += f64::from(value);
        }
    }
    let [r, g, b] = sum.map(|s| s / count / 255.0);
    Some([0.2126 * r + 0.7152 * g + 0.0722 * b, r, g, b])
}

/// One line per shot of what the frames measure, for the agent to read beside the picture.
///
/// # Complexity
/// O(s * p) for s frames of p pixels.
pub fn measured(frames: &[PathBuf]) -> String {
    frames
        .iter()
        .enumerate()
        .filter_map(|(i, f)| {
            let [y, r, g, b] = means(f)?;
            Some(format!(
                "shot {}: brightness {y:.2}, red {r:.2}, green {g:.2}, blue {b:.2}",
                i + 1
            ))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Grades `frames` and puts them side by side in one picture, each scaled to 270 x 480.
///
/// # Complexity
/// O(s * p) for s frames of p pixels, through ffmpeg.
pub fn sheet(frames: &[PathBuf], grade: &Grade, out: &Path) -> Result<(), String> {
    if frames.is_empty() {
        return Err("no rendered frames to grade: render first".to_owned());
    }
    let mut command = Command::new("ffmpeg");
    command.args(["-v", "error", "-y"]);
    for frame in frames {
        command.arg("-i").arg(frame);
    }
    let graded = filter(grade);
    let each: Vec<String> = (0..frames.len())
        .map(|i| {
            let step = if graded.is_empty() {
                String::new()
            } else {
                format!("{graded},")
            };
            format!("[{i}:v]{step}scale=270:480[v{i}]")
        })
        .collect();
    let row: String = (0..frames.len()).map(|i| format!("[v{i}]")).collect();
    let graph = format!("{};{row}hstack=inputs={}", each.join(";"), frames.len());
    let done = command
        .args(["-filter_complex", &graph, "-frames:v", "1"])
        .arg(out)
        .output()
        .map_err(|e| format!("ffmpeg: {e}"))?;
    done.status
        .success()
        .then_some(())
        .ok_or_else(|| "ffmpeg could not make the contact sheet".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_neutral_grade_adds_nothing_and_a_wild_one_is_held_in_range() {
        assert_eq!(filter(&Grade::default()), "");
        assert_eq!(clean_grade(&json!({})), Grade::default());
        let wild = clean_grade(&json!({"contrast": 9, "brightness": -5, "saturation": 0,
            "gamma": "x", "warmth": 3, "shadows": [1, -1, 0.1], "highlights": [0.1]}));
        assert_eq!(
            (
                wild.contrast,
                wild.brightness,
                wild.saturation,
                wild.gamma,
                wild.warmth
            ),
            (1.5, -0.15, 0.5, 1.0, 0.4)
        );
        assert_eq!(wild.shadows, [0.3, -0.3, 0.1]);
        assert_eq!(wild.highlights, [0.1, 0.0, 0.0]);
    }

    #[test]
    fn warmth_moves_red_up_and_blue_down_in_the_filter() {
        let warm = filter(&Grade {
            warmth: 0.2,
            ..Grade::default()
        });
        assert!(
            warm.contains("rm=0.080") && warm.contains("bm=-0.080"),
            "{warm}"
        );
        assert!(warm.starts_with("eq=contrast=1.000"));
        let cool = filter(&Grade {
            warmth: -0.2,
            ..Grade::default()
        });
        assert!(
            cool.contains("rm=-0.080") && cool.contains("bm=0.080"),
            "{cool}"
        );
    }

    #[test]
    fn the_review_names_every_number_of_a_grade() {
        let schema = review_schema();
        let needed = schema
            .pointer("/properties/grade/required")
            .and_then(Value::as_array);
        assert_eq!(needed.map(Vec::len), Some(7));
        assert_eq!(to_json(&Grade::default())["gamma"], json!(1.0));
    }

    #[test]
    fn the_middle_frame_of_each_shot_is_taken_and_a_missing_shot_is_skipped() {
        let out = std::env::temp_dir().join(format!("sanggar_grade_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&out);
        for n in 1..=5 {
            let dir = out.join("frames/a");
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(dir.join(format!("f_{n:04}.png")), "x");
        }
        let got = middle_frames(&out, &["a".to_owned(), "gone".to_owned()]);
        assert_eq!(got.len(), 1);
        assert!(got.first().is_some_and(|p| p.ends_with("f_0003.png")));
    }
}
