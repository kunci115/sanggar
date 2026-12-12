//! Motion comics: a story told in flat vector pictures that are held while a narrator reads,
//! with one-word captions, a place card and a closing card. Everything here is text in, text
//! out (SVG), so it needs no model and is easy to test.
//!
//! The pipeline follows the shape of an "illustrated story" in other studios: the story is
//! cut into scenes, each scene is one picture and one line of narration, the camera pushes
//! slowly into the picture, and the words appear one at a time. The drawing code is our own.

use std::fmt::Write as _;

/// Width of every picture, in drawing units. The renderer scales to any size of this shape.
pub const WIDTH: f64 = 720.0;

/// Height of every picture, in drawing units.
pub const HEIGHT: f64 = 1280.0;

/// Where the ground meets the sky.
const HORIZON: f64 = 700.0;

/// Outline colour of everything drawn.
const INK: &str = "#1b1210";

/// Skin tones of the crowd, picked in turn.
const SKINS: [&str; 3] = ["#f6e3cf", "#efd3b6", "#e8c9a6"];

/// Shirt colours of the crowd, picked in turn.
const SHIRTS: [&str; 5] = ["#2f6f6a", "#6b6a3a", "#7a3b32", "#3b4f73", "#8a6a3c"];

/// The light of a scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    /// A low orange sun over warm sand.
    Dusk,
    /// Grey rain and a dark sky.
    Storm,
    /// A violet sky and a pale moon.
    Night,
}

/// What a scene shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shot {
    /// Rows of people seen from behind and above the horizon: more rows, more people.
    Crowd {
        /// How many rows stand in the picture.
        rows: u32,
    },
    /// One face filling the frame.
    Close {
        /// Whether it cries.
        tears: bool,
    },
    /// A single small figure far off on an empty plain.
    Lone {
        /// Whether it is melting into a puddle.
        melting: bool,
    },
    /// Only the land and the sky.
    Empty,
}

/// One picture and the line read over it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scene {
    /// The light.
    pub mood: Mood,
    /// What is shown.
    pub shot: Shot,
    /// What the narrator says, in the language of the story.
    pub line: String,
}

/// Colours that make a mood.
struct Palette {
    /// Sky at the top.
    top: &'static str,
    /// Sky at the horizon.
    low: &'static str,
    /// Far hills.
    hills: &'static str,
    /// Ground.
    ground: &'static str,
    /// Sun or moon, if any.
    orb: Option<&'static str>,
}

impl Mood {
    /// The colours of this mood.
    ///
    /// # Complexity
    /// O(1).
    fn palette(self) -> Palette {
        match self {
            Self::Dusk => Palette {
                top: "#8e86a8",
                low: "#e9a56b",
                hills: "#6c5a73",
                ground: "#c8873f",
                orb: Some("#f4c26b"),
            },
            Self::Storm => Palette {
                top: "#3a3a3d",
                low: "#6f6a66",
                hills: "#4a4546",
                ground: "#6b5a45",
                orb: None,
            },
            Self::Night => Palette {
                top: "#2b2650",
                low: "#6d5a8c",
                hills: "#3a3158",
                ground: "#7a5a4a",
                orb: Some("#e8e2c8"),
            },
        }
    }
}

/// A small repeatable source of numbers, so a crowd looks the same every time it is drawn.
struct Dice(u64);

impl Dice {
    /// The next number between 0 and 1.
    ///
    /// # Complexity
    /// O(1).
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as f64) / f64::from(1u32 << 31)
    }
}

/// The picture of a scene as SVG, `WIDTH` by `HEIGHT` drawing units.
///
/// # Complexity
/// O(p) in the number of people drawn, which is at most a few hundred.
pub fn scene_svg(scene: &Scene) -> String {
    let palette = scene.mood.palette();
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{HEIGHT}" viewBox="0 0 {WIDTH} {HEIGHT}">"#
    );
    sky(&mut svg, &palette);
    match scene.shot {
        Shot::Crowd { rows } => crowd(&mut svg, rows),
        Shot::Close { tears } => close(&mut svg, tears),
        Shot::Lone { melting } => lone(&mut svg, melting),
        Shot::Empty => {}
    }
    if scene.mood == Mood::Storm {
        rain(&mut svg);
    }
    svg.push_str("</svg>");
    svg
}

