//! The drawing of a scene: sky, land, things, people and faces, as SVG text.

use std::fmt::Write as _;

use super::things::{Drawn, Kept, Place, kept};
use super::{Age, Build, Character, Face, HEIGHT, Hair, Mood, Prop, Scene, Setting, Shot, WIDTH};

/// Where the ground meets the sky.
const HORIZON: f64 = 700.0;

/// Outline colour of everything drawn.
const INK: &str = "#1b1210";

/// Skin tones, picked by a character's number.
const SKINS: [&str; 4] = ["#f6e3cf", "#efd3b6", "#d9a877", "#9a6a45"];

/// Hair colour of everyone but the grey.
const HAIR: &str = "#1b1210";

/// Shirt colours, picked by a character's number.
const SHIRTS: [&str; 6] = [
    "#2f6f6a", "#6b6a3a", "#7a3b32", "#3b4f73", "#8a6a3c", "#6a3b6b",
];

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

/// A colour `#rrggbb` with every channel scaled by `k`.
///
/// # Complexity
/// O(1).
fn shade(colour: &str, k: f64) -> String {
    let channel = |at: usize| {
        colour
            .get(at..at + 2)
            .and_then(|hex| u8::from_str_radix(hex, 16).ok())
            .map_or(0, |value| (f64::from(value) * k).clamp(0.0, 255.0) as u8)
    };
    format!("#{:02x}{:02x}{:02x}", channel(1), channel(3), channel(5))
}

impl Mood {
    /// How much light the mood leaves in every colour.
    ///
    /// # Complexity
    /// O(1).
    fn light(self) -> f64 {
        match self {
            Self::Dusk => 1.0,
            Self::Storm => 0.78,
            Self::Night => 0.6,
            Self::Noon => 1.08,
            Self::Morning => 1.03,
        }
    }

    /// Sky at the top, sky at the horizon, and the sun or moon if there is one.
    ///
    /// # Complexity
    /// O(1).
    fn sky(self) -> (&'static str, &'static str, Option<&'static str>) {
        match self {
            Self::Dusk => ("#8e86a8", "#e9a56b", Some("#f4c26b")),
            Self::Storm => ("#3a3a3d", "#6f6a66", None),
            Self::Night => ("#2b2650", "#6d5a8c", Some("#e8e2c8")),
            Self::Noon => ("#4f9fdc", "#cfe8f4", Some("#fff3a0")),
            Self::Morning => ("#9ec9e8", "#fbd9a8", Some("#ffd77a")),
        }
    }
}

/// The picture of `scene` as SVG, `WIDTH` by `HEIGHT` drawing units.
///
/// # Complexity
/// O(p) in the number of people drawn, at most a few hundred.
pub(super) fn picture(scene: &Scene, cast: &[Character], drawn: &[Drawn], index: usize) -> String {
    let seed = (index as u64).wrapping_mul(7919).wrapping_add(13);
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{HEIGHT}" viewBox="0 0 {WIDTH} {HEIGHT}">"#
    );
    sky(&mut svg, scene.mood, seed);
    land(&mut svg, scene.setting, scene.mood.light(), seed);
    let who = cast
        .get(scene.who)
        .or_else(|| cast.first())
        .cloned()
        .unwrap_or_default();
    // Things only exist where they belong: no boat in the desert, no house on the sea.
    let thing = scene.prop.on(scene.setting);
    let mut held = false;
    let named = kept(&scene.line, drawn);
    let mut anchor = None;
    match scene.shot {
        Shot::Crowd { rows } => crowd(&mut svg, rows, scene.face, seed),
        Shot::Close => close(&mut svg, &who, scene.face, seed),
        Shot::Lone { melting } => {
            let look = Look {
                face: scene.face,
                melting,
                setting: scene.setting,
                lift: !melting
                    && thing != Prop::Rod
                    && named.iter().any(|t| t.place == Place::Held),
            };
            let (x, base, height) = lone(&mut svg, &who, look, seed);
            anchor = Some((x, base, height, look.lift));
            // A fishing rod belongs in someone's hand, not floating beside them.
            if thing == Prop::Rod && !melting {
                rod_in_hand(&mut svg, x, base, height);
                held = true;
            }
        }
        Shot::Empty => {}
    }
    if !held && !matches!(scene.shot, Shot::Crowd { .. } | Shot::Close) {
        // With nobody to hold it, a rod would float: it is drawn only in a hand.
        let alone = if thing == Prop::Rod {
            Prop::None
        } else {
            thing
        };
        prop(&mut svg, alone, scene.mood.light(), seed);
    }
    if !matches!(scene.shot, Shot::Crowd { .. }) {
        keep_things(&mut svg, &named, (scene.shot, scene.setting), anchor, seed);
    }
    if scene.mood == Mood::Storm {
        rain(&mut svg, seed);
    }
    svg.push_str("</svg>");
    svg
}

