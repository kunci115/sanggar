//! Motion comics: a story told in flat vector pictures that are held while a narrator reads,
//! with one-word captions, a place card and a closing card. Everything here is text in, text
//! out (SVG), so it needs no model and is easy to test.
//!
//! The pipeline follows the shape of an "illustrated story" in other studios: the story is
//! cut into scenes, each scene is one picture and one line of narration, the camera pushes
//! slowly into the picture, and the words appear one at a time. The drawing code is our own.

use std::fmt::Write as _;

mod art;

/// Width of every picture, in drawing units. The renderer scales to any size of this shape.
pub const WIDTH: f64 = 720.0;

/// Height of every picture, in drawing units.
pub const HEIGHT: f64 = 1280.0;

/// Outline colour of everything drawn.
const INK: &str = "#1b1210";

/// The light of a scene.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    /// A low orange sun.
    Dusk,
    /// Grey rain and a dark sky.
    Storm,
    /// A violet sky and a pale moon.
    Night,
}

/// Where a scene happens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    /// Sand and far hills.
    Desert,
    /// Open water.
    Sea,
    /// A frozen plain with cracks.
    Ice,
    /// Tall buildings with lit windows.
    City,
    /// Conifers along the horizon.
    Forest,
    /// A row of small houses.
    Village,
}

/// A thing a scene is about, drawn in the middle distance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prop {
    /// Nothing in particular.
    None,
    /// A boat with a sail.
    Boat,
    /// A campfire.
    Fire,
    /// A house.
    House,
    /// A tree.
    Tree,
    /// A fishing rod and its line.
    Rod,
    /// A stone well with a roof.
    Well,
}

/// How a face looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    /// Level brows and a straight mouth.
    Calm,
    /// Brows raised in the middle, a frown and tears.
    Sad,
    /// Brows drawn down in the middle and a frown.
    Angry,
    /// High brows and an open mouth.
    Afraid,
    /// A smile.
    Happy,
}

/// How a character wears their hair.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hair {
    /// A short cap of hair.
    #[default]
    Short,
    /// Hair falling to the shoulders.
    Long,
    /// None.
    Bald,
    /// A headscarf in the colour of the shirt.
    Scarf,
}

/// A character who looks the same in every scene.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Character {
    /// The name, for the writer's sake.
    pub name: String,
    /// Skin tone, 0 to 3, light to dark.
    pub skin: u8,
    /// The hair.
    pub hair: Hair,
    /// Shirt colour, 0 to 5.
    pub shirt: u8,
    /// Whether they have a grey beard.
    pub beard: bool,
}

/// What a scene shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shot {
    /// Rows of people seen from the front: more rows, more people.
    Crowd {
        /// How many rows stand in the picture.
        rows: u32,
    },
    /// One face filling the frame.
    Close,
    /// A single small figure far off, maybe melting away.
    Lone {
        /// Whether it is melting into a puddle.
        melting: bool,
    },
    /// Only the land and the sky, and perhaps a thing.
    Empty,
}

/// One picture and the line read over it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scene {
    /// The light.
    pub mood: Mood,
    /// Where it happens.
    pub setting: Setting,
    /// What is shown.
    pub shot: Shot,
    /// How the face looks, for a close-up, a lone figure or a crowd.
    pub face: Face,
    /// Which character of the cast is shown, by number.
    pub who: usize,
    /// The thing in the middle distance, for shots without a crowd or a face.
    pub prop: Prop,
    /// What the narrator says, in the language of the story.
    pub line: String,
}

/// The picture of a scene as SVG, `WIDTH` by `HEIGHT` drawing units, with `cast` to draw from.
///
/// # Complexity
/// O(p) in the number of people drawn, which is at most a few hundred.
pub fn scene_svg(scene: &Scene, cast: &[Character]) -> String {
    art::picture(scene, cast)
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

    fn scene(shot: Shot) -> Scene {
        Scene {
            mood: Mood::Dusk,
            setting: Setting::Desert,
            shot,
            face: Face::Calm,
            who: 0,
            prop: Prop::None,
            line: String::new(),
        }
    }

    #[test]
    fn more_rows_put_more_people_in_the_crowd() {
        let few = scene_svg(&scene(Shot::Crowd { rows: 2 }), &[]);
        let many = scene_svg(&scene(Shot::Crowd { rows: 8 }), &[]);
        assert!(people(&many) > people(&few) && people(&few) > 0);
    }

    #[test]
    fn a_crowd_is_drawn_the_same_way_twice() {
        let one = scene(Shot::Crowd { rows: 5 });
        assert_eq!(scene_svg(&one, &[]), scene_svg(&one, &[]));
    }

    #[test]
    fn every_setting_has_its_own_land() {
        let all = [
            Setting::Desert,
            Setting::Sea,
            Setting::Ice,
            Setting::City,
            Setting::Forest,
            Setting::Village,
        ];
        let drawn: Vec<String> = all
            .iter()
            .map(|&setting| {
                scene_svg(
                    &Scene {
                        setting,
                        ..scene(Shot::Empty)
                    },
                    &[],
                )
            })
            .collect();
        for (n, one) in drawn.iter().enumerate() {
            assert!(drawn.iter().skip(n + 1).all(|other| other != one));
        }
    }

    #[test]
    fn a_prop_is_drawn_only_when_asked_and_not_over_a_face() {
        let bare = scene_svg(&scene(Shot::Empty), &[]);
        for prop in [
            Prop::Boat,
            Prop::Fire,
            Prop::House,
            Prop::Tree,
            Prop::Rod,
            Prop::Well,
        ] {
            let with = Scene {
                prop,
                ..scene(Shot::Empty)
            };
            assert_ne!(scene_svg(&with, &[]), bare);
            let face = Scene {
                prop,
                ..scene(Shot::Close)
            };
            assert_eq!(scene_svg(&face, &[]), scene_svg(&scene(Shot::Close), &[]));
        }
    }

    #[test]
    fn only_a_sad_face_cries_and_each_face_differs() {
        let cry = |face| {
            let one = Scene {
                face,
                ..scene(Shot::Close)
            };
            scene_svg(&one, &[]).matches("#8cc4e8").count()
        };
        assert!(cry(Face::Sad) > 0);
        assert_eq!(cry(Face::Calm) + cry(Face::Angry) + cry(Face::Happy), 0);
        let faces = [
            Face::Calm,
            Face::Sad,
            Face::Angry,
            Face::Afraid,
            Face::Happy,
        ]
        .map(|face| {
            scene_svg(
                &Scene {
                    face,
                    ..scene(Shot::Close)
                },
                &[],
            )
        });
        for (n, one) in faces.iter().enumerate() {
            assert!(faces.iter().skip(n + 1).all(|other| other != one));
        }
    }

    #[test]
    fn a_character_looks_the_same_in_every_scene_and_unlike_another() {
        let cast = [
            Character {
                name: "A".into(),
                skin: 3,
                shirt: 5,
                hair: Hair::Scarf,
                ..Character::default()
            },
            Character {
                name: "B".into(),
                skin: 0,
                shirt: 1,
                beard: true,
                ..Character::default()
            },
        ];
        let draw = |who| {
            scene_svg(
                &Scene {
                    who,
                    ..scene(Shot::Close)
                },
                &cast,
            )
        };
        assert_eq!(draw(0), draw(0));
        assert_ne!(draw(0), draw(1));
        let lone = scene_svg(
            &Scene {
                who: 1,
                ..scene(Shot::Lone { melting: false })
            },
            &cast,
        );
        assert!(lone.contains("#8c8c8c"));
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