/// Sky, sun, hills and ground.
///
/// # Complexity
/// O(1).
fn sky(svg: &mut String, palette: &Palette) {
    let _ = write!(
        svg,
        r#"<defs><linearGradient id="s" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{}"/><stop offset="1" stop-color="{}"/></linearGradient></defs><rect width="{WIDTH}" height="{HEIGHT}" fill="url(#s)"/>"#,
        palette.top, palette.low
    );
    if let Some(orb) = palette.orb {
        let _ = write!(
            svg,
            r#"<circle cx="560" cy="170" r="48" fill="{orb}" opacity="0.95"/>"#
        );
    }
    let _ = write!(
        svg,
        r#"<polygon points="0,{h} 90,{a} 200,{b} 330,{c} 450,{a} 580,{b} 720,{c} 720,{h}" fill="{}"/><rect y="{h}" width="{WIDTH}" height="{g}" fill="{}"/>"#,
        palette.hills,
        palette.ground,
        h = HORIZON,
        a = HORIZON - 70.0,
        b = HORIZON - 45.0,
        c = HORIZON - 95.0,
        g = HEIGHT - HORIZON,
    );
}

/// One person seen from the front, feet on `base`, `height` tall.
///
/// # Complexity
/// O(1).
fn person(svg: &mut String, x: f64, base: f64, height: f64, look: usize, tears: bool) {
    let head = height * 0.17;
    let head_y = base - height + head;
    let shirt = SHIRTS.get(look % SHIRTS.len()).copied().unwrap_or(INK);
    let skin = SKINS.get(look % SKINS.len()).copied().unwrap_or(INK);
    let line = (height * 0.03).max(1.2);
    let body_w = height * 0.36;
    let _ = write!(
        svg,
        r#"<g class="p" stroke="{INK}" stroke-width="{line:.1}" stroke-linejoin="round">"#
    );
    let _ = write!(
        svg,
        r##"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" rx="{:.1}" fill="#5a4636"/><rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" rx="{:.1}" fill="{shirt}"/>"##,
        x - body_w * 0.4,
        base - height * 0.3,
        body_w * 0.8,
        height * 0.3,
        line,
        x - body_w / 2.0,
        head_y + head * 0.9,
        body_w,
        height * 0.45,
        height * 0.06,
    );
    let _ = write!(
        svg,
        r#"<circle cx="{x:.1}" cy="{head_y:.1}" r="{head:.1}" fill="{skin}"/><path d="M{:.1},{:.1} A{head:.1},{head:.1} 0 0 1 {:.1},{:.1} Z" fill="{INK}"/>"#,
        x - head,
        head_y - head * 0.1,
        x + head,
        head_y - head * 0.1,
    );
    let eye = head * 0.09;
    for side in [-1.0, 1.0] {
        let _ = write!(
            svg,
            r#"<circle cx="{:.1}" cy="{:.1}" r="{eye:.1}" fill="{INK}" stroke="none"/>"#,
            x + side * head * 0.38,
            head_y + head * 0.2,
        );
        if tears {
            let _ = write!(
                svg,
                r##"<ellipse cx="{:.1}" cy="{:.1}" rx="{:.1}" ry="{:.1}" fill="#8cc4e8" stroke="none"/>"##,
                x + side * head * 0.5,
                head_y + head * 0.5,
                eye,
                eye * 2.2,
            );
        }
    }
    svg.push_str("</g>");
}

/// Rows of people, the far ones small and the near ones large, drawn far to near.
///
/// # Complexity
/// O(r w) for r rows of at most w people.
fn crowd(svg: &mut String, rows: u32) {
    let rows = rows.clamp(1, 12);
    let mut dice = Dice(7);
    for row in 0..rows {
        let depth = f64::from(row) / f64::from(rows.max(2) - 1).max(1.0);
        let height = 60.0 + 260.0 * depth * depth;
        let base = HORIZON + 40.0 + (HEIGHT - HORIZON - 40.0) * depth.powf(1.4);
        let step = height * 0.42;
        let mut x = -step * 0.3;
        while x < WIDTH + step {
            let look = (dice.next() * 100.0) as usize;
            let jitter = (dice.next() - 0.5) * step * 0.3;
            person(svg, x + jitter, base, height, look, false);
            x += step;
        }
    }
}

/// A face filling the frame.
///
/// # Complexity
/// O(1).
fn close(svg: &mut String, tears: bool) {
    person(svg, WIDTH / 2.0, HEIGHT + 260.0, 1500.0, 0, tears);
}

