//! Things the 3D program does not have, built from basic shapes by the agent.
//!
//! A recipe is data: shapes, sizes, places and colours, all bounded. It is never run as code,
//! so whatever the agent writes can at worst look odd. Lengths are whole centimetres, so a
//! recipe compares and saves exactly.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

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
/// Most points in the profile of a part.
pub const MOST_POINTS: usize = 20;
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
    /// Turned round the upright axis from a `profile` of (radius, height) points.
    Lathe,
    /// A flat outline of (sideways, height) `profile` points, as deep as the depth.
    Extrude,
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
            "lathe" | "turned" => Some(Self::Lathe),
            "extrude" | "outline" | "flat" => Some(Self::Extrude),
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
    /// Rounding of the edges of a box or outline, in millimetres.
    #[serde(default)]
    pub round: i32,
    /// How rough the surface is, 5 to 100.
    #[serde(default = "plain")]
    pub rough: i32,
    /// How metallic it is, 0 to 100.
    #[serde(default)]
    pub metal: i32,
    /// The points of a lathe or an outline, in centimetres.
    #[serde(default)]
    pub profile: Vec<[i32; 2]>,
}

/// The roughness of a part that says nothing about it.
///
/// # Complexity
/// O(1).
fn plain() -> i32 {
    70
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
    /// The file of a 3D mesh made from a picture, in the library's folder, instead of parts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh: Option<String>,
    /// How long a mesh's longest side is in real life, in centimetres; 0 when not known.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub size_cm: u32,
}

/// Whether a number is zero, so a size nobody told is not written.
///
/// # Complexity
/// O(1).
fn is_zero(n: &u32) -> bool {
    *n == 0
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
            part.round = part.round.clamp(0, 30);
            part.rough = part.rough.clamp(5, 100);
            part.metal = part.metal.clamp(0, 100);
            part.profile.truncate(MOST_POINTS);
            for point in &mut part.profile {
                *point = point.map(|c| c.clamp(-BIGGEST, BIGGEST));
            }
        }
        self.words.truncate(8);
        let kept = self.mesh.take().filter(|file| is_mesh_file(file));
        self.mesh = kept;
        if self.size_cm != 0 {
            self.size_cm = self.size_cm.clamp(3, 3000);
        }
        self
    }
}

