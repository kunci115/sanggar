//! The ladder of sources for a thing a film needs. Cheapest first: a model the studio already
//! has, a ready-made model (the Kenney and Quaternius packs on this Mac, then Sketchfab), and
//! only when none is good enough is the thing drawn from a reference picture as a recipe (see
//! [`crate::recipe`]). A person may force one rung with `--source`.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde_json::{Value, json};

/// The score from which a ready-made model is used. Lower than that and it is drawn instead,
/// because a wrong model is worse than a plain one.
pub const MODEL_SCORE: u64 = 60;
/// The score from which a model chosen by its file name alone is used. Higher, because a name
/// says little: a street lamp of the pack is a modern one, not a Javanese cast-iron one.
pub const PACK_SCORE: u64 = 85;
/// The most faces a downloaded model may have: a street holds many copies of it.
pub const MOST_FACES: u64 = 80_000;

/// Which rungs of the ladder may be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Every rung, cheapest first.
    Auto,
    /// Only what the studio already has.
    Library,
    /// The studio, then ready-made models; never a drawn recipe.
    Models,
    /// Skip the ready-made rungs and draw it from a reference.
    Recipe,
}

impl Source {
    /// The source named by a person, `None` when it is not one of the four.
    ///
    /// # Complexity
    /// O(1).
    pub fn parse(word: &str) -> Option<Self> {
        match word.trim().to_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "library" => Some(Self::Library),
            "models" => Some(Self::Models),
            "recipe" => Some(Self::Recipe),
            _ => None,
        }
    }

    /// Whether the studio's own models may be used.
    ///
    /// # Complexity
    /// O(1).
    pub fn library(self) -> bool {
        self != Self::Recipe
    }

    /// Whether ready-made models from packs and Sketchfab may be used.
    ///
    /// # Complexity
    /// O(1).
    pub fn ready_made(self) -> bool {
        matches!(self, Self::Auto | Self::Models)
    }

    /// Whether the thing may be drawn from a reference when nothing else fits.
    ///
    /// # Complexity
    /// O(1).
    pub fn recipe(self) -> bool {
        matches!(self, Self::Auto | Self::Recipe)
    }
}

/// The folder in the studio library that already holds the thing `what` names: its
/// `object.json` has a name equal to, or inside, the words of the request (or the other way
/// round).
///
/// # Complexity
/// O(f) for f folders of the library.
pub fn library_find(library: &Path, what: &str) -> Option<PathBuf> {
    let want = crate::recipe::search_words(what).to_lowercase();
    std::fs::read_dir(library)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .find(|folder| {
            let name = std::fs::read_to_string(folder.join("object.json"))
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                .and_then(|v| v.get("name")?.as_str().map(str::to_lowercase));
            name.is_some_and(|n| {
                !n.is_empty() && !want.is_empty() && (want.contains(&n) || n.contains(&want))
            })
        })
}

/// Every model file of the packs under `assets` (Kenney and Quaternius), one per file name, in
/// name order.
///
/// # Complexity
/// O(n log n) for n files under the packs.
pub fn pack_files(assets: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    let mut folders: Vec<PathBuf> = ["kenney", "quaternius"]
        .iter()
        .map(|pack| assets.join(pack))
        .collect();
    while let Some(folder) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for path in entries.flatten().map(|e| e.path()) {
            if path.is_dir() {
                folders.push(path);
            } else if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("glb"))
            {
                found.push(path);
            }
        }
    }
    found.sort_by(|a, b| a.file_name().cmp(&b.file_name()).then(a.cmp(b)));
    found.dedup_by(|a, b| a.file_name() == b.file_name());
    found.truncate(2000);
    found
}

/// The words that ask an agent to choose among model file names.
pub const PACK_SKILL: &str = "You choose a ready-made 3D model for a film from a numbered \
list of file names. Pick the one that is the thing asked for (a taxi for a taxi; a tree for a \
tree), or answer -1 when no name is that thing. Score 0 to 100 for how well it fits: 100 is \
exactly the thing, 60 is the right kind of thing, anything less is a guess. Never pick a \
thing that is only similar (a bus for a becak).";

