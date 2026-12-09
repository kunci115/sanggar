//! Explainer videos drawn from code: what each template needs, when each line is shown and
//! how a moment of the film looks as an SVG.

use std::fmt::Write;

/// How many lines and labels a template takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Needs {
    /// Fewest lines.
    pub fewest: usize,
    /// Most lines.
    pub most: usize,
    /// Labels drawn inside the picture.
    pub labels: usize,
}

/// What is drawn.
#[derive(Debug, Clone, Copy)]
pub struct Piece<'a> {
    /// `weight`, `number` or `stage`.
    pub template: &'a str,
    /// What is said, one line for each beat.
    pub lines: &'a [String],
    /// The words inside the picture.
    pub labels: &'a [String],
    /// For each line, when parts of it were heard: the second and the share of its letters
    /// spoken before then. Empty where nothing was heard, and the timing is then estimated.
    pub marks: &'a [Vec<(f64, f64)>],
    /// For `stage`, a few words shown over each line's scene; may be blank.
    pub signs: &'a [String],
}

/// The ready-made 3D scenes of the `stage` template, one of which each line takes.
pub const SCENES: [&str; 12] = [
    "walk", "doubt", "reveal", "map", "river", "survey", "scan", "drill", "pump", "model",
    "balance", "dig",
];

/// How long before it is said a line's words, and its scene, appear.
pub const EARLY: f64 = 0.05;

/// Quiet before the first line, between two lines and after the last, in seconds.
const LEAD: f64 = 0.2;
const BREATH: f64 = 0.35;
const TAIL: f64 = 0.8;

/// The frame is drawn on 720 by 1280.
const GROUND: f64 = 1000.0;
/// The fonts everything is written in; others fill in for scripts these lack.
pub const FONTS: &str = "Arial Rounded MT Bold, Arial, sans-serif";
const BG: &str = "#120f0e";
const INK: &str = "#f2ece0";
const DIM: &str = "#58504c";
const GREEN: &str = "#28aa6e";
const AMBER: &str = "#facc46";

/// What a template needs; `None` for a name that is no template.
///
/// # Complexity
/// O(1).
pub fn needs(template: &str) -> Option<Needs> {
    let of = |fewest, most, labels| Needs {
        fewest,
        most,
        labels,
    };
    match template {
        "weight" => Some(of(6, 6, 5)),
        "number" => Some(of(2, 8, 1)),
        // Its labels are the scenes, one a line, so there is no fixed number of them.
        "stage" => Some(of(2, 12, 0)),
        _ => None,
    }
}

/// When each line starts and ends if nobody speaks it.
///
/// # Complexity
/// O(n) in the length of the lines.
pub fn estimate_times(lines: &[String]) -> Vec<(f64, f64)> {
    let mut at = LEAD;
    lines
        .iter()
        .map(|line| {
            let start = at;
            // About fourteen characters are read in a second.
            let end = start + (line.chars().count() as f64 / 14.0).max(1.2);
            at = end + BREATH;
            (start, end)
        })
        .collect()
}

/// How long the film of these times lasts.
///
/// # Complexity
/// O(n) lines.
pub fn length(times: &[(f64, f64)]) -> f64 {
    times
        .iter()
        .fold(0.0, |last, &(_, end)| f64::max(last, end))
        + TAIL
}

/// Whether a clause ends after this character.
///
/// # Complexity
/// O(1).
fn stops(c: char) -> bool {
    ".?!,;:。？！，、；：…؟،".contains(c)
}

