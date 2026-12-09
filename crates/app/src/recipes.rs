//! Things the 3D program does not have, built from basic shapes by the agent.
//!
//! A recipe is data: shapes, sizes, places and colours, all bounded. It is never run as code,
//! so whatever the agent writes can at worst look odd. Lengths are whole centimetres, so a
//! recipe compares and saves exactly.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::entities::tokens;

/// Most parts in one recipe.
pub const MOST_PARTS: usize = 24;
/// Longest side of a part, in centimetres.
pub const BIGGEST: i32 = 240;
/// Furthest a part's centre is from the middle sideways, in centimetres.
pub const WIDE: i32 = 130;
/// Highest a part's centre may be, in centimetres.
pub const HIGH: i32 = 260;
/// Most new things the agent builds for one draft.
pub const NEW_PER_DRAFT: usize = 4;

/// What a part looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    /// Width, depth and height.
    Box,
    /// Upright; width is the diameter, height the length.
    Cylinder,
    /// Upright and pointed; width is the base's diameter.
    Cone,
    /// A sphere; width is the diameter.
    Ball,
}

impl Shape {
    /// The shape named by `text`.
    ///
    /// # Complexity
    /// O(1).
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_lowercase().as_str() {
            "box" | "cube" | "block" => Some(Self::Box),
            "cylinder" | "tube" | "rod" => Some(Self::Cylinder),
            "cone" => Some(Self::Cone),
            "ball" | "sphere" => Some(Self::Ball),
            _ => None,
        }
    }
}

/// One shape in a thing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Part {
    /// Which shape.
    pub shape: Shape,
    /// Width, depth, height in centimetres.
    pub size: [i32; 3],
    /// The centre: sideways, depth, height, in centimetres. The thing stands on height 0.
    pub at: [i32; 3],
    /// Red, green and blue.
    pub colour: [u8; 3],
    /// Degrees leaning sideways.
    pub tilt: i32,
}

/// A thing made of parts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recipe {
    /// The words that name it, lower case, so a line that says one of them can show it.
    #[serde(default)]
    pub words: Vec<String>,
    /// What it is made of.
    #[serde(default)]
    pub parts: Vec<Part>,
}

/// The things of one film, by name.
pub type Recipes = BTreeMap<String, Recipe>;

impl Recipe {
    /// The recipe with every number inside its bounds and at most [`MOST_PARTS`] parts.
    ///
    /// # Complexity
    /// O(p) for p parts.
    #[must_use]
    pub fn cleaned(mut self) -> Self {
        self.parts.truncate(MOST_PARTS);
        for part in &mut self.parts {
            part.size = part.size.map(|s| s.clamp(1, BIGGEST));
            part.at = [
                part.at[0].clamp(-WIDE, WIDE),
                part.at[1].clamp(-WIDE, WIDE),
                part.at[2].clamp(0, HIGH),
            ];
            part.tilt = part.tilt.clamp(-90, 90);
        }
        self.words.truncate(8);
        self
    }
}

/// Whether `name` is the name of a built thing: `c_` and up to 21 letters, digits or `_`.
///
/// # Complexity
/// O(n) in the length of the name.
pub fn is_built(name: &str) -> bool {
    name.strip_prefix("c_").is_some_and(|rest| {
        (1..=21).contains(&rest.len())
            && rest
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    })
}

/// The name a thing is built under, from its English name or else its own: up to three words.
///
/// # Complexity
/// O(n) in the length of the names.
pub fn name_for(english: &str, own: &str) -> Option<String> {
    let words = |text: &str| -> Vec<String> {
        tokens(text)
            .into_iter()
            .filter(|w| w.is_ascii())
            .take(3)
            .collect()
    };
    let mut parts = words(english);
    if parts.is_empty() {
        parts = words(own);
    }
    let name: String = format!("c_{}", parts.join("_")).chars().take(23).collect();
    is_built(&name).then_some(name)
}

/// What the agent is told to build a thing.
///
/// # Complexity
/// O(1).
pub fn instructions() -> String {
    "You design one simple 3D model out of basic shapes for a short explainer film. Answer with \
     JSON only: {\"parts\": [...]}. Each part has 'shape' (box, cylinder, cone or ball), 'size' \
     [width, depth, height] in centimetres, 'at' [sideways, depth, height] the centre of the \
     part in centimetres, 'colour' [red, green, blue] 0 to 255, and 'tilt' degrees to lean it \
     sideways. The model stands on the ground at height 0, faces the viewer, and is about 150 \
     to 200 centimetres tall in all; sideways stays within -120 to 120. For a cylinder and a \
     cone the width is the diameter and the height is the length, standing upright; for a ball \
     the width is the diameter. Use 4 to 16 parts, the real colours and the real proportions, \
     so a person knows at once what it is. Put parts on top of each other: a part's centre \
     height is half its height above where it rests. Example, a stool: seat cylinder size \
     [60,60,8] at [0,0,80] colour [150,104,66]; three legs cylinder size [8,8,80] at \
     [-20,0,40], [20,0,40] and [0,15,40]. Do not copy the example."
        .to_owned()
}

