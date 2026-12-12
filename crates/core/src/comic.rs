//! Motion comics: a story told in flat vector pictures that are held while a narrator reads,
//! with one-word captions, a place card and a closing card. Everything here is text in, text
//! out (SVG), so it needs no model and is easy to test.
//!
//! The pipeline follows the shape of an "illustrated story" in other studios: the story is
//! cut into scenes, each scene is one picture and one line of narration, the camera pushes
//! slowly into the picture, and the words appear one at a time. The drawing code is our own.

use std::fmt::Write as _;

mod art;
mod drawing;
mod things;

pub use drawing::sanitize as safe_drawing;
pub use things::{Drawn, Kept, Place, THINGS, Thing, keep as things_in, kept as things_with};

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
    /// Pale gold light and a low sun, early in the day.
    Morning,
    /// A bright blue sky with the sun high up.
    Noon,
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
    /// Flooded rice terraces, green under a wide sky.
    Paddy,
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

impl Prop {
    /// Whether this thing can exist in `setting`: a boat floats on water, a fishing rod needs
    /// water or ice to fish through, and nothing is built or planted on open sea.
    ///
    /// # Complexity
    /// O(1).
    #[must_use]
    pub fn fits(self, setting: Setting) -> bool {
        match self {
            Self::None => true,
            Self::Boat => setting == Setting::Sea,
            Self::Rod => matches!(setting, Setting::Sea | Setting::Ice),
            Self::Fire => setting != Setting::Sea,
            Self::House | Self::Well => !matches!(setting, Setting::Sea | Setting::Ice),
            Self::Tree => !matches!(setting, Setting::Sea | Setting::Ice | Setting::City),
        }
    }

    /// This thing if it fits `setting`, otherwise nothing, so no picture shows a house on the
    /// sea or a boat in the desert.
    ///
    /// # Complexity
    /// O(1).
    #[must_use]
    pub fn on(self, setting: Setting) -> Self {
        if self.fits(setting) { self } else { Self::None }
    }
}

/// How many cuts a scene of `seconds` needs so that no shot is held longer than about three
/// seconds: one to three.
///
/// # Complexity
/// O(1).
#[must_use]
pub fn beats(seconds: f64) -> u32 {
    ((seconds / 3.0).ceil() as u32).clamp(1, 3)
}

/// The camera for beat `beat` of a scene: the first beat keeps the scene's view, later ones cut
/// to a tighter, shifted framing so the cut is seen.
///
/// # Complexity
/// O(1).
#[must_use]
pub fn reframe(beat: u32, (share, left, top): (f64, f64, f64)) -> (f64, f64, f64) {
    if beat == 0 {
        return (share, left, top);
    }
    let odd = beat % 2 == 1;
    let tight = if odd { 0.62 } else { 0.78 };
    let side = if odd { 0.2 } else { 0.8 };
    (share * tight, side, 0.45)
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

/// How old a character looks: it changes the proportions of the head and body and how tall the
/// figure stands, so a child, an adult and an old person are never the same drawing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Age {
    /// Short, with a large head and rosy cheeks.
    Child,
    /// The usual proportions.
    #[default]
    Adult,
    /// A little shorter, with lines on the forehead.
    Elder,
}

impl Age {
    /// How tall the figure stands, against an adult.
    ///
    /// # Complexity
    /// O(1).
    #[must_use]
    pub fn stature(self) -> f64 {
        match self {
            Self::Child => 0.68,
            Self::Adult => 1.0,
            Self::Elder => 0.94,
        }
    }
}

/// How broad a character is built.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Build {
    /// Narrow shoulders.
    Slim,
    /// The usual width.
    #[default]
    Average,
    /// Broad and heavy.
    Stout,
}