/// A line cut into the groups shown one at a time: at most three words, or eight characters
/// of writing that has no spaces; a group never crosses punctuation.
///
/// # Complexity
/// O(n) in the length of the line.
pub fn chunks(line: &str) -> Vec<String> {
    let mut groups = Vec::new();
    for clause in line.split_inclusive(stops) {
        let words: Vec<&str> = clause.split_whitespace().collect();
        let count = words.len().div_ceil(3);
        let mut rest = words.as_slice();
        // Groups of one clause are kept even, so no word is left alone.
        for group in 0..count {
            let take = rest.len().div_ceil(count - group);
            let (now, after) = rest.split_at(take.min(rest.len()));
            rest = after;
            let joined = now.join(" ");
            if joined.chars().all(char::is_whitespace) {
                continue;
            }
            if joined.chars().count() > 12 && !joined.contains(' ') && !joined.is_ascii() {
                by_length(&joined, &mut groups);
            } else {
                groups.push(joined);
            }
        }
    }
    groups
}

/// Cuts unspaced writing into even pieces of at most eight characters, leaving a closing
/// mark with its piece.
///
/// # Complexity
/// O(n) in its length.
fn by_length(text: &str, groups: &mut Vec<String>) {
    let all: Vec<char> = text.chars().collect();
    let body = all.iter().rev().skip_while(|&&c| stops(c)).count();
    let each = body.div_ceil(body.div_ceil(8).max(1)).max(1);
    let (words, marks) = all.split_at(body);
    let mut pieces: Vec<String> = words.chunks(each).map(|c| c.iter().collect()).collect();
    if let Some(last) = pieces.last_mut() {
        last.extend(marks);
    }
    groups.append(&mut pieces);
}

/// Text safe inside an SVG.
///
/// # Complexity
/// O(n).
fn escape(text: &str) -> String {
    let mut safe = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => safe.push_str("&amp;"),
            '<' => safe.push_str("&lt;"),
            '>' => safe.push_str("&gt;"),
            '"' => safe.push_str("&quot;"),
            // Control characters are not allowed in XML at all.
            c if c.is_control() => safe.push(' '),
            c => safe.push(c),
        }
    }
    safe
}

/// Between 0 and 1, starting and stopping gently.
///
/// # Complexity
/// O(1).
fn ease(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// An SVG being written.
struct Canvas<'a> {
    out: String,
    measure: &'a mut dyn FnMut(&str, f64) -> f64,
}