/// One small figure far off, in a dark robe, maybe melting.
///
/// # Complexity
/// O(1).
fn lone(svg: &mut String, melting: bool) {
    let (x, base) = (WIDTH / 2.0, HORIZON + 120.0);
    if melting {
        let _ = write!(
            svg,
            r##"<ellipse cx="{x}" cy="{base}" rx="120" ry="22" fill="#f3e6d2" stroke="{INK}" stroke-width="3"/>"##
        );
    }
    let height = if melting { 120.0 } else { 220.0 };
    let _ = write!(
        svg,
        r##"<g stroke="{INK}" stroke-width="3" stroke-linejoin="round"><path d="M{:.1},{base:.1} L{:.1},{:.1} L{:.1},{:.1} L{:.1},{base:.1} Z" fill="#2a2326"/><circle cx="{x}" cy="{:.1}" r="{:.1}" fill="#c64a38"/></g>"##,
        x - height * 0.3,
        x - height * 0.18,
        base - height * 0.8,
        x + height * 0.18,
        base - height * 0.8,
        x + height * 0.3,
        base - height * 0.9,
        height * 0.14,
    );
}

/// Slanting rain over everything.
///
/// # Complexity
/// O(1): a fixed number of streaks.
fn rain(svg: &mut String) {
    let mut dice = Dice(11);
    svg.push_str(r##"<g stroke="#d8dde0" stroke-width="2" opacity="0.45">"##);
    for _ in 0..120 {
        let (x, y) = (dice.next() * WIDTH, dice.next() * HEIGHT);
        let _ = write!(
            svg,
            r#"<line x1="{x:.0}" y1="{y:.0}" x2="{:.0}" y2="{:.0}"/>"#,
            x - 14.0,
            y + 42.0
        );
    }
    svg.push_str("</g>");
}

/// The text with the characters XML does not allow made safe.
///
/// # Complexity
/// O(n) in the length of the text.
fn safe(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '&' => "&amp;".to_owned(),
            '<' => "&lt;".to_owned(),
            '>' => "&gt;".to_owned(),
            c if c.is_control() => " ".to_owned(),
            c => c.to_string(),
        })
        .collect()
}

/// The font size at which `letters` characters of heavy capitals fit inside the frame with a
/// margin, never above 54.
///
/// # Complexity
/// O(1).
fn caption_size(letters: usize) -> f64 {
    (WIDTH * 0.86 / (letters.max(1) as f64 * 0.72)).min(54.0)
}

/// The colour of the word being said.
pub const LIT: &str = "#c6f432";

/// A transparent caption of `words` in the middle of the frame, white with a black edge, the
/// word at `lit` in lime.
///
/// # Complexity
/// O(n) in the length of the words.
pub fn caption_svg(words: &[String], lit: usize) -> String {
    let letters: usize = words.iter().map(|w| w.chars().count() + 1).sum();
    let size = caption_size(letters);
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{HEIGHT}" viewBox="0 0 {WIDTH} {HEIGHT}"><text x="{}" y="{}" text-anchor="middle" font-family="Arial Black, Impact, Helvetica, sans-serif" font-weight="900" font-size="{size:.0}" stroke="{INK}" stroke-width="10" stroke-linejoin="round" paint-order="stroke">"#,
        WIDTH / 2.0,
        HEIGHT * 0.5
    );
    for (n, word) in words.iter().enumerate() {
        let fill = if n == lit { LIT } else { "#ffffff" };
        let space = if n == 0 { "" } else { " " };
        let _ = write!(
            svg,
            r#"<tspan fill="{fill}">{space}{}</tspan>"#,
            safe(&word.to_uppercase())
        );
    }
    svg.push_str("</text></svg>");
    svg
}

/// A small dark card in the top left corner naming a place and an episode.
///
/// # Complexity
/// O(n) in the length of the text.
pub fn place_svg(place: &str, episode: &str) -> String {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{HEIGHT}" viewBox="0 0 {WIDTH} {HEIGHT}"><rect x="28" y="40" width="440" height="96" rx="8" fill="#101214" opacity="0.88"/><text x="46" y="92" font-family="Arial Black, Impact, sans-serif" font-size="40" font-weight="900" fill="#ffffff">{}</text><text x="46" y="122" font-family="Helvetica, sans-serif" font-size="15" font-weight="700" fill="#b9b9b9">{}</text></svg>"##,
        safe(&place.to_uppercase()),
        safe(&episode.to_uppercase()),
    )
}

