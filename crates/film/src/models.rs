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
/// The score from which a pack model that was only named, not chosen, is kept as a spare: the
/// right kind of thing, used when the thing drawn in its place does not pass its review.
pub const SPARE_SCORE: u64 = 60;
/// The most faces a downloaded model may have: a street holds many copies of it, and a model
/// of few faces is the one that sits well next to box buildings.
pub const MOST_FACES: u64 = 40_000;
/// The most bytes the archive of a downloaded model may have.
pub const MOST_BYTES: u64 = 60_000_000;
/// How many times the rules of this ladder were made better. A card in the library names the
/// count it was made under, so a thing that was not good under older rules is tried once more.
pub const LADDER: u64 = 2;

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

/// The folder in the studio library that holds the thing named `what`: the one whose name in
/// plain letters ([`crate::cli::object_slug`]) is the same, as a folder name or as the name on
/// its card. A thing that is only like it (a Malioboro street lamp for a street lamp) is
/// another thing: the director is told what the library holds and asks for it by its name.
///
/// # Complexity
/// O(f) for f folders of the library.
pub fn library_find(library: &Path, what: &str) -> Option<PathBuf> {
    let want = crate::cli::object_slug(&crate::recipe::search_words(what));
    if want.is_empty() {
        return None;
    }
    let card = |folder: &Path| -> Option<Value> {
        serde_json::from_str(&std::fs::read_to_string(folder.join("object.json")).ok()?).ok()
    };
    let own = library.join(&want);
    if card(&own).is_some() {
        return Some(own);
    }
    std::fs::read_dir(library)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .find(|folder| {
            card(folder)
                .and_then(|c| c.get("name")?.as_str().map(crate::cli::object_slug))
                .is_some_and(|name| name == want)
        })
}

/// What the library holds, for the director: the name of every thing with a card, where it
/// stands and whether it is a ready-made model or a drawn one, in name order.
///
/// # Complexity
/// O(f log f) for f folders of the library.
pub fn library_names(library: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(library)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let text = std::fs::read_to_string(entry.path().join("object.json")).ok()?;
            let card: Value = serde_json::from_str(&text).ok()?;
            let name = card.get("name")?.as_str()?.trim();
            let place = card.get("place").and_then(Value::as_str).unwrap_or("kerb");
            (!name.is_empty() && !is_stale(&card)).then(|| format!("{name} ({place})"))
        })
        .collect();
    names.sort();
    names
}