impl Canvas<'_> {
    /// Adds one element.
    ///
    /// # Complexity
    /// O(n) in its length, amortised.
    fn add(&mut self, element: std::fmt::Arguments<'_>) {
        // Writing to a String cannot fail.
        let _ = self.out.write_fmt(element);
    }

    /// A disc.
    ///
    /// # Complexity
    /// O(1) amortised.
    fn disc(&mut self, x: f64, y: f64, r: f64, fill: &str) {
        self.add(format_args!(
            r#"<circle cx="{x:.1}" cy="{y:.1}" r="{r:.1}" fill="{fill}"/>"#
        ));
    }

    /// A rectangle with round corners.
    ///
    /// # Complexity
    /// O(1) amortised.
    fn slab(&mut self, (x, y, w, h): (f64, f64, f64, f64), round: f64, fill: &str) {
        self.add(format_args!(
            r#"<rect x="{x:.1}" y="{y:.1}" width="{w:.1}" height="{h:.1}" rx="{round:.1}" fill="{fill}"/>"#
        ));
    }

    /// A stroked path.
    ///
    /// # Complexity
    /// O(n) in the length of the path.
    fn stroke(&mut self, d: std::fmt::Arguments<'_>, colour: &str, width: f64) {
        self.add(format_args!(
            r#"<path d="{d}" stroke="{colour}" stroke-width="{width:.1}" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#
        ));
    }

    /// Words centred on a point, shrunk if they would be wider than `room`.
    ///
    /// # Complexity
    /// O(n) in their length.
    fn words(&mut self, text: &str, (x, y): (f64, f64), size: f64, room: f64, fill: &str) {
        let wide = (self.measure)(text, size);
        let size = if wide > room {
            size * room / wide
        } else {
            size
        };
        let safe = escape(text);
        self.add(format_args!(
            r#"<text x="{x:.1}" y="{y:.1}" font-size="{size:.1}" fill="{fill}" text-anchor="middle" dominant-baseline="central">{safe}</text>"#
        ));
    }

    /// A few words on white at the top, if there are any.
    ///
    /// # Complexity
    /// O(n) in their length.
    fn sign(&mut self, words: &str) {
        if words.trim().is_empty() {
            return;
        }
        let half = (self.measure)(words, 40.0).min(620.0) / 2.0;
        self.add(format_args!(
            r##"<rect x="{:.1}" y="108" width="{:.1}" height="68" rx="20" fill="#ffffff"/>"##,
            360.0 - half - 24.0,
            half * 2.0 + 48.0
        ));
        self.words(words, (360.0, 142.0), 40.0, 620.0, "#1e2026");
    }

    /// The group of `line` that belongs to this moment, on green, in one or two rows.
    /// `said` is the share of the line's letters spoken before this moment.
    ///
    /// # Complexity
    /// O(n) in the length of the line.
    fn caption(&mut self, line: &str, said: f64) {
        let groups = chunks(line);
        let letters = |g: &String| g.chars().filter(|c| !c.is_whitespace()).count();
        let total: usize = groups.iter().map(letters).sum();
        // Half a letter of slack, so a group begins on its own first word.
        let reached = said * total as f64 + 0.5;
        let mut before = 0;
        let now = groups
            .iter()
            .take_while(|group| {
                let begins = before as f64 <= reached;
                before += letters(group);
                begins
            })
            .last();
        let Some(group) = now.or_else(|| groups.first()) else {
            return;
        };
        let mut rows = vec![group.clone()];
        if (self.measure)(group, 66.0) > 620.0 {
            let words: Vec<&str> = group.split(' ').collect();
            if words.len() > 1 {
                let (a, b) = words.split_at(words.len().div_ceil(2));
                rows = vec![a.join(" "), b.join(" ")];
            }
        }
        for (row, text) in rows.iter().enumerate() {
            let y = 270.0 + row as f64 * 96.0;
            let half = (self.measure)(text, 66.0).min(620.0) / 2.0;
            self.slab(
                (338.0 - half, y - 46.0, half * 2.0 + 44.0, 92.0),
                20.0,
                GREEN,
            );
            self.words(text, (360.0, y), 66.0, 620.0, "#ffffff");
        }
    }

    /// A round figure standing on `ground`; `lean` squashes it, `walk` swings its legs.
    /// Returns the top of its head.
    ///
    /// # Complexity
    /// O(1).
    fn person(
        &mut self,
        (x, ground): (f64, f64),
        k: f64,
        colour: &str,
        lean: f64,
        walk: Option<f64>,
    ) -> f64 {
        let hip = ground - 90.0 * k + 24.0 * k * lean;
        let neck = hip - 120.0 * k + 30.0 * k * lean;
        let head = neck - 48.0 * k;
        for (side, shift) in [(-1.0, 0.0), (1.0, std::f64::consts::PI)] {
            let swing = walk.map_or(0.0, |phase| (phase + shift).sin());
            let foot = x + side * 28.0 * k + swing * 46.0 * k;
            let down = ground - swing.max(0.0) * 22.0 * k;
            let knee = x + side * (22.0 + 30.0 * lean) * k + swing * 24.0 * k;
            let (from, bend) = (x + side * 18.0 * k, f64::midpoint(hip, ground));
            self.stroke(
                format_args!("M{from:.1} {hip:.1} L{knee:.1} {bend:.1} L{foot:.1} {down:.1}"),
                colour,
                24.0 * k,
            );
        }
        self.slab(
            (x - 38.0 * k, neck, 76.0 * k, hip + 10.0 * k - neck),
            36.0 * k,
            colour,
        );
        self.disc(x, head, 50.0 * k, colour);
        for side in [-1.0, 1.0] {
            let eye = x + side * 17.0 * k;
            self.disc(eye, head - 5.0 * k, 6.5 * k, BG);
        }
        // The mouth turns down under a load.
        let (mouth, curve) = if lean > 0.3 {
            (head + 28.0 * k, head + 14.0 * k)
        } else {
            (head + 18.0 * k, head + 32.0 * k)
        };
        let (left, right) = (x - 16.0 * k, x + 16.0 * k);
        self.stroke(
            format_args!("M{left:.1} {mouth:.1} Q{x:.1} {curve:.1} {right:.1} {mouth:.1}"),
            BG,
            5.0 * k,
        );
        head - 50.0 * k
    }

    /// A floor whose marks slide by as `scroll` grows.
    ///
    /// # Complexity
    /// O(1).
    fn floor(&mut self, scroll: f64) {
        self.slab((0.0, GROUND + 12.0, 720.0, 4.0), 0.0, DIM);
        for mark in 0..8 {
            let x = (f64::from(mark) * 130.0 - scroll).rem_euclid(1040.0) - 130.0;
            self.slab((x, GROUND + 50.0, 60.0, 6.0), 3.0, DIM);
        }
    }

    /// A light that grows from nothing.
    ///
    /// # Complexity
    /// O(1).
    fn light(&mut self, (x, y): (f64, f64), strength: f64) {
        if strength <= 0.0 {
            return;
        }
        for ring in (1..=6).rev() {
            let radius = 60.0 + f64::from(ring) * 34.0;
            let shade = strength * f64::from(7 - ring) / 12.0;
            self.add(format_args!(
                r#"<circle cx="{x:.1}" cy="{y:.1}" r="{radius:.1}" fill="{AMBER}" fill-opacity="{shade:.3}"/>"#
            ));
        }
    }

    /// Three things pile up on one figure while another stands high; it lets them go and
    /// walks its own way.
    ///
    /// # Complexity
    /// O(s) in the size of the labels.
    fn weight(&mut self, labels: &[String], times: &[(f64, f64)], t: f64) {
        let beat = |n: usize| times.get(n).copied().unwrap_or((0.0, 0.0));
        let (second, third, fourth, fifth) = (beat(1), beat(2).0, beat(3).0, beat(4).0);
        let label = |n: usize| labels.get(n).map_or("", String::as_str);
        let walked = (t - fifth).max(0.0);
        let scroll = walked * 190.0;
        let drops = [0.0, 0.34, 0.66].map(|share| second.0 + (second.1 - second.0) * share);
        let landed: f64 = drops.iter().map(|at| ease((t - at) / 0.35)).sum();
        let free = ease((t - fourth) / 0.35);
        let heavy = landed / 3.0 * (0.75 + 0.25 * ease((t - third) / 0.8)) * (1.0 - free);
        let shaking = t >= third && t < fourth;
        let shake = if shaking {
            (t * 42.0).sin() * 7.0 * heavy
        } else {
            0.0
        };

        self.light((640.0, GROUND - 210.0), ease(walked / 3.0) * 1.6);
        self.floor(scroll);

        let friend = 560.0 - scroll * 1.1;
        if friend > -150.0 {
            for step in 0..4 {
                let (inset, y) = (f64::from(step) * 6.0, GROUND - f64::from(step) * 72.0);
                self.slab(
                    (friend - 72.0 + inset, y - 66.0, 144.0 - inset * 2.0, 66.0),
                    12.0,
                    "#342e2c",
                );
            }
            let bob = (t * 2.4).sin() * 4.0;
            self.person((friend, GROUND - 288.0 + bob), 0.85, DIM, 0.0, None);
            self.words(label(4), (friend, GROUND + 92.0), 38.0, 260.0, DIM);
        }

        let mine = 200.0 + 90.0 * ease(walked / 1.2);
        let walking = walked > 0.0;
        // Standing still it breathes, so the picture never freezes.
        let bob = if walking {
            (t * 9.0).sin().abs() * 10.0
        } else {
            (t * 3.0).sin() * 3.0
        };
        let top = self.person(
            (mine + shake, GROUND - bob),
            1.25 - 0.1 * heavy,
            INK,
            heavy,
            walking.then_some(t * 9.0),
        );
        if !walking {
            self.words(label(3), (mine, GROUND + 92.0), 38.0, 260.0, INK);
        }

        for (n, &at) in drops.iter().enumerate() {
            if t < at {
                continue;
            }
            let order = n as f64;
            let fall = ((t - at) / 0.35).clamp(0.0, 1.0);
            let rest = top - 56.0 - order * 100.0;
            let mut x = mine + shake * (1.0 + order * 0.6);
            let mut y = -80.0 + (rest + 80.0) * fall * fall;
            let mut turn = (order * 2.1).sin() * -4.0 * heavy;
            if t >= fourth {
                let gone = t - fourth;
                let side = if n == 0 { -1.0 } else { 1.0 };
                x += side * (260.0 + 90.0 * order) * gone - scroll;
                y = (y - 420.0 * gone + 1300.0 * gone * gone).min(GROUND - 40.0);
                turn = side * 260.0 * gone;
            }
            if !(-200.0..920.0).contains(&x) {
                continue;
            }
            self.add(format_args!(
                r##"<g transform="translate({x:.1} {y:.1}) rotate({turn:.1})"><rect x="-148" y="-48" width="296" height="96" rx="18" fill="#3a3432" stroke="{GREEN}" stroke-width="4"/>"##
            ));
            self.words(label(n), (0.0, 0.0), 36.0, 270.0, INK);
            self.add(format_args!("</g>"));
        }
    }

    /// One number large, filling a ring if it is a share, with coins drifting up.
    ///
    /// # Complexity
    /// O(n) in the length of the label.
    fn number(&mut self, label: &str, t: f64, end: f64) {
        for coin in 0..14 {
            let seed = f64::from(coin);
            let x = 40.0 + (seed * 197.0).rem_euclid(640.0);
            let y = 1280.0 - (t * (46.0 + seed * 7.0) + seed * 331.0).rem_euclid(1360.0);
            self.disc(x, y, 10.0 + seed.rem_euclid(4.0) * 5.0, "#2a2321");
        }
        let arrive = ease(t / 0.7);
        let middle = (360.0, 760.0);
        self.add(format_args!(
            r##"<circle cx="360" cy="760" r="250" fill="none" stroke="#342e2c" stroke-width="34"/>"##
        ));
        let share = label
            .strip_suffix('%')
            .and_then(|n| n.trim().replace(',', ".").parse::<f64>().ok())
            .map_or(100.0, |n| n.clamp(0.0, 100.0));
        let round = std::f64::consts::TAU * 250.0;
        let filled = round * share / 100.0 * ease(t / 2.0);
        self.add(format_args!(
            r#"<circle cx="360" cy="760" r="250" fill="none" stroke="{GREEN}" stroke-width="34" stroke-linecap="round" stroke-dasharray="{filled:.1} {round:.1}" transform="rotate(-90 360 760)"/>"#
        ));
        let breathe = 1.0 + (t * 2.2).sin() * 0.025;
        self.words(
            label,
            middle,
            150.0 * (0.4 + 0.6 * arrive) * breathe,
            430.0,
            AMBER,
        );
        // A line along the bottom shows how much is left.
        let done = (t / end.max(0.1)).clamp(0.0, 1.0);
        self.slab((60.0, 1130.0, 600.0, 10.0), 5.0, "#342e2c");
        self.slab((60.0, 1130.0, 600.0 * done, 10.0), 5.0, INK);
    }
}