/// The shape the agent's answer must have.
///
/// # Complexity
/// O(1).
pub fn schema() -> Value {
    let three = |kind: &str| {
        json!({ "type": "array", "minItems": 3, "maxItems": 3,
        "items": { "type": kind } })
    };
    let part = json!({ "type": "object",
        "required": ["shape", "size", "at", "colour", "tilt"],
        "properties": {
            "shape": { "enum": ["box", "cylinder", "cone", "ball"] },
            "size": three("integer"), "at": three("integer"), "colour": three("integer"),
            "tilt": { "type": "integer" } } });
    json!({ "type": "object", "required": ["parts"], "properties": {
        "parts": { "type": "array", "minItems": 2, "maxItems": MOST_PARTS, "items": part } } })
}

/// The numbers of a JSON array of three, each a whole number.
///
/// # Complexity
/// O(1).
fn three(value: Option<&Value>) -> Option<[i64; 3]> {
    let list = value?.as_array()?;
    let at = |n: usize| list.get(n)?.as_f64().map(|f| f.round() as i64);
    Some([at(0)?, at(1)?, at(2)?])
}

/// A number held to what an `i32` can carry.
///
/// # Complexity
/// O(1).
fn small(n: i64) -> i32 {
    i32::try_from(n.clamp(-10_000, 10_000)).unwrap_or(0)
}

/// The agent's answer as a recipe for something called `name` or `english`, made safe: parts
/// it did not describe properly are left out, and it needs at least two.
///
/// # Complexity
/// O(n) in the size of the answer.
pub fn read(answer: &str, name: &str, english: &str) -> Result<Recipe, String> {
    let found: Value =
        serde_json::from_str(answer).map_err(|_| "the agent did not answer with JSON")?;
    let parts: Vec<Part> = found
        .get("parts")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|one| {
            let [width, depth, height] = three(one.get("size"))?;
            let [x, y, z] = three(one.get("at"))?;
            let [red, green, blue] = three(one.get("colour"))?;
            Some(Part {
                shape: Shape::parse(one.get("shape")?.as_str()?)?,
                size: [small(width), small(depth), small(height)],
                at: [small(x), small(y), small(z)],
                colour: [red, green, blue].map(|c| u8::try_from(c.clamp(0, 255)).unwrap_or(0)),
                tilt: small(
                    one.get("tilt")
                        .and_then(Value::as_f64)
                        .map_or(0, |t| t.round() as i64),
                ),
            })
        })
        .collect();
    if parts.len() < 2 {
        return Err("the agent drew too little of it".to_owned());
    }
    let words: Vec<String> = tokens(english).into_iter().chain(tokens(name)).collect();
    Ok(Recipe { words, parts }.cleaned())
}

/// The things built so far, kept as one file each.
#[derive(Debug, Clone)]
pub struct Library {
    dir: PathBuf,
}

impl Library {
    /// The library kept in `dir`, which need not exist yet.
    ///
    /// # Complexity
    /// O(1).
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// The recipe kept as `name`, if there is one.
    ///
    /// # Complexity
    /// O(p) for the parts of the recipe.
    pub fn get(&self, name: &str) -> Option<Recipe> {
        if !is_built(name) {
            return None;
        }
        let text = std::fs::read_to_string(self.dir.join(format!("{name}.json"))).ok()?;
        serde_json::from_str::<Recipe>(&text)
            .ok()
            .map(Recipe::cleaned)
    }

    /// Keeps `recipe` as `name`.
    ///
    /// # Complexity
    /// O(p) for the parts of the recipe.
    pub fn put(&self, name: &str, recipe: &Recipe) -> Result<(), String> {
        if !is_built(name) {
            return Err("that name cannot be kept".to_owned());
        }
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        let text = serde_json::to_vec(recipe).map_err(|e| e.to_string())?;
        sanggar_media::file::write_atomically(&self.dir.join(format!("{name}.json")), &text)
            .map_err(|e| e.to_string())
    }