/// The black closing card: a question, "to be continued" and a red button for the next part.
///
/// # Complexity
/// O(n) in the length of the text.
pub fn end_svg(question: &str, next: &str) -> String {
    let mut lines = String::new();
    for (n, line) in question_lines(question).iter().enumerate() {
        let _ = write!(
            lines,
            r##"<text x="{}" y="{}" text-anchor="middle" font-family="Helvetica, sans-serif" font-size="38" font-weight="800" fill="#ffffff">{}</text>"##,
            WIDTH / 2.0,
            520.0 + 52.0 * n as f64,
            safe(line)
        );
    }
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{HEIGHT}" viewBox="0 0 {WIDTH} {HEIGHT}"><rect width="{WIDTH}" height="{HEIGHT}" fill="#000000"/>{lines}<text x="360" y="700" text-anchor="middle" font-family="Helvetica, sans-serif" font-size="20" letter-spacing="6" fill="#9a9a9a">BERSAMBUNG</text><rect x="190" y="760" width="340" height="64" rx="10" fill="#c8201c"/><text x="360" y="802" text-anchor="middle" font-family="Helvetica, sans-serif" font-size="26" font-weight="800" fill="#ffffff">{}</text></svg>"##,
        safe(&next.to_uppercase())
    )
}

/// The question cut into lines of about 18 characters.
///
/// # Complexity
/// O(n) in the length of the text.
fn question_lines(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(last) if last.chars().count() + word.chars().count() < 18 => {
                last.push(' ');
                last.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

/// When each word of a line is said, spread over `seconds` in proportion to its length, as
/// (word, start, end) in seconds from the start of the line.
///
/// # Complexity
/// O(n) in the number of words.
pub fn word_times(line: &str, seconds: f64) -> Vec<(String, f64, f64)> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let weight = |w: &str| w.chars().count() as f64 + 2.0;
    let total: f64 = words.iter().map(|w| weight(w)).sum();
    let mut at = 0.0;
    words
        .iter()
        .map(|w| {
            let span = seconds * weight(w) / total.max(1.0);
            let timed = ((*w).to_owned(), at, at + span);
            at += span;
            timed
        })
        .collect()
}

/// The slow push-in of the camera: the share of the picture seen `second` seconds into a scene
/// of `seconds`, from the whole picture down to 94 % of it.
///
/// # Complexity
/// O(1).
pub fn push_in(second: f64, seconds: f64) -> f64 {
    let done = (second / seconds.max(0.001)).clamp(0.0, 1.0);
    1.0 - 0.06 * done
}

#[cfg(test)]
mod tests {
    use super::*;

    fn people(svg: &str) -> usize {
        svg.matches(r#"class="p""#).count()
    }

    #[test]
    fn more_rows_put_more_people_in_the_crowd() {
        let few = scene_svg(&Scene {
            mood: Mood::Dusk,
            shot: Shot::Crowd { rows: 2 },
            line: String::new(),
        });
        let many = scene_svg(&Scene {
            mood: Mood::Dusk,
            shot: Shot::Crowd { rows: 8 },
            line: String::new(),
        });
        assert!(people(&many) > people(&few) && people(&few) > 0);
    }

    #[test]
    fn a_crowd_is_drawn_the_same_way_twice() {
        let scene = Scene {
            mood: Mood::Dusk,
            shot: Shot::Crowd { rows: 5 },
            line: String::new(),
        };
        assert_eq!(scene_svg(&scene), scene_svg(&scene));
    }

    #[test]
    fn only_the_word_being_said_is_lime() {
        let words = vec!["air".to_owned(), "matamu".to_owned(), "jatuh".to_owned()];
        let svg = caption_svg(&words, 1);
        assert_eq!(svg.matches(LIT).count(), 1);
        assert!(svg.contains("MATAMU"));
    }

    #[test]
    fn words_fill_the_line_in_order() {
        let times = word_times("kancil berdiri di tepi sumur", 4.0);
        assert_eq!(times.len(), 5);
        let end = times.last().map_or(0.0, |t| t.2);
        assert!((end - 4.0).abs() < 1e-9);
        assert!(times.windows(2).all(|w| w[0].2 <= w[1].1 + 1e-9));
    }

    #[test]
    fn the_camera_ends_closer_than_it_starts() {
        assert!((push_in(0.0, 3.0) - 1.0).abs() < 1e-9);
        assert!(push_in(3.0, 3.0) < push_in(1.0, 3.0));
        assert!((push_in(9.0, 3.0) - 0.94).abs() < 1e-9);
    }

    #[test]
    fn long_captions_shrink_to_fit() {
        assert!((caption_size(8) - 54.0).abs() < 1e-9);
        assert!(caption_size(24) < caption_size(12));
        assert!(caption_size(24) * 24.0 * 0.72 <= WIDTH);
    }

    #[test]
    fn text_with_markup_cannot_break_a_card() {
        let svg = place_svg("a<b>&c", "x");
        assert!(svg.contains("A&lt;B&gt;&amp;C") && svg.matches("<svg").count() == 1);
    }
}