/// The film at second `t`, 720 by 1280. `measure` gives the width of words at a size.
///
/// # Complexity
/// O(s) in the size of the piece.
pub fn frame(
    piece: Piece<'_>,
    times: &[(f64, f64)],
    t: f64,
    measure: &mut dyn FnMut(&str, f64) -> f64,
) -> String {
    let mut canvas = Canvas {
        out: String::with_capacity(8 * 1024),
        measure,
    };
    canvas.add(format_args!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="720" height="1280" viewBox="0 0 720 1280" font-family="{FONTS}" font-weight="bold">"#
    ));
    // A stage is painted over a rendered picture, so it gets no background of its own.
    if piece.template != "stage" {
        canvas.add(format_args!(
            r#"<rect width="720" height="1280" fill="{BG}"/>"#
        ));
        if piece.template == "number" {
            let label = piece.labels.first().map_or("", String::as_str);
            canvas.number(label, t, length(times));
        } else {
            canvas.weight(piece.labels, times, t);
        }
    }
    let spoken = times
        .iter()
        .zip(piece.lines)
        .enumerate()
        .rev()
        .find(|(_, ((start, _), _))| t >= start - EARLY);
    if let Some((n, (&(start, end), line))) = spoken {
        let heard = piece.marks.get(n).filter(|marks| !marks.is_empty());
        let said = match heard {
            Some(marks) => marks
                .iter()
                .take_while(|(second, _)| *second <= t)
                .last()
                .map_or(0.0, |&(_, share)| share),
            None => (t - start) / (end - start).max(0.01),
        };
        if piece.template == "stage" {
            canvas.sign(piece.signs.get(n).map_or("", String::as_str));
        }
        canvas.caption(line, said);
    }
    canvas.add(format_args!("</svg>"));
    canvas.out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(all: &[&str]) -> Vec<String> {
        all.iter().map(|w| (*w).to_owned()).collect()
    }

    fn draw(piece: Piece<'_>, times: &[(f64, f64)], t: f64) -> String {
        frame(piece, times, t, &mut |text, size| {
            text.chars().count() as f64 * size * 0.55
        })
    }

    #[test]
    fn each_template_says_what_it_needs() {
        let weight = Needs {
            fewest: 6,
            most: 6,
            labels: 5,
        };
        assert_eq!(needs("weight"), Some(weight));
        let number = Needs {
            fewest: 2,
            most: 8,
            labels: 1,
        };
        assert_eq!(needs("number"), Some(number));
        assert_eq!(needs("opera"), None);
    }

    #[test]
    fn unspoken_lines_follow_each_other_and_longer_ones_stay_longer() {
        let lines = words(&[
            "Short.",
            "A very much longer line that takes a while to read.",
        ]);
        let times = estimate_times(&lines);
        assert_eq!(times.len(), 2);
        let (first, second) = (times.first().copied(), times.last().copied());
        let (Some((a, b)), Some((c, d))) = (first, second) else {
            unreachable!("two times")
        };
        assert!(a > 0.0 && b > a && c > b && d - c > b - a);
        assert!(length(&times) > d);
    }

    #[test]
    fn captions_are_short_and_never_cross_punctuation() {
        assert_eq!(
            chunks("Beli karena temanmu punya? HP baru."),
            words(&["Beli karena", "temanmu punya?", "HP baru."])
        );
    }

    #[test]
    fn writing_without_spaces_is_cut_by_length() {
        let groups = chunks("他们的生活不是你的目标走你自己的路吧。好");
        assert!(groups.len() >= 3);
        assert!(groups.iter().all(|g| g.chars().count() <= 9), "{groups:?}");
        assert_eq!(groups.concat(), "他们的生活不是你的目标走你自己的路吧。好");
    }

    #[test]
    fn the_weight_film_shows_its_labels_as_they_fall_and_its_words_in_turn() {
        let lines = words(&["one?", "two.", "three.", "four.", "five.", "six?"]);
        let labels = words(&["PHONE", "BAG", "CAR", "ME", "THEM"]);
        let piece = Piece {
            template: "weight",
            lines: &lines,
            labels: &labels,
            marks: &[],
            signs: &[],
        };
        let times = estimate_times(&lines);
        let early = draw(piece, &times, 0.3);
        assert!(early.starts_with("<svg") && early.ends_with("</svg>"));
        assert!(early.contains(">one?<") && early.contains(">ME<") && !early.contains(">PHONE<"));
        let later = draw(piece, &times, times.get(2).map_or(0.0, |t| t.0 + 0.1));
        assert!(later.contains(">three.<") && later.contains(">PHONE<") && later.contains(">CAR<"));
    }

    #[test]
    fn captions_follow_what_was_heard() {
        let lines = words(&["alpha beta gamma delta eta zeta.", "two."]);
        let labels = words(&["1"]);
        // The first three words were rushed: the second half starts early.
        let marks = vec![vec![(0.2, 0.0), (0.5, 14.0 / 27.0)], Vec::new()];
        let piece = Piece {
            template: "number",
            lines: &lines,
            labels: &labels,
            marks: &marks,
            signs: &[],
        };
        let times = vec![(0.2, 4.2), (4.5, 5.5)];
        assert!(draw(piece, &times, 0.3).contains(">alpha beta gamma<"));
        assert!(draw(piece, &times, 0.6).contains(">delta eta zeta.<"));
        let unheard = Piece {
            marks: &[],
            ..piece
        };
        assert!(draw(unheard, &times, 0.6).contains(">alpha beta gamma<"));
    }

    #[test]
    fn a_stage_takes_one_scene_a_line() {
        let needs = needs("stage").map(|n| (n.fewest, n.most));
        assert_eq!(needs, Some((2, 12)));
        assert!(SCENES.contains(&"walk") && SCENES.contains(&"dig"));
    }

    #[test]
    fn a_stage_draws_only_words_over_the_scene() {
        let lines = words(&["one two.", "three."]);
        let labels = words(&["walk", "dig"]);
        let signs = words(&["A <B>", ""]);
        let piece = Piece {
            template: "stage",
            lines: &lines,
            labels: &labels,
            marks: &[],
            signs: &signs,
        };
        let times = estimate_times(&lines);
        let first = draw(piece, &times, 0.5);
        // No background and no figures: the 3D picture shows through.
        assert!(!first.contains(r##"fill="#120f0e""##) && !first.contains("<circle"));
        assert!(first.contains(">one two.<") && first.contains(">A &lt;B&gt;<"));
        let second = draw(piece, &times, times.get(1).map_or(0.0, |t| t.0 + 0.1));
        assert!(second.contains(">three.<") && !second.contains("&lt;B"));
    }

    #[test]
    fn the_picture_is_never_still() {
        let lines = words(&["one?", "two.", "three.", "four.", "five.", "six?"]);
        let labels = words(&["a", "b", "c", "d", "e"]);
        let piece = Piece {
            template: "weight",
            lines: &lines,
            labels: &labels,
            marks: &[],
            signs: &[],
        };
        let times = estimate_times(&lines);
        let end = length(&times);
        assert_ne!(
            draw(piece, &times, end - 0.5),
            draw(piece, &times, end - 0.1)
        );
    }

    #[test]
    fn the_number_film_shows_its_number_large() {
        let lines = words(&["Pay later this holiday.", "Many expect to pay late."]);
        let labels = words(&["38%"]);
        let piece = Piece {
            template: "number",
            lines: &lines,
            labels: &labels,
            marks: &[],
            signs: &[],
        };
        let times = estimate_times(&lines);
        let picture = draw(piece, &times, 1.5);
        assert!(picture.contains(">38%<"), "{picture}");
        assert_ne!(picture, draw(piece, &times, 1.8));
    }

    #[test]
    fn words_cannot_break_out_of_the_picture() {
        let lines = words(&["<b> & \"x\"", "two."]);
        let labels = words(&["</text><script>"]);
        let piece = Piece {
            template: "number",
            lines: &lines,
            labels: &labels,
            marks: &[],
            signs: &[],
        };
        let picture = draw(piece, &estimate_times(&lines), 0.4);
        assert!(!picture.contains("<script>") && !picture.contains("<b>"));
        assert!(picture.contains("&lt;b&gt; &amp;"));
    }
}