    /// The names of kept things that `text` mentions, in the order of the files.
    ///
    /// # Complexity
    /// O(f p + w) for f kept things of p parts and w words of the text.
    pub fn mentioned(&self, text: &str) -> Vec<String> {
        let said: Vec<String> = tokens(text);
        let mut names: Vec<String> = std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let file = entry.file_name().to_string_lossy().into_owned();
                file.strip_suffix(".json").map(str::to_owned)
            })
            .filter(|name| is_built(name))
            .collect();
        names.sort();
        names.retain(|name| {
            self.get(name)
                .is_some_and(|r| r.words.iter().any(|w| said.contains(w)))
        });
        names
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hammer() -> String {
        json!({ "parts": [
            { "shape": "cylinder", "size": [6, 6, 90], "at": [0, 0, 45], "colour": [146, 104, 66], "tilt": 0 },
            { "shape": "box", "size": [40, 12, 14], "at": [0, 0, 97], "colour": [120, 120, 130], "tilt": 0 },
        ] })
        .to_string()
    }

    #[test]
    fn an_answer_becomes_a_bounded_recipe() {
        let recipe = read(&hammer(), "palu", "hammer").unwrap();
        assert_eq!(recipe.parts.len(), 2);
        assert_eq!(recipe.parts[1].shape, Shape::Box);
        assert_eq!(recipe.words, ["hammer", "palu"]);
        let wild = json!({ "parts": [
            { "shape": "ball", "size": [9000, -5, 0], "at": [999, -999, 9999], "colour": [300, -1, 5.6], "tilt": 400 },
            { "shape": "dragon", "size": [1, 1, 1], "at": [0, 0, 0], "colour": [0, 0, 0], "tilt": 0 },
            { "shape": "box", "size": [1, 1], "at": [0, 0, 0], "colour": [0, 0, 0], "tilt": 0 },
            { "shape": "cone", "size": [10, 10, 10], "at": [0, 0, 5], "colour": [1, 2, 3], "tilt": 0 },
        ] })
        .to_string();
        let recipe = read(&wild, "x", "").unwrap();
        assert_eq!(
            recipe.parts.len(),
            2,
            "an unknown shape and a short size are left out"
        );
        let ball = recipe.parts[0].clone();
        assert_eq!(ball.size, [BIGGEST, 1, 1]);
        assert_eq!(ball.at, [WIDE, -WIDE, HIGH]);
        assert_eq!(ball.colour, [255, 0, 6]);
        assert_eq!(ball.tilt, 90);
        assert!(read("nope", "a", "").is_err());
        assert!(read(r#"{"parts":[]}"#, "a", "").is_err());
    }

    #[test]
    fn too_many_parts_are_cut() {
        let part = json!({ "shape": "box", "size": [1, 1, 1], "at": [0, 0, 0], "colour": [0, 0, 0], "tilt": 0 });
        let many = json!({ "parts": vec![part; 40] }).to_string();
        assert_eq!(read(&many, "a", "").unwrap().parts.len(), MOST_PARTS);
    }

    #[test]
    fn names_are_plain_and_bounded() {
        assert_eq!(name_for("hammer", "palu").as_deref(), Some("c_hammer"));
        assert_eq!(name_for("", "Palu Besar").as_deref(), Some("c_palu_besar"));
        assert_eq!(
            name_for("big old wooden hammer", "").as_deref(),
            Some("c_big_old_wooden")
        );
        assert_eq!(name_for("", "日本語"), None);
        assert_eq!(name_for("", ""), None);
        assert!(
            is_built("c_hammer") && !is_built("hammer") && !is_built("c_") && !is_built("c_../x")
        );
        assert!(!is_built(&format!("c_{}", "a".repeat(22))));
    }

    #[test]
    fn a_library_keeps_recipes_and_finds_those_a_line_mentions() {
        let dir = std::env::temp_dir().join(format!("sanggar-recipes-{}", std::process::id()));
        let library = Library::new(dir.join("assets"));
        assert!(library.get("c_hammer").is_none() && library.mentioned("palu").is_empty());
        let recipe = read(&hammer(), "palu", "hammer").unwrap();
        library.put("c_hammer", &recipe).unwrap();
        assert_eq!(library.get("c_hammer"), Some(recipe));
        assert_eq!(library.mentioned("Nuh memukul dengan palu."), ["c_hammer"]);
        assert!(library.mentioned("Nuh menanam pohon.").is_empty());
        assert!(library.put("../escape", &Recipe::default()).is_err());
        assert!(library.get("../escape").is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_agent_is_told_how_to_build_and_what_shape_to_answer_with() {
        assert!(instructions().contains("centimetres"));
        assert!(schema().to_string().contains("cylinder"));
    }
}