/// Whether `file` is the name of a kept mesh: a built thing's name and `.ply`.
///
/// # Complexity
/// O(n) in the length of the name.
pub fn is_mesh_file(file: &str) -> bool {
    file.strip_suffix(".ply").is_some_and(is_built)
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

/// The curated recipes shipped with the studio: they beat anything the agent draws.
const SEEDS: [(&str, &str); 6] = [
    (
        "c_hammer",
        include_str!("../../../helpers/recipes/c_hammer.json"),
    ),
    ("c_saw", include_str!("../../../helpers/recipes/c_saw.json")),
    ("c_axe", include_str!("../../../helpers/recipes/c_axe.json")),
    (
        "c_shovel",
        include_str!("../../../helpers/recipes/c_shovel.json"),
    ),
    (
        "c_bucket",
        include_str!("../../../helpers/recipes/c_bucket.json"),
    ),
    (
        "c_camel",
        include_str!("../../../helpers/recipes/c_camel.json"),
    ),
];

/// The curated recipe called `name`, if there is one.
///
/// # Complexity
/// O(1) lookups and O(p) to read a recipe of p parts.
fn seed(name: &str) -> Option<Recipe> {
    let (_, text) = SEEDS.iter().find(|(n, _)| *n == name)?;
    serde_json::from_str::<Recipe>(text)
        .ok()
        .map(Recipe::cleaned)
}

/// What the agent is told to build a thing.
///
/// # Complexity
/// O(1).
pub fn instructions() -> String {
    format!(
        "You design one 3D model out of basic shapes for a short explainer film. Answer with JSON \
         only: {{\"parts\": [...]}}. Lengths are centimetres. The model stands on the ground at \
         height 0, faces the viewer, is 150 to 220 tall in all and stays within -120 to 120 \
         sideways. Each part has 'shape', 'size' [width, depth, height], 'at' [sideways, depth, \
         height] the CENTRE of the part, 'colour' [red, green, blue] 0 to 255 and 'tilt' degrees. \
         Shapes: box; cylinder and cone (upright, width is the diameter, height the length); \
         ball (width is the diameter); lathe (a 'profile' of [radius, height] points spun round \
         the upright axis: bowls, bottles, pots, vases); extrude (a flat 'profile' outline of \
         [sideways, height] points in order round the shape, size[1] is its thickness: blades, \
         animals seen from the side, signs, leaves; the points are relative to 'at', so give \
         'at' [0,0,0] and the real height in the points). Optional on any part: 'round' (edge \
         rounding in millimetres, 2 to 10), 'rough' (5 shiny to 100 dull), 'metal' (0 to 100). \
         Rules for a good model: 8 to 20 parts; real colours (wood 150,105,60; steel \
         176,182,194; sand 198,156,100); real proportions; a part's centre height is half its \
         own height above where it rests, so parts touch and nothing floats; use an extrude for \
         any curved or pointed silhouette instead of many boxes; add small details such as \
         eyes, bands, handles and shadows-makers. Example, a hammer: {}. Do not copy the \
         example; design what you are asked.",
        SEEDS
            .iter()
            .find(|(n, _)| *n == "c_hammer")
            .map_or("", |(_, text)| text)
    )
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
            "shape": { "enum": ["box", "cylinder", "cone", "ball", "lathe", "extrude"] },
            "size": three("integer"), "at": three("integer"), "colour": three("integer"),
            "tilt": { "type": "integer" }, "round": { "type": "integer" },
            "rough": { "type": "integer" }, "metal": { "type": "integer" },
            "profile": { "type": "array", "maxItems": MOST_POINTS, "items": {
                "type": "array", "minItems": 2, "maxItems": 2, "items": { "type": "integer" } } } } });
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
            let number = |key: &str, otherwise: i64| {
                small(
                    one.get(key)
                        .and_then(Value::as_f64)
                        .map_or(otherwise, |t| t.round() as i64),
                )
            };
            let profile: Vec<[i32; 2]> = one
                .get("profile")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|point| {
                    let pair = point.as_array()?;
                    let at = |n: usize| pair.get(n)?.as_f64().map(|f| small(f.round() as i64));
                    Some([at(0)?, at(1)?])
                })
                .collect();
            let shape = Shape::parse(one.get("shape")?.as_str()?)?;
            // A turned or flat shape without enough points would draw nothing.
            let needs = match shape {
                Shape::Lathe => 2,
                Shape::Extrude => 3,
                _ => 0,
            };
            if profile.len() < needs {
                return None;
            }
            Some(Part {
                shape,
                round: number("round", 0),
                rough: number("rough", 70),
                metal: number("metal", 0),
                profile,
                size: [small(width), small(depth), small(height)],
                at: [small(x), small(y), small(z)],
                colour: [red, green, blue].map(|c| u8::try_from(c.clamp(0, 255)).unwrap_or(0)),
                tilt: number("tilt", 0),
            })
        })
        .collect();
    if parts.len() < 2 {
        return Err("the agent drew too little of it".to_owned());
    }
    let words: Vec<String> = tokens(english).into_iter().chain(tokens(name)).collect();
    Ok(Recipe {
        words,
        parts,
        mesh: None,
        size_cm: 0,
    }
    .cleaned())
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
        if let Some(curated) = seed(name) {
            return Some(curated);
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

    /// Keeps the mesh at `ply` as the thing `name`, which `words` name.
    ///
    /// # Complexity
    /// O(b) in the size of the mesh.
    pub fn put_mesh(
        &self,
        name: &str,
        words: Vec<String>,
        size_cm: u32,
        ply: &Path,
    ) -> Result<(), String> {
        if !is_built(name) {
            return Err("that name cannot be kept".to_owned());
        }
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        let file = format!("{name}.ply");
        std::fs::copy(ply, self.dir.join(&file)).map_err(|e| e.to_string())?;
        // A scan keeps its colour and surface detail in pictures beside the mesh.
        for kind in ["albedo", "normal", "material"] {
            let beside = ply.with_extension(format!("{kind}.png"));
            let kept = self.dir.join(format!("{name}.{kind}.png"));
            if beside.is_file() {
                std::fs::copy(&beside, &kept).map_err(|e| e.to_string())?;
            } else {
                let _ = std::fs::remove_file(&kept);
            }
        }
        let recipe = Recipe {
            words,
            parts: Vec::new(),
            mesh: Some(file),
            size_cm,
        }
        .cleaned();
        self.put(name, &recipe)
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
            .chain(SEEDS.iter().map(|(n, _)| (*n).to_owned()))
            .collect();
        names.sort();
        names.dedup();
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
        let recipe = read(&hammer(), "lentera", "lantern").unwrap();
        assert_eq!(recipe.parts.len(), 2);
        assert_eq!(recipe.parts[1].shape, Shape::Box);
        assert_eq!(recipe.words, ["lantern", "lentera"]);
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
            is_built("c_lantern") && !is_built("hammer") && !is_built("c_") && !is_built("c_../x")
        );
        assert!(!is_built(&format!("c_{}", "a".repeat(22))));
    }

    #[test]
    fn a_library_keeps_recipes_and_finds_those_a_line_mentions() {
        let dir = std::env::temp_dir().join(format!("sanggar-recipes-{}", std::process::id()));
        let library = Library::new(dir.join("assets"));
        assert!(library.get("c_lantern").is_none() && library.mentioned("lentera").is_empty());
        let recipe = read(&hammer(), "lentera", "lantern").unwrap();
        library.put("c_lantern", &recipe).unwrap();
        assert_eq!(library.get("c_lantern"), Some(recipe));
        assert_eq!(library.mentioned("Nuh membawa lentera."), ["c_lantern"]);
        assert!(library.mentioned("Nuh menanam pohon.").is_empty());
        assert!(library.put("../escape", &Recipe::default()).is_err());
        assert!(library.get("../escape").is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn curated_recipes_are_there_from_the_start_and_found_by_either_language() {
        let library = Library::new(std::env::temp_dir().join("sanggar-no-such-assets"));
        for (name, word) in [
            ("c_hammer", "palu"),
            ("c_saw", "gergaji"),
            ("c_camel", "unta"),
            ("c_axe", "axe"),
        ] {
            let recipe = library.get(name).unwrap();
            assert!(
                recipe.parts.len() >= 3 && recipe.clone().cleaned() == recipe,
                "{name}"
            );
            assert_eq!(
                library.mentioned(&format!("ada {word} di sini")),
                [name],
                "{word}"
            );
        }
        assert!(
            SEEDS
                .iter()
                .all(|(n, _)| is_built(n) && library.get(n).is_some())
        );
        assert!(
            SEEDS.iter().any(|(_, text)| text.contains("\"extrude\"")),
            "outlines are used"
        );
    }

    #[test]
    fn the_agent_is_told_how_to_build_and_what_shape_to_answer_with() {
        assert!(instructions().contains("centimetres"));
        assert!(schema().to_string().contains("cylinder"));
    }

    #[test]
    fn a_scan_keeps_its_baked_pictures_beside_the_mesh_and_a_plain_mesh_drops_old_ones() {
        let dir = std::env::temp_dir().join(format!("sanggar-baked-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let ply = dir.join("in.ply");
        std::fs::write(&ply, "ply\n").unwrap();
        std::fs::write(dir.join("in.albedo.png"), "a").unwrap();
        std::fs::write(dir.join("in.normal.png"), "n").unwrap();
        std::fs::write(dir.join("in.material.png"), "m").unwrap();
        let library = Library::new(dir.join("assets"));
        library.put_mesh("c_bike", vec![], 200, &ply).unwrap();
        assert!(dir.join("assets/c_bike.albedo.png").is_file());
        assert!(dir.join("assets/c_bike.normal.png").is_file());
        assert!(dir.join("assets/c_bike.material.png").is_file());
        std::fs::remove_file(dir.join("in.albedo.png")).unwrap();
        std::fs::remove_file(dir.join("in.normal.png")).unwrap();
        library.put_mesh("c_bike", vec![], 200, &ply).unwrap();
        assert!(!dir.join("assets/c_bike.albedo.png").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_kept_mesh_is_a_recipe_with_a_file_and_only_plain_file_names_pass() {
        let dir = std::env::temp_dir().join(format!("sanggar-mesh-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ply = dir.join("in.ply");
        std::fs::write(&ply, "ply\n").unwrap();
        let library = Library::new(dir.join("assets"));
        library
            .put_mesh("c_unta", vec!["unta".into()], 220, &ply)
            .unwrap();
        let kept = library.get("c_unta").unwrap();
        assert_eq!(kept.mesh.as_deref(), Some("c_unta.ply"));
        assert_eq!(kept.size_cm, 220);
        assert!(dir.join("assets/c_unta.ply").is_file());
        assert!(is_mesh_file("c_unta.ply"));
        for bad in ["../c_unta.ply", "c_unta.png", "unta.ply", "/etc/passwd.ply"] {
            assert!(!is_mesh_file(bad), "{bad}");
        }
        let wild = Recipe {
            mesh: Some("../../secret.ply".into()),
            size_cm: 99_999,
            ..Recipe::default()
        }
        .cleaned();
        assert_eq!((wild.mesh, wild.size_cm), (None, 3000));
        let _ = std::fs::remove_dir_all(dir);
    }
}