/// The words that ask an agent that can see to choose among model thumbnails.
pub const MODEL_PICK_SKILL: &str = "You choose a ready-made 3D model for a film from numbered \
thumbnails. Pick the one that shows that very thing, alone, in a simple low-poly or stylised \
look that sits next to plain box buildings. Reject realistic scans, scenes of many objects, \
characters holding it, and anything that is only similar. Reject a model that carries \
readable words, a logo or the badge of a named organisation, city or country (a barrier \
lettered with a foreign police force): the film may be of another country. Score 0 to 100: 100 is exactly the \
thing in the right style, 60 is usable, below that is a guess. Answer -1 with score 0 when \
none is usable.";

/// The words that ask for the size of a thing.
pub const SIZE_SKILL: &str = "Give the typical real size of the thing in metres: its \
length (longest horizontal side), width and height. Answer with numbers only.";

/// The JSON schema of a size.
///
/// # Complexity
/// O(1).
pub fn size_schema() -> Value {
    json!({"type": "object", "additionalProperties": false, "required": ["length", "width", "height"],
        "properties": {"length": {"type": "number"}, "width": {"type": "number"}, "height": {"type": "number"}}})
}

/// The size an agent answered as `[length, width, height]`, kept between 0.2 and 200 m so a
/// wild answer cannot make a giant or a speck.
///
/// # Complexity
/// O(1).
pub fn clean_size(answer: &Value) -> Option<[f64; 3]> {
    let part = |key: &str| {
        answer
            .get(key)?
            .as_f64()
            .filter(|v| v.is_finite() && *v > 0.0)
    };
    let (l, w, h) = (part("length")?, part("width")?, part("height")?);
    Some([l, w, h].map(|v| v.clamp(0.2, 200.0)))
}

/// A model found on Sketchfab.
#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    /// Its identifier at the source.
    pub uid: String,
    /// Its title.
    pub name: String,
    /// The address of a thumbnail.
    pub thumb: String,
    /// The page that shows it.
    pub page: String,
    /// Its licence, as the source names it.
    pub licence: String,
    /// How many faces it has.
    pub faces: u64,
}

/// The models in an answer of the Sketchfab search that may be downloaded and are light enough.
///
/// # Complexity
/// O(r) for r results.
pub fn models_found(answer: &Value) -> Vec<Model> {
    answer
        .get("results")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|m| {
            let faces = m.get("faceCount").and_then(Value::as_u64).unwrap_or(0);
            // The smallest thumbnail that is still at least 400 px wide.
            let mut images: Vec<&Value> = m
                .pointer("/thumbnails/images")?
                .as_array()?
                .iter()
                .collect();
            images.sort_by_key(|i| i.get("width").and_then(Value::as_u64).unwrap_or(0));
            let thumb = images
                .iter()
                .find(|i| i.get("width").and_then(Value::as_u64).unwrap_or(0) >= 400)
                .or(images.last())?
                .get("url")?
                .as_str()?;
            let uid = m.get("uid")?.as_str()?;
            (m.get("isDownloadable") != Some(&Value::Bool(false)) && faces <= MOST_FACES).then(
                || Model {
                    uid: uid.to_owned(),
                    name: m
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned(),
                    thumb: thumb.to_owned(),
                    page: format!("https://sketchfab.com/3d-models/{uid}"),
                    licence: m
                        .pointer("/license/label")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned(),
                    faces,
                },
            )
        })
        .collect()
}

/// The HTTP client of the ladder.
///
/// # Complexity
/// O(1).
fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .http_status_as_error(false)
        .build()
        .into()
}

/// The identity sent to the sources that ask for one.
const CLIENT: &str = "SanggarStudio/0.1 (local film tool)";