/// Whether a card of the library should be made again: it was not judged good, and it was
/// made under older rules of the ladder than today's. A ready-made model is never stale.
///
/// # Complexity
/// O(1).
pub fn is_stale(card: &Value) -> bool {
    let made_under = card.get("ladder").and_then(Value::as_u64).unwrap_or(1);
    let good = card.get("good").and_then(Value::as_bool) == Some(true)
        || card.get("kind").and_then(Value::as_str) == Some("model");
    !good && made_under < LADDER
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
thing that is only similar (a bus for a becak). In `others` give up to three more numbers of \
names that could also be the thing, best first; they are looked at as pictures afterwards.";

/// The JSON schema of the choice among the names of the packs.
///
/// # Complexity
/// O(1).
pub fn pack_schema() -> Value {
    json!({"type": "object", "additionalProperties": false, "required": ["best", "score", "why", "others"],
        "properties": {"best": {"type": "integer"}, "score": {"type": "integer"}, "why": {"type": "string"},
            "others": {"type": "array", "items": {"type": "integer"}}}})
}

/// The numbers an agent named among `files` pack models: its best first, then its others,
/// each once, only numbers that exist, four at most.
///
/// # Complexity
/// O(1): at most four numbers are kept.
pub fn pack_candidates(pick: &Value, files: usize) -> Vec<usize> {
    let mut numbers: Vec<usize> = Vec::new();
    let named = pick.get("best").into_iter().chain(
        pick.get("others")
            .and_then(Value::as_array)
            .into_iter()
            .flatten(),
    );
    for number in named.filter_map(|n| usize::try_from(n.as_i64()?).ok()) {
        if number < files && !numbers.contains(&number) && numbers.len() < 4 {
            numbers.push(number);
        }
    }
    numbers
}

/// The picture a pack keeps of one of its models: `Previews/<name>.png` beside the folder of
/// models, or `Isometric/<name>_NE.png` for the packs drawn from four sides.
///
/// # Complexity
/// O(1): a fixed number of folders are looked in.
pub fn pack_preview(file: &Path) -> Option<PathBuf> {
    let stem = file.file_stem()?.to_str()?;
    file.ancestors().skip(1).take(4).find_map(|up| {
        [
            up.join("Previews").join(format!("{stem}.png")),
            up.join("Isometric").join(format!("{stem}_NE.png")),
        ]
        .into_iter()
        .find(|picture| picture.is_file())
    })
}

/// The words that ask an agent that can see to choose among model thumbnails.
pub const MODEL_PICK_SKILL: &str = "You choose a ready-made 3D model for a film from numbered \
thumbnails. Pick the one that shows that very thing, alone, in a simple low-poly or stylised \
look that sits next to plain box buildings. Reject realistic scans, scenes of many objects, \
characters holding it, and anything that is only similar. Words that fit anywhere (POLICE, \
TAXI, STOP, POLICE LINE DO NOT CROSS) are fine. Reject a model lettered or badged for a named \
force, company, city or country that is not the film's own (N.O.P.D., NYPD, a foreign flag or \
number plate): the film is set where `Film place` says. Between two that fit equally, pick the \
plainer one. Score 0 to 100: 100 is exactly the thing in the right style, 60 is usable, below \
that is a guess. Answer -1 with score 0 when none is usable.";

/// The words that ask an agent what to type into a search for 3D models.
pub const SEARCH_SKILL: &str = "You write what to type into a search for free 3D models. You \
are given a thing a film needs and how it looks. Answer with two or three searches in English \
of one to three words each, the most exact first. Name the thing itself by its common English \
name, not its state, its owner or its place: for 'victim's parked car, dark grey, empty' \
search 'sedan car', then 'car'; for 'police line barrier with yellow tape' search 'police \
tape', then 'police barrier'. Keep a local name that has no English word (becak, andong, \
angkringan) as the first search and give its nearest English name as the second ('cycle \
rickshaw'). Do not write style words such as 'low poly': they are added for you.";

/// The JSON schema of the searches.
///
/// # Complexity
/// O(1).
pub fn search_schema() -> Value {
    json!({"type": "object", "additionalProperties": false, "required": ["queries"],
        "properties": {"queries": {"type": "array", "items": {"type": "string"}}}})
}

/// The searches an agent wrote, made safe to send: lower case, letters, digits and spaces
/// only, no style words, four words at most, each once, three at most. When none is left the
/// last words of the thing's own name are searched instead ([`search_phrases`]).
///
/// # Complexity
/// O(n) in the text of the answer.
pub fn clean_searches(answer: &Value, what: &str) -> Vec<String> {
    let mut searches: Vec<String> = Vec::new();
    for query in answer
        .get("queries")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        let plain: String = query
            .to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { ' ' })
            .collect();
        let words: Vec<&str> = plain
            .split_whitespace()
            .filter(|w| {
                !matches!(
                    *w,
                    "low" | "poly" | "lowpoly" | "stylized" | "stylised" | "3d" | "model"
                )
            })
            .take(4)
            .collect();
        let search = words.join(" ");
        if !search.is_empty() && !searches.contains(&search) && searches.len() < 3 {
            searches.push(search);
        }
    }
    if searches.is_empty() {
        searches = search_phrases(what);
    }
    searches
}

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
    /// Who made it, as the source names them.
    pub author: String,
    /// The size of its glTF archive in bytes, 0 when the source does not say.
    pub bytes: u64,
}

/// Whether a film may use a model under the licence the source names: the public domain, plain
/// attribution, or the source's own free licence. Not a licence that forbids selling or changing
/// (a film is both), not one that binds the film to itself (ShareAlike), not an unnamed one.
///
/// # Complexity
/// O(n) in the label.
pub fn licence_allows(label: &str) -> bool {
    let label = label.trim().to_lowercase();
    label.contains("cc0") || label == "cc attribution" || label.ends_with("standard")
}

/// The line that credits a ready-made model of the library, `None` for a thing that needs
/// no credit (drawn by the studio, or from a public-domain pack).
///
/// # Complexity
/// O(1).
pub fn credit(card: &Value) -> Option<String> {
    let text = |key: &str| card.get(key).and_then(Value::as_str).unwrap_or("").trim();
    (text("source") == "sketchfab" && !text("page").is_empty()).then(|| {
        format!(
            "{}: model by {}, {}, {}",
            text("name"),
            if text("author").is_empty() {
                "its author"
            } else {
                text("author")
            },
            text("licence"),
            text("page")
        )
    })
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
            let text = |at: &str| m.pointer(at).and_then(Value::as_str).unwrap_or("");
            let licence = text("/license/label");
            let bytes = m
                .pointer("/archives/gltf/size")
                .and_then(Value::as_u64)
                .unwrap_or(0);
            let usable = m.get("isDownloadable") != Some(&Value::Bool(false))
                && m.get("isAgeRestricted") != Some(&Value::Bool(true))
                && faces <= MOST_FACES
                && bytes <= MOST_BYTES
                && licence_allows(licence);
            usable.then(|| Model {
                uid: uid.to_owned(),
                name: text("/name").to_owned(),
                thumb: thumb.to_owned(),
                page: format!("https://sketchfab.com/3d-models/{uid}"),
                licence: licence.to_owned(),
                faces,
                author: [text("/user/displayName"), text("/user/username")]
                    .into_iter()
                    .find(|name| !name.trim().is_empty())
                    .unwrap_or("")
                    .to_owned(),
                bytes,
            })
        })
        .collect()
}