impl Build {
    /// How wide the body is, against an average one.
    ///
    /// # Complexity
    /// O(1).
    #[must_use]
    pub fn girth(self) -> f64 {
        match self {
            Self::Slim => 0.82,
            Self::Average => 1.0,
            Self::Stout => 1.28,
        }
    }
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
    /// How old they look.
    pub age: Age,
    /// How broad they are.
    pub build: Build,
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

/// The picture of scene number `index` as SVG, `WIDTH` by `HEIGHT` drawing units, with `cast`
/// to draw from. The number changes the clouds, the crowd, the place of the sun and of the
/// things, so two scenes of one kind never look the same.
///
/// # Complexity
/// O(p) in the number of people drawn, which is at most a few hundred.
pub fn scene_svg(scene: &Scene, cast: &[Character], index: usize) -> String {
    art::picture(scene, cast, &[], index)
}

/// `scene_svg`, with the things the story writer drew itself available to the object keeper.
///
/// # Complexity
/// O(p) in the number of people drawn, which is at most a few hundred.
pub fn scene_svg_with(scene: &Scene, cast: &[Character], drawn: &[Drawn], index: usize) -> String {
    art::picture(scene, cast, drawn, index)
}

/// How the camera moves over a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    /// Slowly closer, to the middle.
    PushIn,
    /// Slowly away: starts close and opens up.
    PullOut,
    /// Slides to the left over a closer view.
    PanLeft,
    /// Slides to the right over a closer view.
    PanRight,
}

/// The move of scene number `index`, so that neighbours do not move the same way: a crowd
/// slides across, a face pushes in, a lone figure is left behind as the camera pulls away.
///
/// # Complexity
/// O(1).
pub fn movement(scene: &Scene, index: usize) -> Move {
    match scene.shot {
        Shot::Crowd { .. } => {
            if index.is_multiple_of(2) {
                Move::PanLeft
            } else {
                Move::PanRight
            }
        }
        Shot::Close => Move::PushIn,
        Shot::Lone { .. } => Move::PullOut,
        Shot::Empty => {
            if index.is_multiple_of(2) {
                Move::PanRight
            } else {
                Move::PullOut
            }
        }
    }
}

/// What the camera sees `second` seconds into a scene of `seconds`, as (share of the picture,
/// left edge, top edge), the last two as shares of what is left outside the view.
///
/// # Complexity
/// O(1).
pub fn view(movement: Move, second: f64, seconds: f64) -> (f64, f64, f64) {
    let done = (second / seconds.max(0.001)).clamp(0.0, 1.0);
    match movement {
        Move::PushIn => (1.0 - 0.12 * done, 0.5, 0.5),
        Move::PullOut => (0.88 + 0.12 * done, 0.5, 0.5),
        Move::PanLeft => (0.85, 1.0 - done, 0.5),
        Move::PanRight => (0.85, done, 0.5),
    }
}

/// The kind of shot, without its details.
///
/// # Complexity
/// O(1).
fn kind(shot: Shot) -> usize {
    match shot {
        Shot::Crowd { .. } => 0,
        Shot::Close => 1,
        Shot::Lone { .. } => 2,
        Shot::Empty => 3,
    }
}

/// What makes a picture the same as another: the same kind of shot in the same place with the
/// same face, character and thing.
///
/// # Complexity
/// O(1).
fn same(a: &Scene, b: &Scene) -> bool {
    kind(a.shot) == kind(b.shot)
        && a.setting == b.setting
        && a.face == b.face
        && a.who == b.who
        && a.prop == b.prop
}

/// The numbers of the scenes that repeat the shot before them or an earlier picture.
///
/// # Complexity
/// O(n^2) for n scenes, at most sixteen.
pub fn repeats(scenes: &[Scene]) -> Vec<usize> {
    (1..scenes.len())
        .filter(|&n| {
            let Some(now) = scenes.get(n) else {
                return false;
            };
            let before = scenes
                .get(n - 1)
                .is_some_and(|b| kind(b.shot) == kind(now.shot));
            let again = scenes
                .get(..n)
                .is_some_and(|earlier| earlier.iter().any(|e| same(e, now)));
            before || again
        })
        .collect()
}