/// The searches to try for `what`, longest first: Sketchfab wants every word to match, so a long
/// description finds nothing while its last two or three words find what is meant. The last words
/// are the thing itself ("street lamp"); the first are its looks.
///
/// # Complexity
/// O(w) for w words.
pub fn search_phrases(what: &str) -> Vec<String> {
    let described = crate::recipe::search_words(what);
    let head = described.split(" with ").next().unwrap_or_default();
    let words: Vec<&str> = head
        .split_whitespace()
        .filter(|w| !matches!(*w, "a" | "an" | "the" | "old"))
        .collect();
    let mut phrases: Vec<String> = Vec::new();
    for keep in [words.len().min(3), words.len().min(2)] {
        let from = words.len().saturating_sub(keep);
        let phrase = words.get(from..).unwrap_or_default().join(" ");
        if !phrase.is_empty() && !phrases.contains(&phrase) {
            phrases.push(phrase);
        }
    }
    phrases
}

/// Searches Sketchfab for downloadable models of `what` and saves the thumbnail of each as
/// `model_<n>.jpg` in `folder`, returning the models with their thumbnail files, in order.
///
/// # Complexity
/// O(r + most): one search of r results and up to `most` thumbnail downloads.
pub fn search_sketchfab(
    key: &str,
    what: &str,
    folder: &Path,
    most: usize,
) -> Result<Vec<(Model, PathBuf)>, String> {
    let agent = agent();
    let mut found = Vec::new();
    for phrase in search_phrases(what) {
        let mut got = agent
            .get("https://api.sketchfab.com/v3/search")
            .header("Authorization", format!("Token {key}"))
            .header("User-Agent", CLIENT)
            .query("type", "models")
            .query("q", phrase)
            .query("downloadable", "true")
            .query("count", "12")
            .call()
            .map_err(|e| format!("Sketchfab could not be reached: {e}"))?;
        let text = got.body_mut().read_to_string().map_err(|e| e.to_string())?;
        let answer: Value =
            serde_json::from_str(&text).map_err(|e| format!("Sketchfab answered oddly: {e}"))?;
        if let Some(why) = answer.get("detail").and_then(Value::as_str) {
            return Err(format!("Sketchfab refused: {why}"));
        }
        found = models_found(&answer);
        if !found.is_empty() {
            break;
        }
    }
    let mut saved = Vec::new();
    for model in found {
        if saved.len() >= most {
            break;
        }
        let Ok(mut picture) = agent.get(&model.thumb).header("User-Agent", CLIENT).call() else {
            continue;
        };
        let Ok(bytes) = picture
            .body_mut()
            .with_config()
            .limit(8_000_000)
            .read_to_vec()
        else {
            continue;
        };
        let file = folder.join(format!("model_{}.jpg", saved.len()));
        if picture.status().as_u16() == 200 && std::fs::write(&file, bytes).is_ok() {
            saved.push((model, file));
        }
    }
    Ok(saved)
}

/// Downloads a Sketchfab model as glTF into `folder/model/` and returns the file to load.
///
/// # Complexity
/// O(s) for a download of s bytes (at most 80 MB) and its unpacking.
pub fn download_sketchfab(key: &str, uid: &str, folder: &Path) -> Result<PathBuf, String> {
    let agent = agent();
    let mut got = agent
        .get(format!(
            "https://api.sketchfab.com/v3/models/{uid}/download"
        ))
        .header("Authorization", format!("Token {key}"))
        .header("User-Agent", CLIENT)
        .call()
        .map_err(|e| format!("the model could not be requested: {e}"))?;
    let text = got.body_mut().read_to_string().map_err(|e| e.to_string())?;
    let answer: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let url = answer
        .pointer("/gltf/url")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            format!(
                "no download offered: {}",
                answer.get("detail").and_then(Value::as_str).unwrap_or("")
            )
        })?;
    let mut zip = agent
        .get(url)
        .call()
        .map_err(|e| format!("the model could not be fetched: {e}"))?;
    let bytes = zip
        .body_mut()
        .with_config()
        .limit(80_000_000)
        .read_to_vec()
        .map_err(|e| e.to_string())?;
    let (archive, target) = (folder.join("model.zip"), folder.join("model"));
    std::fs::write(&archive, bytes).map_err(|e| e.to_string())?;
    let status = Command::new("unzip")
        .args(["-oq"])
        .arg(&archive)
        .arg("-d")
        .arg(&target)
        .status()
        .map_err(|e| format!("unzip: {e}"))?;
    let _ = std::fs::remove_file(&archive);
    if !status.success() {
        return Err("the model archive could not be unpacked".to_owned());
    }
    loadable(&target).ok_or_else(|| "the archive holds no glTF file".to_owned())
}