/// The sky, with its sun or moon in a different place and different clouds in every scene.
///
/// # Complexity
/// O(1).
fn sky(svg: &mut String, mood: Mood, seed: u64) {
    let (top, low, orb) = mood.sky();
    let mut dice = Dice(seed ^ 0x51);
    let _ = write!(
        svg,
        r#"<defs><linearGradient id="s" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{top}"/><stop offset="1" stop-color="{low}"/></linearGradient></defs><rect width="{WIDTH}" height="{HEIGHT}" fill="url(#s)"/>"#
    );
    if let Some(orb) = orb {
        let _ = write!(
            svg,
            r#"<circle cx="{:.0}" cy="{:.0}" r="{:.0}" fill="{orb}" opacity="0.95"/>"#,
            120.0 + dice.next() * 480.0,
            110.0 + dice.next() * 200.0,
            38.0 + dice.next() * 26.0,
        );
    }
    let cloud = shade(low, 1.08);
    let _ = write!(svg, r#"<g fill="{cloud}" opacity="0.55">"#);
    for _ in 0..(2 + (dice.next() * 3.0) as u32) {
        let (x, y, w) = (
            dice.next() * WIDTH,
            80.0 + dice.next() * 380.0,
            120.0 + dice.next() * 160.0,
        );
        let _ = write!(
            svg,
            r#"<ellipse cx="{x:.0}" cy="{y:.0}" rx="{w:.0}" ry="{:.0}"/><ellipse cx="{:.0}" cy="{:.0}" rx="{:.0}" ry="{:.0}"/>"#,
            w * 0.22,
            x + w * 0.4,
            y - w * 0.1,
            w * 0.5,
            w * 0.2,
        );
    }
    svg.push_str("</g>");
}

/// The land below the horizon and what stands far off on it.
///
/// # Complexity
/// O(1): a fixed number of shapes for each kind of land.
fn land(svg: &mut String, setting: Setting, light: f64, seed: u64) {
    let (far, ground) = match setting {
        Setting::Desert => ("#6c5a73", "#c8873f"),
        Setting::Sea => ("#5b6f8e", "#3f78a8"),
        Setting::Ice => ("#a9bfd4", "#dfeaf2"),
        Setting::City => ("#3d3a4a", "#4a4650"),
        Setting::Forest => ("#2f4a3a", "#5a7a3a"),
        Setting::Village => ("#7a6a5a", "#a8864f"),
        Setting::Paddy => ("#4d7a4a", "#8fb34a"),
    };
    let (far, ground) = (shade(far, light), shade(ground, light));
    let h = HORIZON;
    let _ = write!(
        svg,
        r#"<rect y="{h}" width="{WIDTH}" height="{g}" fill="{ground}"/>"#,
        g = HEIGHT - h
    );
    match setting {
        Setting::Desert | Setting::Ice => {
            let _ = write!(
                svg,
                r#"<polygon points="0,{h} 90,{a} 200,{b} 330,{c} 450,{a} 580,{b} 720,{c} 720,{h}" fill="{far}"/>"#,
                a = h - 70.0,
                b = h - 45.0,
                c = h - 95.0,
            );
            if setting == Setting::Ice {
                cracks(svg, &shade("#7f9bb5", light), seed);
            }
        }
        Setting::Sea => {
            let _ = write!(
                svg,
                r#"<rect y="{}" width="{WIDTH}" height="14" fill="{far}"/>"#,
                h - 14.0
            );
            waves(svg, &shade("#a9d0ea", light), seed);
        }
        Setting::City => skyline(svg, &far, light, seed),
        Setting::Forest => trees(svg, &far, light, seed),
        Setting::Village => houses(svg, &far, light, seed),
        Setting::Paddy => paddy(svg, &far, light),
    }
}

/// Green hills far off and the bands of flooded terraces, thin near the horizon and wider close.
///
/// # Complexity
/// O(1): a fixed number of bands.
fn paddy(svg: &mut String, far: &str, light: f64) {
    let h = HORIZON;
    let _ = write!(
        svg,
        r#"<polygon points="0,{h} 110,{a} 260,{b} 420,{a} 560,{c} 720,{b} 720,{h}" fill="{far}"/>"#,
        a = h - 55.0,
        b = h - 30.0,
        c = h - 80.0,
    );
    let (water, bank) = (shade("#b9dbe6", light), shade("#5f8a3a", light));
    let mut y = h + 6.0;
    for band in 0..6 {
        let tall = 14.0 + f64::from(band) * 14.0;
        let _ = write!(
            svg,
            r#"<rect y="{y:.0}" width="{WIDTH}" height="{tall:.0}" fill="{water}" opacity="0.45"/><rect y="{:.0}" width="{WIDTH}" height="5" fill="{bank}"/>"#,
            y + tall,
        );
        y += tall + 22.0 + f64::from(band) * 10.0;
    }
}

/// Cracks across the ice.
///
/// # Complexity
/// O(1).
fn cracks(svg: &mut String, colour: &str, seed: u64) {
    let mut dice = Dice(5 ^ seed);
    let _ = write!(
        svg,
        r#"<g stroke="{colour}" stroke-width="4" fill="none" stroke-linecap="round">"#
    );
    for _ in 0..7 {
        let (x, y) = (dice.next() * WIDTH, HORIZON + 40.0 + dice.next() * 420.0);
        let _ = write!(
            svg,
            r#"<polyline points="{x:.0},{y:.0} {:.0},{:.0} {:.0},{:.0} {:.0},{:.0}"/>"#,
            x + 30.0 + dice.next() * 40.0,
            y + 14.0,
            x + 40.0 + dice.next() * 60.0,
            y + 38.0,
            x + 80.0 + dice.next() * 60.0,
            y + 44.0,
        );
    }
    svg.push_str("</g>");
}

/// Wave strokes on the water.
///
/// # Complexity
/// O(1).
fn waves(svg: &mut String, colour: &str, seed: u64) {
    let mut dice = Dice(9 ^ seed);
    let _ = write!(
        svg,
        r#"<g stroke="{colour}" stroke-width="5" fill="none" stroke-linecap="round" opacity="0.7">"#
    );
    for row in 0..9 {
        let y = HORIZON + 30.0 + f64::from(row) * 55.0;
        for _ in 0..3 {
            let x = dice.next() * (WIDTH - 90.0);
            let _ = write!(svg, r#"<path d="M{x:.0},{y:.0} q22,-14 45,0 t45,0"/>"#);
        }
    }
    svg.push_str("</g>");
}

/// A row of tall buildings with lit windows.
///
/// # Complexity
/// O(b) for the few buildings.
fn skyline(svg: &mut String, colour: &str, light: f64, seed: u64) {
    let lamp = shade("#f4d26b", light);
    let mut dice = Dice(3 ^ seed);
    let mut x = 0.0;
    while x < WIDTH {
        let (w, h) = (50.0 + dice.next() * 60.0, 120.0 + dice.next() * 260.0);
        let _ = write!(
            svg,
            r#"<rect x="{x:.0}" y="{:.0}" width="{w:.0}" height="{h:.0}" fill="{colour}"/>"#,
            HORIZON - h
        );
        let mut y = HORIZON - h + 16.0;
        while y < HORIZON - 14.0 {
            if dice.next() > 0.45 {
                let _ = write!(
                    svg,
                    r#"<rect x="{:.0}" y="{y:.0}" width="8" height="10" fill="{lamp}"/>"#,
                    x + 10.0
                );
            }
            y += 28.0;
        }
        x += w + 4.0;
    }
}

/// A line of conifers along the horizon.
///
/// # Complexity
/// O(t) for the few trees.
fn trees(svg: &mut String, colour: &str, light: f64, seed: u64) {
    let trunk = shade("#4a3426", light);
    let mut dice = Dice(4 ^ seed);
    let mut x = -20.0;
    while x < WIDTH + 40.0 {
        let h = 150.0 + dice.next() * 130.0;
        let _ = write!(
            svg,
            r#"<rect x="{:.0}" y="{:.0}" width="12" height="40" fill="{trunk}"/><polygon points="{x:.0},{:.0} {:.0},{:.0} {:.0},{:.0}" fill="{colour}"/>"#,
            x - 6.0,
            HORIZON - 30.0,
            HORIZON - 20.0,
            x - h * 0.28,
            HORIZON - 20.0,
            x + h * 0.28,
            HORIZON - h,
        );
        let _ = write!(
            svg,
            r#"<polygon points="{x:.0},{:.0} {:.0},{:.0} {:.0},{:.0}" fill="{colour}"/>"#,
            HORIZON - h - 10.0,
            x - h * 0.28,
            HORIZON - 20.0,
            x + h * 0.28,
            HORIZON - 20.0,
        );
        x += 70.0 + dice.next() * 40.0;
    }
}

/// A row of small houses with roofs.
///
/// # Complexity
/// O(h) for the few houses.
fn houses(svg: &mut String, colour: &str, light: f64, seed: u64) {
    let wall = shade("#d9c29a", light);
    let mut dice = Dice(6 ^ seed);
    let mut x = 10.0;
    while x < WIDTH {
        let w = 70.0 + dice.next() * 40.0;
        house(svg, x, HORIZON, w, &wall, colour);
        x += w + 20.0 + dice.next() * 30.0;
    }
}

/// One house with its base at `base`.
///
/// # Complexity
/// O(1).
fn house(svg: &mut String, x: f64, base: f64, w: f64, wall: &str, roof: &str) {
    let h = w * 0.6;
    let _ = write!(
        svg,
        r#"<g stroke="{INK}" stroke-width="3" stroke-linejoin="round"><rect x="{x:.0}" y="{:.0}" width="{w:.0}" height="{h:.0}" fill="{wall}"/><polygon points="{:.0},{:.0} {:.0},{:.0} {:.0},{:.0}" fill="{roof}"/><rect x="{:.0}" y="{:.0}" width="{:.0}" height="{:.0}" fill="{INK}"/></g>"#,
        base - h,
        x - 8.0,
        base - h,
        x + w / 2.0,
        base - h - w * 0.35,
        x + w + 8.0,
        base - h,
        x + w * 0.42,
        base - h * 0.55,
        w * 0.16,
        h * 0.55,
    );
}

/// The thing the scene is about, standing in the middle distance on the right.
///
/// # Complexity
/// O(1).
fn prop(svg: &mut String, prop: Prop, light: f64, seed: u64) {
    let mut dice = Dice(seed ^ 0x77);
    let (x, y) = (
        WIDTH * (0.3 + 0.42 * dice.next()),
        HORIZON + 110.0 + dice.next() * 80.0,
    );
    let wood = shade("#8a5a34", light);
    match prop {
        Prop::None => {}
        Prop::Boat => {
            let _ = write!(
                svg,
                r##"<g stroke="{INK}" stroke-width="4" stroke-linejoin="round"><path d="M{:.0},{:.0} L{:.0},{:.0} L{:.0},{:.0} L{:.0},{:.0} Z" fill="{wood}"/><line x1="{x:.0}" y1="{:.0}" x2="{x:.0}" y2="{:.0}"/><polygon points="{x:.0},{:.0} {:.0},{:.0} {x:.0},{:.0}" fill="#f1e7d0"/></g>"##,
                x - 110.0,
                y - 30.0,
                x + 110.0,
                y - 30.0,
                x + 70.0,
                y + 20.0,
                x - 70.0,
                y + 20.0,
                y - 30.0,
                y - 190.0,
                y - 185.0,
                x + 80.0,
                y - 70.0,
                y - 50.0,
            );
        }
        Prop::Fire => {
            let flame = shade("#f08a24", light);
            let core = shade("#f7d046", light);
            let _ = write!(
                svg,
                r#"<g stroke="{INK}" stroke-width="3" stroke-linejoin="round"><line x1="{:.0}" y1="{:.0}" x2="{:.0}" y2="{:.0}" stroke-width="10"/><line x1="{:.0}" y1="{:.0}" x2="{:.0}" y2="{:.0}" stroke-width="10"/><path d="M{:.0},{y:.0} q-50,-60 0,-150 q20,50 60,20 q40,60 -10,130 Z" fill="{flame}"/><path d="M{:.0},{y:.0} q-24,-40 4,-80 q30,30 12,80 Z" fill="{core}"/></g>"#,
                x - 70.0,
                y + 14.0,
                x + 70.0,
                y - 6.0,
                x + 70.0,
                y + 14.0,
                x - 70.0,
                y - 6.0,
                x - 20.0,
                x,
            );
        }
        Prop::House => house(
            svg,
            x - 90.0,
            y,
            180.0,
            &shade("#d9c29a", light),
            &shade("#8a3b32", light),
        ),
        Prop::Tree => {
            let _ = write!(
                svg,
                r#"<g stroke="{INK}" stroke-width="4" stroke-linejoin="round"><rect x="{:.0}" y="{:.0}" width="26" height="120" fill="{wood}"/><circle cx="{x:.0}" cy="{:.0}" r="78" fill="{}"/></g>"#,
                x - 13.0,
                y - 100.0,
                y - 150.0,
                shade("#4f8a3a", light),
            );
        }
        Prop::Rod => {
            let _ = write!(
                svg,
                r#"<g stroke="{INK}" stroke-width="5" fill="none" stroke-linecap="round"><path d="M{:.0},{y:.0} L{:.0},{:.0}"/><path d="M{:.0},{:.0} L{:.0},{:.0}" stroke-width="2"/><circle cx="{:.0}" cy="{:.0}" r="6" fill="{INK}"/></g>"#,
                x - 90.0,
                x + 80.0,
                y - 250.0,
                x + 80.0,
                y - 250.0,
                x + 120.0,
                y + 20.0,
                x + 120.0,
                y + 20.0,
            );
        }
        Prop::Well => {
            let _ = write!(
                svg,
                r##"<g stroke="{INK}" stroke-width="4" stroke-linejoin="round"><rect x="{:.0}" y="{:.0}" width="140" height="80" rx="8" fill="#8f8b86"/><ellipse cx="{x:.0}" cy="{:.0}" rx="70" ry="16" fill="#2a3a4a"/><line x1="{:.0}" y1="{:.0}" x2="{:.0}" y2="{:.0}"/><line x1="{:.0}" y1="{:.0}" x2="{:.0}" y2="{:.0}"/><polygon points="{:.0},{:.0} {x:.0},{:.0} {:.0},{:.0}" fill="{wood}"/></g>"##,
                x - 70.0,
                y - 40.0,
                y - 40.0,
                x - 60.0,
                y - 40.0,
                x - 60.0,
                y - 160.0,
                x + 60.0,
                y - 40.0,
                x + 60.0,
                y - 160.0,
                x - 90.0,
                y - 160.0,
                y - 220.0,
                x + 90.0,
                y - 160.0,
            );
        }
    }
}

/// Where the hand of a person hangs: `side` is -1 for their right (left on the page) and 1 for
/// their left.
///
/// # Complexity
/// O(1).
fn hand(x: f64, base: f64, height: f64, side: f64, lift: bool) -> (f64, f64) {
    if lift && side > 0.0 {
        // Raised, holding something up.
        (x + height * 0.3, base - height * 0.66)
    } else {
        (x + side * height * 0.25, base - height * 0.38)
    }
}

/// The legs with their shoes and the arms with their hands, so every figure has two of each.
///
/// # Complexity
/// O(1).
fn limbs(
    svg: &mut String,
    x: f64,
    base: f64,
    height: f64,
    (shirt, skin): (&str, &str),
    (lift, girth): (bool, f64),
) {
    let (leg_w, gap) = (height * 0.1, height * 0.03 * girth);
    for side in [-1.0, 1.0] {
        let lx = x + side * (gap / 2.0 + leg_w / 2.0);
        let _ = write!(
            svg,
            r##"<rect x="{:.1}" y="{:.1}" width="{leg_w:.1}" height="{:.1}" rx="{:.1}" fill="#5a4636"/><ellipse cx="{:.1}" cy="{:.1}" rx="{:.1}" ry="{:.1}" fill="#2a2220"/>"##,
            lx - leg_w / 2.0,
            base - height * 0.32,
            height * 0.3,
            leg_w * 0.2,
            lx + side * leg_w * 0.15,
            base - height * 0.012,
            leg_w * 0.75,
            height * 0.025,
        );
        let (hx, hy) = hand(
            x + side * height * 0.19 * (girth - 1.0),
            base,
            height,
            side,
            lift,
        );
        let _ = write!(
            svg,
            r#"<line x1="{:.1}" y1="{:.1}" x2="{hx:.1}" y2="{:.1}" stroke-width="{:.1}" stroke="{INK}"/><line x1="{:.1}" y1="{:.1}" x2="{hx:.1}" y2="{:.1}" stroke-width="{:.1}" stroke="{shirt}"/><circle cx="{hx:.1}" cy="{hy:.1}" r="{:.1}" fill="{skin}"/>"#,
            x + side * height * 0.19 * girth,
            base - height * 0.68,
            hy - height * 0.03,
            height * 0.085,
            x + side * height * 0.19 * girth,
            base - height * 0.68,
            hy - height * 0.03,
            height * 0.06,
            height * 0.035,
        );
    }
}

/// One person seen from the front, feet on `base`, `height` tall.
///
/// # Complexity
/// O(1).
fn person(svg: &mut String, at: (f64, f64, f64), who: &Character, face: Face, lift: bool) {
    let (x, base, height) = at;
    let r = height * if who.age == Age::Child { 0.22 } else { 0.17 };
    let cy = base - height + r;
    let shirt = SHIRTS
        .get(usize::from(who.shirt) % SHIRTS.len())
        .copied()
        .unwrap_or(INK);
    let skin = SKINS
        .get(usize::from(who.skin) % SKINS.len())
        .copied()
        .unwrap_or(INK);
    let line = (height * 0.03).max(1.2);
    let body_w = height * 0.4 * who.build.girth();
    let _ = write!(
        svg,
        r#"<g class="p" stroke="{INK}" stroke-width="{line:.1}" stroke-linejoin="round" stroke-linecap="round">"#
    );
    limbs(
        svg,
        x,
        base,
        height,
        (shirt, skin),
        (lift, who.build.girth()),
    );
    let _ = write!(
        svg,
        r##"<path d="M{:.1},{:.1} Q{:.1},{:.1} {:.1},{:.1} L{:.1},{:.1} Q{:.1},{:.1} {:.1},{:.1} Z" fill="{shirt}"/><rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" fill="{skin}"/>"##,
        x - body_w / 2.0,
        base - height * 0.28,
        x - body_w / 2.0,
        cy + r * 0.9,
        x - body_w * 0.16,
        cy + r * 1.05,
        x + body_w * 0.16,
        cy + r * 1.05,
        x + body_w / 2.0,
        cy + r * 0.9,
        x + body_w / 2.0,
        base - height * 0.28,
        x - r * 0.28,
        cy + r * 0.7,
        r * 0.56,
        r * 0.5,
    );
    hair_behind(svg, who.hair, x, cy, r, shirt);
    let _ = write!(
        svg,
        r#"<circle cx="{:.1}" cy="{cy:.1}" r="{:.1}" fill="{skin}"/><circle cx="{:.1}" cy="{cy:.1}" r="{:.1}" fill="{skin}"/><circle cx="{x:.1}" cy="{cy:.1}" r="{r:.1}" fill="{skin}"/>"#,
        x - r,
        r * 0.18,
        x + r,
        r * 0.18,
    );
    hair_front(svg, who.hair, x, cy, r, shirt);
    if who.beard {
        let _ = write!(
            svg,
            r##"<path d="M{:.1},{:.1} Q{x:.1},{:.1} {:.1},{:.1} Q{x:.1},{:.1} {:.1},{:.1} Z" fill="#8c8c8c" stroke="none"/>"##,
            x - r * 0.92,
            cy + r * 0.5,
            cy + r * 2.0,
            x + r * 0.92,
            cy + r * 0.5,
            cy + r * 0.4,
            x - r * 0.92,
            cy + r * 0.5,
        );
    }
    features(svg, x, cy, r, face);
    age_marks(svg, who.age, x, cy, r);
    svg.push_str("</g>");
}

/// What shows a child or an old person on the face: rosy cheeks, or lines on the forehead.
///
/// # Complexity
/// O(1).
fn age_marks(svg: &mut String, age: Age, x: f64, cy: f64, r: f64) {
    match age {
        Age::Child => {
            for side in [-1.0, 1.0] {
                let _ = write!(
                    svg,
                    r##"<circle cx="{:.1}" cy="{:.1}" r="{:.1}" fill="#e8806a" fill-opacity="0.55" stroke="none"/>"##,
                    x + side * r * 0.55,
                    cy + r * 0.42,
                    r * 0.17,
                );
            }
        }
        Age::Elder => {
            for n in 0..2 {
                let y = cy - r * (0.5 - 0.12 * f64::from(n));
                let _ = write!(
                    svg,
                    r#"<path d="M{:.1},{y:.1} Q{x:.1},{:.1} {:.1},{y:.1}" fill="none" stroke-width="1.4" opacity="0.6"/>"#,
                    x - r * 0.4,
                    y - r * 0.08,
                    x + r * 0.4,
                );
            }
        }
        Age::Adult => {}
    }
}

/// What of the hair or scarf sits behind the face.
///
/// # Complexity
/// O(1).
fn hair_behind(svg: &mut String, hair: Hair, x: f64, cy: f64, r: f64, scarf: &str) {
    match hair {
        Hair::Long => {
            let _ = write!(
                svg,
                r#"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" rx="{:.1}" fill="{HAIR}"/>"#,
                x - r * 1.12,
                cy - r * 0.6,
                r * 2.24,
                r * 2.3,
                r * 0.5,
            );
        }
        Hair::Scarf => {
            let _ = write!(
                svg,
                r##"<path d="M{:.1},{:.1} Q{:.1},{:.1} {x:.1},{:.1} Q{:.1},{:.1} {:.1},{:.1} L{:.1},{:.1} Q{x:.1},{:.1} {:.1},{:.1} Z" fill="{scarf}"/>"##,
                x - r * 1.25,
                cy + r * 1.4,
                x - r * 1.4,
                cy - r * 1.6,
                cy - r * 1.35,
                x + r * 1.4,
                cy - r * 1.6,
                x + r * 1.25,
                cy + r * 1.4,
                x + r * 0.9,
                cy + r * 1.1,
                cy + r * 1.5,
                x - r * 0.9,
                cy + r * 1.1,
            );
        }
        Hair::Short | Hair::Bald => {}
    }
}

/// What of the hair or scarf sits over the face.
///
/// # Complexity
/// O(1).
fn hair_front(svg: &mut String, hair: Hair, x: f64, cy: f64, r: f64, scarf: &str) {
    match hair {
        Hair::Short | Hair::Long => {
            let _ = write!(
                svg,
                r#"<path d="M{:.1},{:.1} A{r:.1},{r:.1} 0 0 1 {:.1},{:.1} Q{x:.1},{:.1} {:.1},{:.1} Z" fill="{HAIR}"/>"#,
                x - r,
                cy - r * 0.1,
                x + r,
                cy - r * 0.1,
                cy - r * 0.42,
                x - r,
                cy - r * 0.1,
            );
        }
        Hair::Scarf => {
            let _ = write!(
                svg,
                r#"<path d="M{:.1},{:.1} A{r:.1},{r:.1} 0 0 1 {:.1},{:.1} Q{x:.1},{:.1} {:.1},{:.1} Z" fill="{scarf}"/>"#,
                x - r * 1.02,
                cy - r * 0.1,
                x + r * 1.02,
                cy - r * 0.1,
                cy - r * 0.5,
                x - r * 1.02,
                cy - r * 0.1,
            );
        }
        Hair::Bald => {}
    }
}

/// Eyes, brows and mouth for a face of radius `r` centred at `(x, cy)`, and tears if it cries.
///
/// # Complexity
/// O(1).
fn features(svg: &mut String, x: f64, cy: f64, r: f64, face: Face) {
    let eye = r * 0.11;
    for side in [-1.0_f64, 1.0] {
        let ex = x + side * r * 0.4;
        let ey = cy + r * 0.12;
        let (inner, outer) = match face {
            Face::Sad => (-0.34, 0.0),
            Face::Angry => (0.3, -0.05),
            Face::Afraid => (-0.5, -0.5),
            Face::Calm | Face::Happy => (-0.2, -0.2),
        };
        let _ = write!(
            svg,
            r##"<circle cx="{ex:.1}" cy="{ey:.1}" r="{:.1}" fill="#ffffff" stroke-width="{:.1}"/><circle cx="{ex:.1}" cy="{:.1}" r="{eye:.1}" fill="{INK}" stroke="none"/><line x1="{:.1}" y1="{:.1}" x2="{:.1}" y2="{:.1}" stroke-width="{:.1}"/>"##,
            eye * 1.5,
            (r * 0.02).max(1.0),
            ey + if face == Face::Sad { eye * 0.25 } else { 0.0 },
            x + side * r * 0.14,
            cy + r * (inner - 0.04),
            x + side * r * 0.64,
            cy + r * (outer - 0.04),
            (r * 0.05).max(1.2),
        );
        if face == Face::Sad {
            let _ = write!(
                svg,
                r##"<ellipse cx="{:.1}" cy="{:.1}" rx="{eye:.1}" ry="{:.1}" fill="#8cc4e8" stroke="none"/>"##,
                ex + side * r * 0.05,
                cy + r * 0.52,
                eye * 2.4,
            );
        }
    }
    let my = cy + r * 0.62;
    let w = r * 0.3;
    let mouth = match face {
        Face::Calm => format!("M{:.1},{my:.1} L{:.1},{my:.1}", x - w, x + w),
        Face::Sad | Face::Angry => {
            format!(
                "M{:.1},{:.1} Q{x:.1},{:.1} {:.1},{:.1}",
                x - w,
                my + r * 0.08,
                my - r * 0.14,
                x + w,
                my + r * 0.08
            )
        }
        Face::Happy => {
            format!(
                "M{:.1},{:.1} Q{x:.1},{:.1} {:.1},{:.1}",
                x - w,
                my - r * 0.04,
                my + r * 0.3,
                x + w,
                my - r * 0.04
            )
        }
        Face::Afraid => format!(
            "M{:.1},{my:.1} a{:.1},{:.1} 0 1 0 {:.1},0 a{:.1},{:.1} 0 1 0 {:.1},0",
            x - w * 0.5,
            w * 0.5,
            r * 0.16,
            w,
            w * 0.5,
            r * 0.16,
            -w,
        ),
    };
    let fill = if face == Face::Afraid { INK } else { "none" };
    let _ = write!(
        svg,
        r#"<path d="{mouth}" fill="{fill}" stroke-width="{:.1}"/>"#,
        (r * 0.05).max(1.2)
    );
}

/// Rows of people, the far ones small and the near ones large, drawn far to near.
///
/// # Complexity
/// O(r w) for r rows of at most w people.
fn crowd(svg: &mut String, rows: u32, face: Face, seed: u64) {
    let rows = rows.clamp(1, 12);
    let mut dice = Dice(7 ^ seed);
    for row in 0..rows {
        let depth = f64::from(row) / f64::from(rows.max(2) - 1).max(1.0);
        let height = 60.0 + 260.0 * depth * depth;
        let base = HORIZON + 40.0 + (HEIGHT - HORIZON - 40.0) * depth.powf(1.4);
        let step = height * 0.42;
        let mut x = -step * 0.3;
        while x < WIDTH + step {
            let look = (dice.next() * 100.0) as u8;
            let who = Character {
                skin: look % 3,
                shirt: look % 6,
                hair: if look.is_multiple_of(7) {
                    Hair::Scarf
                } else {
                    Hair::Short
                },
                age: if look.is_multiple_of(5) {
                    Age::Child
                } else {
                    Age::Adult
                },
                build: match look % 3 {
                    0 => Build::Slim,
                    1 => Build::Average,
                    _ => Build::Stout,
                },
                ..Character::default()
            };
            let jitter = (dice.next() - 0.5) * step * 0.3;
            let tall = height * who.age.stature();
            person(svg, (x + jitter, base, tall), &who, face, false);
            x += step;
        }
    }
}

/// One big face, a little different in place, size and tilt every time.
///
/// # Complexity
/// O(1).
fn close(svg: &mut String, who: &Character, face: Face, seed: u64) {
    let mut dice = Dice(seed ^ 0x99);
    let (dx, size, tilt) = (
        (dice.next() - 0.5) * 120.0,
        1350.0 + dice.next() * 300.0,
        (dice.next() - 0.5) * 12.0,
    );
    let _ = write!(
        svg,
        r#"<g transform="rotate({tilt:.1} {:.0} {:.0})">"#,
        WIDTH / 2.0,
        HEIGHT * 0.5
    );
    person(
        svg,
        (WIDTH / 2.0 + dx, HEIGHT + 260.0, size),
        who,
        face,
        false,
    );
    svg.push_str("</g>");
}

/// One small figure far off, maybe melting into a puddle.
///
/// # Complexity
/// O(1).
fn lone(svg: &mut String, who: &Character, look: Look, seed: u64) -> (f64, f64, f64) {
    let mut dice = Dice(seed ^ 0x33);
    let (x, mut base) = (
        WIDTH * (0.2 + 0.6 * dice.next()),
        HORIZON + 100.0 + dice.next() * 120.0,
    );
    // A figure holding something up stands lower and larger, so the thing is clear of the captions.
    let height = if look.lift {
        base = 940.0 + dice.next() * 20.0;
        360.0
    } else if look.melting {
        130.0
    } else {
        300.0
    };
    let height = height * who.age.stature();
    if look.melting {
        let _ = write!(
            svg,
            r##"<ellipse cx="{x}" cy="{base}" rx="120" ry="22" fill="#f3e6d2" stroke="{INK}" stroke-width="3"/>"##
        );
    } else if look.setting == Setting::Sea {
        // Nobody stands on open water: a figure at sea sits in a small boat.
        let _ = write!(
            svg,
            r##"<path d="M{:.0},{:.0} L{:.0},{:.0} L{:.0},{:.0} L{:.0},{:.0} Z" fill="#8a5a34" stroke="{INK}" stroke-width="4" stroke-linejoin="round"/>"##,
            x - 150.0,
            base - 20.0,
            x + 150.0,
            base - 20.0,
            x + 100.0,
            base + 28.0,
            x - 100.0,
            base + 28.0,
        );
    }
    person(svg, (x, base, height), who, look.face, look.lift);
    (x, base, height)
}

/// Draws the things the narration names, each where it belongs: held up in the raised hand of
/// the figure, on the ground beside them, or in the air. A thing that cannot be where the
/// picture is (a fish on dry land) is left out rather than drawn wrong.
///
/// # Complexity
/// O(t) for t things, at most two.
fn keep_things(
    svg: &mut String,
    things: &[Kept<'_>],
    (shot, setting): (Shot, Setting),
    anchor: Option<(f64, f64, f64, bool)>,
    seed: u64,
) {
    let mut dice = Dice(seed ^ 0x5a);
    let wet = matches!(setting, Setting::Sea | Setting::Ice);
    for (n, thing) in things.iter().enumerate() {
        let (mut place, spot) = (thing.place, f64::from(n as u32));
        let (x, y, scale) = match (place, shot, anchor) {
            (Place::Held, Shot::Lone { .. }, Some((x, base, height, true))) => {
                let (hx, hy) = hand(x, base, height, 1.0, true);
                let scale = height * 0.4 / 100.0;
                (hx - 50.0 * scale, hy - 50.0 * scale, scale)
            }
            (Place::Held, Shot::Close, _) => {
                (WIDTH / 2.0 - 140.0 + spot * 40.0, HEIGHT - 330.0, 2.8)
            }
            (Place::Air, _, _) => (
                WIDTH * (0.12 + 0.6 * dice.next()),
                150.0 + dice.next() * 160.0,
                1.3,
            ),
            (_, Shot::Close, _) => continue,
            _ => {
                place = Place::Ground;
                let near = anchor
                    .map_or(WIDTH * (0.25 + 0.4 * dice.next()), |(x, _, height, _)| {
                        x + height * (0.45 + 0.3 * spot)
                    });
                (near - 80.0, HORIZON + 130.0 + dice.next() * 90.0, 1.6)
            }
        };
        // Things that belong in water are never drawn on dry ground, and nothing lies on the sea.
        if place == Place::Ground
            && ((!thing.on_land && !wet) || (setting == Setting::Sea && thing.on_land))
        {
            continue;
        }
        let _ = write!(
            svg,
            r#"<g transform="translate({x:.0} {y:.0}) scale({scale:.2})" stroke="{INK}" stroke-width="3" stroke-linejoin="round" stroke-linecap="round">{}</g>"#,
            thing.art
        );
    }
}

/// How a lone figure looks and where it is.
#[derive(Clone, Copy)]
struct Look {
    /// The face.
    face: Face,
    /// Whether the figure melts into a puddle.
    melting: bool,
    /// The place, which decides whether the figure stands or sits in a boat.
    setting: Setting,
    /// Whether the figure holds something up in a raised hand.
    lift: bool,
}

/// A fishing rod held in the hand of the figure at (`x`, `base`) of `height`, its line running
/// down to the water or the ice hole.
///
/// # Complexity
/// O(1).
fn rod_in_hand(svg: &mut String, x: f64, base: f64, height: f64) {
    let (hx, hy) = hand(x, base, height, 1.0, false);
    let (tx, ty) = (hx + height * 0.45, hy - height * 0.75);
    let _ = write!(
        svg,
        r#"<g stroke="{INK}" stroke-linecap="round" fill="none"><line x1="{hx:.0}" y1="{hy:.0}" x2="{tx:.0}" y2="{ty:.0}" stroke-width="5"/><line x1="{tx:.0}" y1="{ty:.0}" x2="{lx:.0}" y2="{ly:.0}" stroke-width="2"/></g>"#,
        lx = tx + 10.0,
        ly = base + 10.0,
    );
}

/// Slanting rain over everything.
///
/// # Complexity
/// O(1): a fixed number of streaks.
fn rain(svg: &mut String, seed: u64) {
    let mut dice = Dice(11 ^ seed);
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