/// Mends the scenes that repeat: a scene that shows the same kind of shot as the one before
/// takes another kind, and one that matches an earlier picture takes another face or thing,
/// so no picture comes back and the story keeps moving. The writer's order and words stay.
///
/// # Complexity
/// O(n^2) for n scenes, at most sixteen.
pub fn vary(scenes: &mut [Scene]) {
    vary_with(scenes, false);
}

/// `vary`, and when `keep_places` the land is left as the writer chose it: a story planned in
/// one place (a farmer in his rice field) is not moved on to the desert after three pictures.
///
/// # Complexity
/// O(n^2) for n scenes, at most sixteen.
pub fn vary_with(scenes: &mut [Scene], keep_places: bool) {
    const KINDS: [fn(&Scene) -> Shot; 4] = [
        |s| Shot::Crowd {
            rows: 3 + (s.who as u32 * 2) % 6,
        },
        |_| Shot::Close,
        |_| Shot::Lone { melting: false },
        |_| Shot::Empty,
    ];
    const FACES: [Face; 5] = [
        Face::Calm,
        Face::Sad,
        Face::Angry,
        Face::Afraid,
        Face::Happy,
    ];
    const PROPS: [Prop; 7] = [
        Prop::None,
        Prop::Boat,
        Prop::Fire,
        Prop::House,
        Prop::Tree,
        Prop::Rod,
        Prop::Well,
    ];
    for n in 1..scenes.len() {
        let Some(before) = scenes.get(n - 1).map(|s| kind(s.shot)) else {
            continue;
        };
        let Some(now) = scenes.get(n).cloned() else {
            continue;
        };
        let mut fixed = now.clone();
        if kind(now.shot) == before {
            let next = scenes.get(n + 1).map(|s| kind(s.shot));
            let pick = (1..4)
                .map(|step| (before + step) % 4)
                .find(|k| Some(*k) != next)
                .unwrap_or((before + 1) % 4);
            if let Some(make) = KINDS.get(pick) {
                fixed.shot = make(&now);
            }
        }
        for turn in 0..(FACES.len() * PROPS.len()) {
            let clash = scenes
                .get(..n)
                .is_some_and(|earlier| earlier.iter().any(|e| same(e, &fixed)));
            if !clash {
                break;
            }
            if let Some(face) = FACES.get((turn + 1) % FACES.len()) {
                fixed.face = *face;
            }
            if turn % FACES.len() == FACES.len() - 1
                && let Some(prop) = PROPS.get((turn / FACES.len() + 1) % PROPS.len())
            {
                fixed.prop = *prop;
            }
        }
        if let Some(slot) = scenes.get_mut(n) {
            *slot = fixed;
        }
    }
    // A story that stays in one place for four pictures in a row moves on: the fourth goes to
    // the next place in the list, so the land changes at least that often.
    const PLACES: [Setting; 7] = [
        Setting::Desert,
        Setting::Paddy,
        Setting::Village,
        Setting::City,
        Setting::Forest,
        Setting::Sea,
        Setting::Ice,
    ];
    if keep_places {
        return;
    }
    let mut run = 1;
    for n in 1..scenes.len() {
        let before = scenes.get(n - 1).map(|s| s.setting);
        let now = scenes.get(n).map(|s| s.setting);
        run = if before == now { run + 1 } else { 1 };
        if run > 3
            && let Some(slot) = scenes.get_mut(n)
        {
            let at = PLACES.iter().position(|p| *p == slot.setting).unwrap_or(0);
            if let Some(next) = PLACES.get((at + 1) % PLACES.len()) {
                slot.setting = *next;
            }
            run = 1;
        }
    }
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
    // The red button is only there when there is something to say on it.
    let button = if next.trim().is_empty() {
        String::new()
    } else {
        format!(
            r##"<rect x="190" y="760" width="340" height="64" rx="10" fill="#c8201c"/><text x="360" y="802" text-anchor="middle" font-family="Helvetica, sans-serif" font-size="26" font-weight="800" fill="#ffffff">{}</text>"##,
            safe(&next.to_uppercase())
        )
    };
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{HEIGHT}" viewBox="0 0 {WIDTH} {HEIGHT}"><rect width="{WIDTH}" height="{HEIGHT}" fill="#000000"/>{lines}<text x="360" y="700" text-anchor="middle" font-family="Helvetica, sans-serif" font-size="20" letter-spacing="6" fill="#9a9a9a">BERSAMBUNG</text>{button}</svg>"##,
    )
}