/// The first `.gltf` or `.glb` file under `folder`, searched folder by folder.
///
/// # Complexity
/// O(n) for n files under it.
pub fn loadable(folder: &Path) -> Option<PathBuf> {
    let mut folders = vec![folder.to_path_buf()];
    while let Some(next) = folders.pop() {
        for path in std::fs::read_dir(&next).ok()?.flatten().map(|e| e.path()) {
            if path.is_dir() {
                folders.push(path);
            } else if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("gltf") || e.eq_ignore_ascii_case("glb"))
            {
                return Some(path);
            }
        }
    }
    None
}

/// Copies a pack model into `out` as `model.glb` together with the `Textures` folder it points
/// at: the packs keep their pictures beside the models, and a model without them is drawn
/// magenta.
///
/// # Complexity
/// O(t) for the t files of the textures folder.
pub fn copy_pack_model(file: &Path, out: &Path) -> Result<(), String> {
    std::fs::copy(file, out.join("model.glb")).map_err(|e| e.to_string())?;
    let textures = file.ancestors().skip(1).take(4).find_map(|up| {
        ["Textures", "Models/Textures"]
            .iter()
            .map(|name| up.join(name))
            .find(|folder| folder.is_dir())
    });
    if let Some(folder) = textures {
        let target = out.join("Textures");
        std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
        for picture in std::fs::read_dir(&folder)
            .map_err(|e| e.to_string())?
            .flatten()
            .filter(|e| e.path().is_file())
        {
            std::fs::copy(picture.path(), target.join(picture.file_name()))
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// The card of a ready-made model in the library: what the film needs to place it.
///
/// # Complexity
/// O(1).
pub fn card(
    name: &str,
    place: &str,
    file: &str,
    size: [f64; 3],
    from: (&str, &str, &str),
) -> Value {
    json!({"name": name, "place": place, "kind": "model", "file": file, "size_m": size,
        "every_m": 22, "count": 2, "source": from.0, "page": from.1, "licence": from.2})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_lettered_for_another_country_is_not_picked() {
        assert!(MODEL_PICK_SKILL.contains("readable words"));
        assert!(MODEL_PICK_SKILL.contains("another country"));
    }

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("sanggar_models_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn a_long_description_is_tried_shorter_ending_on_the_thing_itself() {
        assert_eq!(
            search_phrases("old cast-iron street lamp post with lanterns"),
            ["street lamp post", "lamp post"]
        );
        assert_eq!(search_phrases("street lamp"), ["street lamp"]);
        assert!(search_phrases("").is_empty());
    }

    #[test]
    fn a_person_picks_which_rungs_of_the_ladder_may_be_used() {
        assert_eq!(Source::parse(" Models "), Some(Source::Models));
        assert_eq!(Source::parse("nonsense"), None);
        assert!(Source::Auto.library() && Source::Auto.ready_made() && Source::Auto.recipe());
        assert!(
            Source::Library.library() && !Source::Library.ready_made() && !Source::Library.recipe()
        );
        assert!(Source::Models.ready_made() && !Source::Models.recipe());
        assert!(
            !Source::Recipe.library() && !Source::Recipe.ready_made() && Source::Recipe.recipe()
        );
    }

    #[test]
    fn the_library_answers_for_a_name_inside_the_request_and_not_for_a_stranger() {
        let dir = scratch("library");
        let lamp = dir.join("lamp");
        let _ = std::fs::create_dir_all(&lamp);
        let _ = std::fs::write(lamp.join("object.json"), r#"{"name": "Street Lamp"}"#);
        assert_eq!(
            library_find(&dir, "street lamp (green cast iron)"),
            Some(lamp)
        );
        assert_eq!(library_find(&dir, "becak"), None);
        assert_eq!(library_find(&dir.join("missing"), "street lamp"), None);
    }

    #[test]
    fn the_packs_give_one_model_per_file_name_in_name_order() {
        let assets = scratch("packs");
        for file in [
            "kenney/cars/taxi.glb",
            "kenney/more/taxi.glb",
            "quaternius/tree.glb",
            "kenney/readme.txt",
        ] {
            let path = assets.join(file);
            let _ = std::fs::create_dir_all(path.parent().unwrap_or(&assets));
            let _ = std::fs::write(path, "x");
        }
        let names: Vec<String> = pack_files(&assets)
            .iter()
            .filter_map(|p| p.file_name()?.to_str().map(str::to_owned))
            .collect();
        assert_eq!(names, ["taxi.glb", "tree.glb"]);
    }

    #[test]
    fn sketchfab_results_keep_light_downloadable_models_with_a_usable_thumbnail() {
        let answer = json!({"results": [
            {"uid": "a1", "name": "Street lamp", "faceCount": 3000, "isDownloadable": true,
             "license": {"label": "CC Attribution"},
             "thumbnails": {"images": [{"width": 1024, "url": "https://x/big.jpg"}, {"width": 500, "url": "https://x/mid.jpg"}, {"width": 100, "url": "https://x/s.jpg"}]}},
            {"uid": "b2", "name": "Heavy scan", "faceCount": 900000, "thumbnails": {"images": [{"width": 500, "url": "https://x/h.jpg"}]}},
            {"uid": "c3", "name": "Locked", "faceCount": 10, "isDownloadable": false, "thumbnails": {"images": [{"width": 500, "url": "https://x/l.jpg"}]}},
            {"uid": "d4", "name": "No picture", "faceCount": 10}
        ]});
        let found = models_found(&answer);
        assert_eq!(found.len(), 1);
        let lamp = found.first().cloned().unwrap_or_else(|| Model {
            uid: String::new(),
            name: String::new(),
            thumb: String::new(),
            page: String::new(),
            licence: String::new(),
            faces: 0,
        });
        assert_eq!(
            (lamp.uid.as_str(), lamp.thumb.as_str()),
            ("a1", "https://x/mid.jpg")
        );
        assert_eq!(lamp.licence, "CC Attribution");
        assert!(models_found(&json!({})).is_empty());
    }

    #[test]
    fn a_pack_model_takes_its_textures_with_it() {
        let assets = scratch("textures");
        let models = assets.join("kit/Models/GLB format");
        let _ = std::fs::create_dir_all(&models);
        let _ = std::fs::create_dir_all(assets.join("kit/Models/Textures"));
        let _ = std::fs::write(models.join("taxi.glb"), "x");
        let _ = std::fs::write(assets.join("kit/Models/Textures/colormap.png"), "p");
        let out = assets.join("out");
        let _ = std::fs::create_dir_all(&out);
        assert!(copy_pack_model(&models.join("taxi.glb"), &out).is_ok());
        assert!(out.join("model.glb").is_file());
        assert!(out.join("Textures/colormap.png").is_file());
    }

    #[test]
    fn an_answered_size_is_kept_inside_what_a_street_object_can_be() {
        assert_eq!(
            clean_size(&json!({"length": 2.9, "width": 1.4, "height": 1.6})),
            Some([2.9, 1.4, 1.6])
        );
        assert_eq!(
            clean_size(&json!({"length": 9000, "width": 0.01, "height": 1})),
            Some([200.0, 0.2, 1.0])
        );
        assert_eq!(
            clean_size(&json!({"length": -1, "width": 1, "height": 1})),
            None
        );
        assert_eq!(clean_size(&json!({"length": 1})), None);
    }
}