/// One list of the models of several searches, the first of each search before the second of
/// any, each model once, `most` at most: every search gets its best ones seen.
///
/// # Complexity
/// O(n · most) for n models found.
pub fn merged(lists: Vec<Vec<Model>>, most: usize) -> Vec<Model> {
    let mut all: Vec<Model> = Vec::new();
    let longest = lists.iter().map(Vec::len).max().unwrap_or(0);
    for rank in 0..longest {
        for model in lists.iter().filter_map(|list| list.get(rank)) {
            if all.len() < most && !all.iter().any(|kept| kept.uid == model.uid) {
                all.push(model.clone());
            }
        }
    }
    all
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

/// What one Sketchfab search is asked: the words with `low poly` before them, only models that
/// may be downloaded and have few faces, the most liked first, since the default order puts
/// realistic scans on top and the well-liked low-poly ones are the well-made ones.
///
/// # Complexity
/// O(n) in the words.
pub fn sketchfab_query(search: &str) -> Vec<(&'static str, String)> {
    vec![
        ("type", "models".to_owned()),
        ("q", format!("low poly {}", search.trim())),
        ("downloadable", "true".to_owned()),
        ("count", "24".to_owned()),
        ("max_face_count", MOST_FACES.to_string()),
        ("sort_by", "-likeCount".to_owned()),
    ]
}

/// Searches Sketchfab for downloadable low-poly models, once for each of `searches`, and saves
/// the thumbnail of up to `most` of them as `model_<n>.jpg` in `folder`, returning the models
/// with their thumbnail files, in order ([`merged`]).
///
/// # Complexity
/// O(s · r + most): s searches of r results each and up to `most` thumbnail downloads.
pub fn search_sketchfab(
    key: &str,
    searches: &[String],
    folder: &Path,
    most: usize,
) -> Result<Vec<(Model, PathBuf)>, String> {
    let agent = agent();
    let mut lists: Vec<Vec<Model>> = Vec::new();
    for search in searches {
        let mut asked = agent
            .get("https://api.sketchfab.com/v3/search")
            .header("Authorization", format!("Token {key}"))
            .header("User-Agent", CLIENT);
        for (name, value) in sketchfab_query(search) {
            asked = asked.query(name, value);
        }
        let mut got = asked
            .call()
            .map_err(|e| format!("Sketchfab could not be reached: {e}"))?;
        let text = got.body_mut().read_to_string().map_err(|e| e.to_string())?;
        let answer: Value =
            serde_json::from_str(&text).map_err(|e| format!("Sketchfab answered oddly: {e}"))?;
        if let Some(why) = answer.get("detail").and_then(Value::as_str) {
            return Err(format!("Sketchfab refused: {why}"));
        }
        lists.push(models_found(&answer));
    }
    let mut saved = Vec::new();
    for model in merged(lists, most * 2) {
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

/// Where a ready-made model came from, for its card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Origin<'a> {
    /// The source: `model pack` or `sketchfab`.
    pub source: &'a str,
    /// The page that shows it, empty for a pack.
    pub page: &'a str,
    /// Its licence, as the source names it.
    pub licence: &'a str,
    /// Who made it, empty for a pack.
    pub author: &'a str,
}

/// The card of a ready-made model in the library: what the film needs to place it, where it
/// came from, and the count of the ladder's rules it was chosen under.
///
/// # Complexity
/// O(1).
pub fn card(name: &str, place: &str, file: &str, size: [f64; 3], from: Origin) -> Value {
    json!({"name": name, "place": place, "kind": "model", "file": file, "size_m": size,
        "every_m": 22, "count": 2, "source": from.source, "page": from.page,
        "licence": from.licence, "author": from.author, "good": true, "ladder": LADDER})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_lettered_for_another_country_is_not_picked() {
        assert!(MODEL_PICK_SKILL.contains("N.O.P.D."));
        assert!(MODEL_PICK_SKILL.contains("not the film's own"));
        // Words that fit anywhere do not cost a model its place.
        assert!(MODEL_PICK_SKILL.contains("POLICE LINE DO NOT CROSS) are fine"));
    }

    fn model(uid: &str) -> Model {
        Model {
            uid: uid.to_owned(),
            name: uid.to_uppercase(),
            thumb: format!("https://x/{uid}.jpg"),
            page: String::new(),
            licence: "CC Attribution".to_owned(),
            faces: 100,
            author: "someone".to_owned(),
            bytes: 0,
        }
    }

    #[test]
    fn every_search_gets_its_best_models_seen_and_none_twice() {
        let lists = vec![
            vec![model("a"), model("b"), model("c")],
            vec![model("b"), model("x")],
            vec![],
        ];
        let uids: Vec<String> = merged(lists.clone(), 10)
            .into_iter()
            .map(|m| m.uid)
            .collect();
        assert_eq!(uids, ["a", "b", "x", "c"]);
        assert_eq!(merged(lists, 2).len(), 2);
        assert!(merged(Vec::new(), 5).is_empty());
    }

    #[test]
    fn a_search_asks_for_light_low_poly_models_the_most_liked_first() {
        let asked = sketchfab_query(" police car ");
        let value = |name: &str| {
            asked
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(value("q"), Some("low poly police car"));
        assert_eq!(value("sort_by"), Some("-likeCount"));
        assert_eq!(value("max_face_count"), Some("40000"));
        assert_eq!(value("downloadable"), Some("true"));
    }

    #[test]
    fn the_searches_an_agent_writes_are_cleaned_and_fall_back_to_the_name() {
        let answer = json!({"queries": ["Low-Poly Sedan Car!", "sedan car", "car", "a b c d e f", "fourth"]});
        assert_eq!(
            clean_searches(&answer, "victim's parked car"),
            ["sedan car", "car", "a b c d"]
        );
        assert_eq!(
            clean_searches(&json!({"queries": ["low poly"]}), "old street lamp post"),
            ["street lamp post", "lamp post"]
        );
        assert_eq!(
            clean_searches(&json!({}), "becak (red, three wheels)"),
            ["becak"]
        );
    }

    #[test]
    fn only_a_licence_a_film_may_use_passes() {
        for fine in [
            "CC Attribution",
            "CC0 Public Domain",
            "Free Standard",
            " standard ",
        ] {
            assert!(licence_allows(fine), "{fine}");
        }
        for not in [
            "CC Attribution-NonCommercial",
            "CC Attribution-NoDerivs",
            "CC Attribution-ShareAlike",
            "CC Attribution-NonCommercial-ShareAlike",
            "Editorial",
            "",
        ] {
            assert!(!licence_allows(not), "{not}");
        }
    }

    #[test]
    fn a_downloaded_model_is_credited_and_a_pack_model_needs_none() {
        let from = Origin {
            source: "sketchfab",
            page: "https://sketchfab.com/3d-models/a1",
            licence: "CC Attribution",
            author: "Ana",
        };
        let made = card(
            "Police car",
            "kerb",
            "model/scene.gltf",
            [4.5, 1.8, 1.5],
            from,
        );
        assert_eq!(
            credit(&made).as_deref(),
            Some("Police car: model by Ana, CC Attribution, https://sketchfab.com/3d-models/a1")
        );
        assert_eq!(made["ladder"], json!(LADDER));
        let pack = Origin {
            source: "model pack",
            page: "",
            licence: "CC0",
            author: "",
        };
        assert_eq!(
            credit(&card("Taxi", "kerb", "model.glb", [4.0, 1.8, 1.5], pack)),
            None
        );
        assert_eq!(credit(&json!({"name": "drawn thing"})), None);
    }

    #[test]
    fn a_thing_that_was_not_good_under_older_rules_is_made_again() {
        // A drawn thing never judged good, made before the rules were counted.
        assert!(is_stale(&json!({"name": "parked car", "place": "kerb"})));
        assert!(is_stale(
            &json!({"name": "x", "good": false, "ladder": LADDER - 1})
        ));
        // Made under today's rules, good or not: not tried again for every film.
        assert!(!is_stale(
            &json!({"name": "x", "good": false, "ladder": LADDER})
        ));
        assert!(!is_stale(&json!({"name": "x", "good": true})));
        // A ready-made model is never made again.
        assert!(!is_stale(&json!({"name": "x", "kind": "model"})));
    }

    #[test]
    fn the_names_an_agent_gives_among_the_packs_are_kept_in_order_and_in_range() {
        let pick = json!({"best": 7, "score": 80, "others": [3, 7, 99, -1, 2, 5, 6]});
        assert_eq!(pack_candidates(&pick, 10), [7, 3, 2, 5]);
        assert_eq!(
            pack_candidates(&json!({"best": -1, "others": []}), 10),
            Vec::<usize>::new()
        );
        assert_eq!(pack_candidates(&json!({"best": 1}), 1), Vec::<usize>::new());
    }

    #[test]
    fn a_pack_model_has_its_picture_beside_the_folder_of_models() {
        let kit = scratch("previews").join("kit");
        let models = kit.join("Models/GLB format");
        let _ = std::fs::create_dir_all(&models);
        let _ = std::fs::create_dir_all(kit.join("Previews"));
        let _ = std::fs::write(models.join("sedan.glb"), "x");
        let _ = std::fs::write(models.join("van.glb"), "x");
        let _ = std::fs::write(kit.join("Previews/sedan.png"), "p");
        assert_eq!(
            pack_preview(&models.join("sedan.glb")),
            Some(kit.join("Previews/sedan.png"))
        );
        assert_eq!(pack_preview(&models.join("van.glb")), None);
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
    fn a_thing_of_the_library_is_found_by_its_own_name_only() {
        let dir = scratch("library");
        let card = |folder: &str, text: &str| {
            let _ = std::fs::create_dir_all(dir.join(folder));
            let _ = std::fs::write(dir.join(folder).join("object.json"), text);
        };
        card("street-lamp", r#"{"name": "Street Lamp", "kind": "model"}"#);
        card(
            "malioboro-street-lamp",
            r#"{"name": "Malioboro street lamp", "good": true}"#,
        );
        card("old-folder", r#"{"name": "Becak", "good": false}"#);
        // The same name, however it is written, and whatever is said of its looks.
        assert_eq!(
            library_find(&dir, " street lamp (green cast iron)"),
            Some(dir.join("street-lamp"))
        );
        // A thing kept under another folder name is found by the name on its card.
        assert_eq!(library_find(&dir, "becak"), Some(dir.join("old-folder")));
        // A thing that is only like it is another thing.
        assert_eq!(library_find(&dir, "lamp"), None);
        assert_eq!(library_find(&dir, "Jakarta street lamp"), None);
        assert_eq!(library_find(&dir.join("missing"), "street lamp"), None);
        assert_eq!(library_find(&dir, " ( ) "), None);
        // The director is told what there is, without what is due to be made again.
        assert_eq!(
            library_names(&dir),
            ["Malioboro street lamp (kerb)", "Street Lamp (kerb)"]
        );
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
             "license": {"label": "CC Attribution"}, "user": {"username": "ana", "displayName": "Ana"},
             "thumbnails": {"images": [{"width": 1024, "url": "https://x/big.jpg"}, {"width": 500, "url": "https://x/mid.jpg"}, {"width": 100, "url": "https://x/s.jpg"}]}},
            {"uid": "b2", "name": "Heavy scan", "faceCount": 900000, "thumbnails": {"images": [{"width": 500, "url": "https://x/h.jpg"}]}},
            {"uid": "c3", "name": "Locked", "faceCount": 10, "isDownloadable": false, "thumbnails": {"images": [{"width": 500, "url": "https://x/l.jpg"}]}},
            {"uid": "d4", "name": "No picture", "faceCount": 10},
            {"uid": "e5", "name": "Not for sale", "faceCount": 10, "license": {"label": "CC Attribution-NonCommercial"}, "thumbnails": {"images": [{"width": 500, "url": "https://x/n.jpg"}]}},
            {"uid": "f6", "name": "Huge archive", "faceCount": 10, "license": {"label": "CC Attribution"}, "archives": {"gltf": {"size": 900000000}}, "thumbnails": {"images": [{"width": 500, "url": "https://x/a.jpg"}]}},
            {"uid": "g7", "name": "No licence named", "faceCount": 10, "thumbnails": {"images": [{"width": 500, "url": "https://x/u.jpg"}]}}
        ]});
        let found = models_found(&answer);
        assert_eq!(found.len(), 1);
        let lamp = found.first().cloned().unwrap_or_else(|| model(""));
        assert_eq!(
            (lamp.uid.as_str(), lamp.thumb.as_str()),
            ("a1", "https://x/mid.jpg")
        );
        assert_eq!(lamp.licence, "CC Attribution");
        assert_eq!(lamp.author, "Ana");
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