/// Words a small model writes in front of a line to name the feeling or the light, which are
/// for the picture and must not be read or captioned.
const LABELS: [&str; 18] = [
    "sad", "angry", "afraid", "happy", "calm", "sedih", "marah", "takut", "senang", "tenang",
    "narrator", "scene", "adegan", "dusk", "storm", "night", "serious", "whispers",
];

/// `line` without a leading label such as `SAD:`, `(angry)` or `[calm]`, however many pile up.
///
/// # Complexity
/// O(n) in the length of the line.
#[must_use]
pub fn clean_line(line: &str) -> String {
    let mut rest = line.trim();
    loop {
        let open = rest.chars().next();
        let (word, after) = match open {
            Some('[') => rest[1..].split_once(']').unwrap_or(("", rest)),
            Some('(') => rest[1..].split_once(')').unwrap_or(("", rest)),
            _ => rest.split_once(':').unwrap_or(("", rest)),
        };
        let word = word.trim().to_lowercase();
        if after.len() < rest.len() && LABELS.contains(&word.trim_end_matches(char::is_numeric)) {
            rest = after.trim_start_matches([':', '-', ' ']);
        } else {
            return rest.trim().to_owned();
        }
    }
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

/// Where the cuts inside a scene of `seconds` fall: for each of the `cuts - 1` even divisions,
/// the start of the word nearest to it that opens a new phrase (after a full stop, comma or
/// similar), so a new picture arrives with a new thought and not in the middle of a phrase.
/// Without a phrase start close by, the even division stays.
///
/// # Complexity
/// O(c w) for c cuts and w words.
#[must_use]
pub fn cut_points(times: &[(String, f64, f64)], seconds: f64, cuts: u32) -> Vec<f64> {
    let opens: Vec<f64> = times
        .windows(2)
        .filter(|pair| {
            pair.first()
                .is_some_and(|(w, _, _)| w.ends_with(['.', '!', '?', ',', ';', ':']))
        })
        .filter_map(|pair| pair.get(1).map(|(_, start, _)| *start))
        .collect();
    (1..cuts)
        .map(|k| {
            let even = seconds * f64::from(k) / f64::from(cuts);
            opens
                .iter()
                .copied()
                .filter(|at| (at - even).abs() < seconds / f64::from(cuts) / 2.0)
                .min_by(|a, b| (a - even).abs().total_cmp(&(b - even).abs()))
                .unwrap_or(even)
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
        let few = scene_svg(&scene(Shot::Crowd { rows: 2 }), &[], 0);
        let many = scene_svg(&scene(Shot::Crowd { rows: 8 }), &[], 0);
        assert!(people(&many) > people(&few) && people(&few) > 0);
    }

    #[test]
    fn a_crowd_is_drawn_the_same_way_twice() {
        let one = scene(Shot::Crowd { rows: 5 });
        assert_eq!(scene_svg(&one, &[], 3), scene_svg(&one, &[], 3));
    }

    #[test]
    fn a_story_planned_in_one_place_stays_there_and_the_farmer_things_are_kept() {
        let one = |line: &str| Scene {
            line: line.to_owned(),
            setting: Setting::Paddy,
            mood: Mood::Noon,
            ..lone_scene(Setting::Paddy, Prop::None)
        };
        let story: Vec<Scene> = (0..6).map(|n| one(&format!("baris {n}"))).collect();
        let (mut moved, mut kept) = (story.clone(), story);
        vary(&mut moved);
        vary_with(&mut kept, true);
        assert!(moved.iter().any(|s| s.setting != Setting::Paddy));
        assert!(kept.iter().all(|s| s.setting == Setting::Paddy));
        let names = |line: &str| things_in(line).iter().map(|t| t.name).collect::<Vec<_>>();
        assert_eq!(names("Andi merokok di tengah sawah"), ["cigarette"]);
        assert_eq!(
            names("Orang-orangan sawah menakuti burung"),
            ["scarecrow", "bird"]
        );
        let field = scene_svg(&one("Orang-orangan di sawah"), &[], 3);
        assert!(field.contains("#b5532f"), "the scarecrow is drawn");
    }

    #[test]
    fn age_and_build_change_the_drawing_and_morning_has_its_own_light() {
        let look = |age, build| {
            let cast = [Character {
                age,
                build,
                ..Character::default()
            }];
            let mut one = lone_scene(Setting::Paddy, Prop::None);
            one.who = 0;
            scene_svg(&one, &cast, 0)
        };
        let adult = look(Age::Adult, Build::Average);
        let child = look(Age::Child, Build::Average);
        let elder = look(Age::Elder, Build::Average);
        let stout = look(Age::Adult, Build::Stout);
        assert!(adult != child && adult != elder && adult != stout);
        assert!(child.contains("#e8806a"), "a child has rosy cheeks");
        assert!(!adult.contains("#e8806a"));
        assert!(Age::Child.stature() < Age::Elder.stature());
        assert!(Age::Elder.stature() < Age::Adult.stature());
        assert!(Build::Slim.girth() < Build::Average.girth());
        assert!(Build::Average.girth() < Build::Stout.girth());
        let mut dawn = lone_scene(Setting::Paddy, Prop::None);
        dawn.mood = Mood::Morning;
        let mut noon = dawn.clone();
        noon.mood = Mood::Noon;
        assert!(scene_svg(&dawn, &[], 0).contains("#fbd9a8"));
        assert!(!scene_svg(&noon, &[], 0).contains("#fbd9a8"));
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
            Setting::Paddy,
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
                    0,
                )
            })
            .collect();
        for (n, one) in drawn.iter().enumerate() {
            assert!(drawn.iter().skip(n + 1).all(|other| other != one));
        }
    }

    #[test]
    fn a_prop_is_drawn_only_when_asked_and_not_over_a_face() {
        // A rod is drawn only in a hand, so it has its own test below.
        for (prop, setting) in [
            (Prop::Boat, Setting::Sea),
            (Prop::Fire, Setting::Village),
            (Prop::House, Setting::Village),
            (Prop::Tree, Setting::Village),
            (Prop::Well, Setting::Village),
        ] {
            let place = Scene {
                setting,
                ..scene(Shot::Empty)
            };
            let with = Scene {
                prop,
                ..place.clone()
            };
            assert_ne!(scene_svg(&with, &[], 0), scene_svg(&place, &[], 0));
            let face = Scene {
                prop,
                setting,
                ..scene(Shot::Close)
            };
            let bare = Scene {
                setting,
                ..scene(Shot::Close)
            };
            assert_eq!(scene_svg(&face, &[], 0), scene_svg(&bare, &[], 0));
        }
    }

    #[test]
    fn only_a_sad_face_cries_and_each_face_differs() {
        let cry = |face| {
            let one = Scene {
                face,
                ..scene(Shot::Close)
            };
            scene_svg(&one, &[], 0).matches("#8cc4e8").count()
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
                0,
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
                0,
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
            0,
        );
        assert!(lone.contains("#8c8c8c"));
    }

    #[test]
    fn two_scenes_of_one_kind_never_look_alike() {
        for shot in [
            Shot::Crowd { rows: 5 },
            Shot::Close,
            Shot::Lone { melting: false },
            Shot::Empty,
        ] {
            let one = scene(shot);
            assert_ne!(scene_svg(&one, &[], 1), scene_svg(&one, &[], 2));
        }
    }

    #[test]
    fn neighbours_do_not_move_the_camera_the_same_way() {
        let crowd = scene(Shot::Crowd { rows: 4 });
        assert_ne!(movement(&crowd, 0), movement(&crowd, 1));
        assert_eq!(movement(&scene(Shot::Close), 5), Move::PushIn);
        let (share, ..) = view(Move::PushIn, 3.0, 3.0);
        assert!((share - 0.88).abs() < 1e-9);
        let (_, left, _) = view(Move::PanLeft, 0.0, 3.0);
        assert!((left - 1.0).abs() < 1e-9);
    }

    #[test]
    fn repeated_shots_are_found_and_mended_without_losing_words() {
        let mut scenes: Vec<Scene> = (0..6)
            .map(|n| Scene {
                line: format!("line {n}"),
                ..scene(Shot::Crowd { rows: 5 })
            })
            .collect();
        assert_eq!(repeats(&scenes).len(), 5);
        vary(&mut scenes);
        assert!(repeats(&scenes).is_empty());
        let words: Vec<&str> = scenes.iter().map(|s| s.line.as_str()).collect();
        assert_eq!(
            words,
            ["line 0", "line 1", "line 2", "line 3", "line 4", "line 5"]
        );
    }

    #[test]
    fn a_label_a_small_model_put_in_front_of_a_line_is_dropped() {
        assert_eq!(clean_line("SEDIH: Ia menunggu."), "Ia menunggu.");
        assert_eq!(clean_line("[angry] (calm) Pergi!"), "Pergi!");
        assert_eq!(clean_line("Afraid - Dari sumur."), "Afraid - Dari sumur.");
        // A colon in the sentence itself stays, and so does an ordinary opening word.
        assert_eq!(clean_line("Kata ayah: pulang."), "Kata ayah: pulang.");
        assert_eq!(clean_line("Tenang saja."), "Tenang saja.");
    }

    #[test]
    fn the_closing_card_has_a_red_button_only_with_words_for_it() {
        assert!(end_svg("Siapa?", "Episode 2").contains("#c8201c"));
        assert!(!end_svg("Siapa?", "").contains("#c8201c"));
        assert!(end_svg("", "").contains("BERSAMBUNG"));
    }

    #[test]
    fn a_story_that_stays_in_one_place_too_long_moves_on() {
        let mut scenes: Vec<Scene> = (0..8)
            .map(|n| Scene {
                shot: if n % 2 == 0 { Shot::Close } else { Shot::Empty },
                face: [Face::Sad, Face::Calm, Face::Angry, Face::Happy][n % 4],
                ..scene(Shot::Empty)
            })
            .collect();
        vary(&mut scenes);
        let places: Vec<Setting> = scenes.iter().map(|s| s.setting).collect();
        assert!(places.windows(4).all(|w| w.iter().any(|p| *p != w[0])));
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

    #[test]
    fn a_thing_only_exists_where_it_belongs() {
        assert!(Prop::Boat.fits(Setting::Sea));
        assert_eq!(Prop::Boat.on(Setting::Desert), Prop::None);
        assert_eq!(Prop::House.on(Setting::Sea), Prop::None);
        assert_eq!(Prop::Rod.on(Setting::Forest), Prop::None);
        assert_eq!(Prop::Rod.on(Setting::Ice), Prop::Rod);
        assert_eq!(Prop::Fire.on(Setting::Village), Prop::Fire);
    }

    #[test]
    fn a_long_scene_is_cut_and_the_cut_is_seen() {
        assert_eq!(beats(2.0), 1);
        assert_eq!(beats(3.1), 2);
        assert_eq!(beats(30.0), 3);
        let first = (0.9, 0.5, 0.5);
        assert_eq!(reframe(0, first), first);
        assert!(reframe(1, first).0 < first.0 * 0.7);
        assert_ne!(reframe(1, first), reframe(2, first));
    }

    fn lone_scene(setting: Setting, prop: Prop) -> Scene {
        Scene {
            mood: Mood::Dusk,
            setting,
            shot: Shot::Lone { melting: false },
            face: Face::Calm,
            who: 0,
            prop,
            line: "x".to_owned(),
        }
    }

    #[test]
    fn a_person_has_two_legs_and_two_hands() {
        let svg = scene_svg(
            &lone_scene(Setting::Desert, Prop::None),
            &[Character::default()],
            0,
        );
        assert_eq!(svg.matches("#2a2220").count(), 2, "two shoes");
        assert!(svg.matches("<circle").count() >= 2, "two hands");
    }

    #[test]
    fn nobody_stands_on_the_sea_and_a_rod_is_held() {
        let cast = [Character::default()];
        let sea = scene_svg(&lone_scene(Setting::Sea, Prop::Rod), &cast, 0);
        assert!(sea.contains("#8a5a34"), "a figure at sea sits in a boat");
        let dry = scene_svg(&lone_scene(Setting::Desert, Prop::Boat), &cast, 0);
        assert!(!dry.contains("#f1e7d0"), "no sail in the desert");
    }

    #[test]
    fn a_cut_waits_for_the_end_of_a_phrase() {
        let said = |w: &str, a: f64, b: f64| (w.to_owned(), a, b);
        let times = [
            said("Laut", 0.0, 0.3),
            said("tenang.", 0.4, 0.9),
            said("Terlalu", 1.5, 2.0),
            said("tenang", 2.1, 2.5),
        ];
        // Even halves would cut at 1.25 s, in the pause; the next phrase starts at 1.5 s.
        assert_eq!(cut_points(&times, 2.5, 2), vec![1.5]);
        // Without a phrase near, the even division stays.
        let plain = [said("satu", 0.0, 0.5), said("dua", 0.6, 1.0)];
        assert_eq!(cut_points(&plain, 3.0, 2), vec![1.5]);
        assert!(cut_points(&plain, 3.0, 1).is_empty());
    }

    fn saying(shot: Shot, setting: Setting, line: &str) -> String {
        let scene = Scene {
            mood: Mood::Dusk,
            setting,
            shot,
            face: Face::Calm,
            who: 0,
            prop: Prop::None,
            line: line.to_owned(),
        };
        scene_svg(&scene, &[Character::default()], 0)
    }

    #[test]
    fn the_keeper_finds_the_things_a_line_names() {
        let names =
            |line: &str| -> Vec<&'static str> { things_in(line).iter().map(|t| t.name).collect() };
        assert_eq!(names("Kailnya bergetar! Ikan besar menarik."), ["fish"]);
        assert_eq!(names("Ia membawa jaring dan keranjang."), ["net", "basket"]);
        assert_eq!(names("The internet and a planet"), Vec::<&str>::new());
        assert_eq!(names("ikan ikan ikan, burung, peti").len(), 2);
    }

    #[test]
    fn a_line_about_a_fish_shows_a_fish_held_up_and_the_arm_goes_up() {
        let lone = Shot::Lone { melting: false };
        let fish = "#e07a3f";
        let with = saying(lone, Setting::Sea, "Ia mengangkat ikan besar.");
        assert!(with.contains(fish), "the fish is drawn");
        assert!(!saying(lone, Setting::Sea, "Ia mengangkat tangan.").contains(fish));
        assert_ne!(
            with,
            saying(lone, Setting::Sea, "Ia mengangkat hewan besar."),
            "the arm is raised"
        );
    }

    #[test]
    fn a_thing_is_left_out_where_it_cannot_be() {
        let fish = "#e07a3f";
        // Nobody holds it and the land is dry: a fish would lie on sand.
        assert!(!saying(Shot::Empty, Setting::Desert, "Seekor ikan.").contains(fish));
        assert!(saying(Shot::Empty, Setting::Sea, "Seekor ikan.").contains(fish));
        // A chest does not lie on the open sea, but a bird flies over it.
        assert!(!saying(Shot::Empty, Setting::Sea, "Sebuah peti.").contains("#a46d3e"));
        assert!(saying(Shot::Empty, Setting::Sea, "Seekor burung.").contains("stroke-width=\"6\""));
        // A crowd draws no thing.
        assert!(!saying(Shot::Crowd { rows: 4 }, Setting::Sea, "ikan").contains(fish));
    }
}
