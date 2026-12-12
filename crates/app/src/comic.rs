//! Making a motion comic into a video: each scene is painted once, the camera pushes slowly
//! into it, the words of the narration light up one by one, and a narrator reads it.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use sanggar_ad::raster::Picture;
use sanggar_ad::storyboard::Area;
use sanggar_core::comic::{
    Age, Build, Character, Drawn, Face, HEIGHT, Hair, Mood, Place, Prop, Scene, Setting, Shot,
    WIDTH, beats, caption_svg, clean_line, cut_points, end_svg, movement, place_svg, reframe,
    safe_drawing, scene_svg_with, view, word_times,
};
use sanggar_core::story::caption_chunks;

use crate::paint::pixels;
use crate::review::TARGET_LUFS;
use crate::speech::Speech;

/// Frames a second.
const FPS: u32 = 30;

/// Seconds the closing card stays.
const END_SECONDS: f64 = 3.0;

/// Seconds the place card stays at the start.
const PLACE_SECONDS: f64 = 4.0;

/// The shortest a scene is shown, however short its line.
const LEAST: f64 = 2.0;

/// Quiet kept after the narrator before the next scene, in seconds.
const BREATH: f64 = 0.45;

/// Everything a motion comic needs.
#[derive(Clone, Debug)]
pub struct Comic {
    /// Where it happens, for the card in the corner.
    pub place: String,
    /// Which episode, for the same card.
    pub episode: String,
    /// The question the closing card asks.
    pub question: String,
    /// What the red button on the closing card says.
    pub next: String,
    /// The recurring characters, drawn the same way in every scene.
    pub cast: Vec<Character>,
    /// The scenes, in order.
    pub scenes: Vec<Scene>,
    /// Who and what the story is made of and how they relate, written before the scenes.
    pub world: World,
    /// Things the writer drew itself, for what the built-in list lacks.
    pub objects: Vec<Drawn>,
}

/// The world model of a story: the entities in it and the relations between them. The agent
/// writes it first, so each scene is built from it and not invented along the way.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct World {
    /// The things that exist in the story, as the narration names them.
    pub entities: Vec<String>,
    /// What one does to another: (from, verb, to), such as (scarecrow, scares, bird).
    pub relations: Vec<(String, String, String)>,
}

impl World {
    /// The entities that no scene line names, so the story leaves out something it said exists.
    ///
    /// # Complexity
    /// O(e n) for e entities and n characters of narration.
    #[must_use]
    pub fn unnamed(&self, scenes: &[Scene]) -> Vec<String> {
        let told: String = scenes
            .iter()
            .map(|s| s.line.to_lowercase())
            .collect::<Vec<_>>()
            .join(" ");
        self.entities
            .iter()
            .filter(|e| !told.contains(&e.to_lowercase()))
            .cloned()
            .collect()
    }
}

/// The most entities and relations kept.
const MOST_WORLD: usize = 12;

/// The most scenes a comic has.
const MOST_SCENES: usize = 16;

/// The most characters a comic has.
const MOST_CAST: usize = 4;

/// How to write a motion comic: a story told in flat pictures read by a narrator.
///
/// # Complexity
/// O(1).
pub fn instructions() -> String {
    "You write a short vertical motion comic: a serial episode told in flat vector pictures \
     that a narrator reads, one short line per picture. Answer with JSON only. For a thing the story needs that is not \
     among fish, net, basket, bird, chest, lantern, umbrella, coin, book, scarecrow and cigarette \
     (a buffalo, a hoe, a hut), draw it yourself in 'objects' (at most 4): 'words' are the \
     words that name it in the narration, lower case, with their forms; 'place' is held (in \
     the hero's hand), ground or air; 'on_land' false if it must be in water. 'svg' is flat \
     shapes in a box of 100 by 100 using only rect, circle, ellipse, line, polygon, polyline, \
     path and g, with numbers, 'd' and 'points' made of digits and path letters, and hex colours \
     for fill and stroke; no text, no style, no transform, at most 16 shapes, big simple \
     silhouettes, and the dark outline is added for you. First build the \
     'world': 'entities' lists every person, animal, thing, place and time of day the idea \
     contains (a farmer, a rice field, the midday sun, a bird, a scarecrow, a cigarette), each \
     as one or two words in the language of the request, and 'relations' says what one does to \
     another as from, verb, to (the scarecrow scares the bird; the farmer smokes the \
     cigarette). Then write the scenes FROM that world: every entity is named in the narration \
     of at least one scene, and a scene shows a relation, so the pictures tell how things \
     affect each other and do not only show them side by side. 'place' is the \
     name of where it happens, at most three words; 'episode' names the series and episode, \
     such as 'Penantian Hujan - Musim 1 Episode 1'; 'question' is the cliffhanger the closing \
     card asks, at most 12 words; 'next' is what the button to the next episode says. \
     'cast' lists 1 to 4 recurring characters, each drawn the same way in every picture: \
     'name', 'skin' 0 to 3 (light to dark), 'hair' short, long, bald or scarf, 'shirt' 0 to 5 \
     (a colour), 'beard' true for an old man, 'age' child, adult or elder, 'build' slim, average or \
     stout: give each character their own, so a child, a farmer and a grandmother never look alike. 'scenes' is 8 to 14 items. Each scene has 'line', \
     the narration: one emotion and at most 8 words, in exactly the language of the request. \
     'shot' is 'crowd' (many people seen from the front, 'rows' 3 to 10), 'close' (one big \
     face of the character 'who', the number of a cast member), 'lone' (one small figure \
     'who' far away; 'melting' true if it melts away) or 'empty' (only land and sky). \
     'setting' is desert, sea, ice, city, forest, village or paddy (a rice field, for sawah): pick the one the story is in. \
     'face' is calm, sad (it cries), angry, afraid or happy, and shows on a close-up, a lone \
     figure and the people of a crowd. 'prop' is the thing the story is about, drawn on empty \
     and lone pictures: none, boat, fire, house, tree, rod or well. 'mood' is dusk (warm \
     evening), storm (grey rain), night (violet), noon (bright sun high up, for midday) or morning (pale gold, \
     early in the day). When the idea itself fixes the time of day or the place (midday, a rice field), keep \
     every scene's 'mood' and 'setting' there and let the story move through its events instead; \
     the passing of time below applies only when the idea leaves it open. Every picture must be new: never two of the same 'shot' in a row, never the same \
     'setting' and 'prop' and 'face' twice, and let the story progress, so that time passes \
     (dusk to storm to night), the place changes as the characters move on (desert, then \
     village, then city), new things appear, and each face shows a new feeling. Begin with a hook, alternate wide pictures \
     (crowd, lone, empty) with close ones, show the thing the line talks about with 'setting' \
     and 'prop', let the face and the mood follow the feeling, and end on the moment that makes \
     the viewer want the next episode. The hero is cast number 0 and is the 'who' of most close and \
     lone pictures, so the viewer follows one person; things must fit the place: a boat only on \
     the sea, a rod only at sea or on ice, no house or well on sea or ice. Invent your own characters and events; keep the story \
     respectful and never show a real person."
        .to_owned()
}

/// The shape the agent's answer must have.
///
/// # Complexity
/// O(1).
pub fn schema() -> serde_json::Value {
    let text = |most: u32| serde_json::json!({ "type": "string", "maxLength": most });
    let number =
        |most: u32| serde_json::json!({ "type": "integer", "minimum": 0, "maximum": most });
    serde_json::json!({
        "type": "object",
        "required": ["world", "place", "episode", "question", "next", "cast", "scenes"],
        "properties": {
            "world": {
                "type": "object", "required": ["entities", "relations"],
                "properties": {
                    "entities": { "type": "array", "minItems": 1, "maxItems": MOST_WORLD, "items": text(30) },
                    "relations": {
                        "type": "array", "maxItems": MOST_WORLD,
                        "items": {
                            "type": "object", "required": ["from", "verb", "to"],
                            "properties": { "from": text(30), "verb": text(20), "to": text(30) }
                        }
                    }
                }
            },
            "objects": {
                "type": "array", "maxItems": MOST_OBJECTS,
                "items": {
                    "type": "object", "required": ["name", "words", "place", "on_land", "svg"],
                    "properties": {
                        "name": text(30),
                        "words": { "type": "array", "minItems": 1, "maxItems": 8, "items": text(24) },
                        "place": { "enum": ["held", "ground", "air"] },
                        "on_land": { "type": "boolean" },
                        "svg": text(1400)
                    }
                }
            },
            "place": text(30), "episode": text(60), "question": text(90), "next": text(30),
            "cast": {
                "type": "array", "minItems": 1, "maxItems": MOST_CAST,
                "items": {
                    "type": "object",
                    "required": ["name", "skin", "hair", "shirt"],
                    "properties": {
                        "name": text(30), "skin": number(3), "shirt": number(5),
                        "hair": { "enum": ["short", "long", "bald", "scarf"] },
                        "beard": { "type": "boolean" },
                        "age": { "enum": ["child", "adult", "elder"] },
                        "build": { "enum": ["slim", "average", "stout"] }
                    }
                }
            },
            "scenes": {
                "type": "array", "minItems": 4, "maxItems": MOST_SCENES,
                "items": {
                    "type": "object",
                    "required": ["line", "shot", "mood", "setting"],
                    "properties": {
                        "line": text(90),
                        "shot": { "enum": ["crowd", "close", "lone", "empty"] },
                        "mood": { "enum": ["dusk", "storm", "night", "noon", "morning"] },
                        "setting": { "enum": ["desert", "sea", "ice", "city", "forest", "village", "paddy"] },
                        "face": { "enum": ["calm", "sad", "angry", "afraid", "happy"] },
                        "prop": { "enum": ["none", "boat", "fire", "house", "tree", "rod", "well"] },
                        "who": number(3),
                        "rows": { "type": "integer", "minimum": 1, "maximum": 12 },
                        "melting": { "type": "boolean" }
                    }
                }
            }
        }
    })
}

/// The comic in the agent's answer, every text cut to what a card allows and every choice
/// that is not known replaced by a plain one.
///
/// # Complexity
/// O(n) in the length of the answer.
pub fn read_draft(answer: &str) -> Result<Comic, String> {
    let found: serde_json::Value =
        serde_json::from_str(answer).map_err(|_| "the agent did not answer with JSON")?;
    let word = |one: &serde_json::Value, key: &str| -> String {
        one.get(key)
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    let tidy = |value: Option<&serde_json::Value>, most: usize| -> String {
        let words = value.and_then(serde_json::Value::as_str).unwrap_or("");
        words
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(most)
            .collect()
    };
    let number = |one: &serde_json::Value, key: &str, most: u64| -> u64 {
        one.get(key)
            .and_then(serde_json::Value::as_u64)
            .map_or(0, |n| n.min(most))
    };
    let cast: Vec<Character> = found
        .get("cast")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .take(MOST_CAST)
        .map(|one| Character {
            name: tidy(one.get("name"), 30),
            skin: number(one, "skin", 3) as u8,
            shirt: number(one, "shirt", 5) as u8,
            hair: match word(one, "hair").as_str() {
                "long" => Hair::Long,
                "bald" => Hair::Bald,
                "scarf" => Hair::Scarf,
                _ => Hair::Short,
            },
            beard: one.get("beard").and_then(serde_json::Value::as_bool) == Some(true),
            age: match word(one, "age").as_str() {
                "child" => Age::Child,
                "elder" => Age::Elder,
                _ => Age::Adult,
            },
            build: match word(one, "build").as_str() {
                "slim" => Build::Slim,
                "stout" => Build::Stout,
                _ => Build::Average,
            },
        })
        .collect();
    let scenes: Vec<Scene> = found
        .get("scenes")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|one| {
            let line = tidy(
                Some(&serde_json::Value::from(clean_line(
                    one.get("line")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or(""),
                ))),
                90,
            );
            let rows = number(one, "rows", 12).clamp(1, 12) as u32;
            let melting = one.get("melting").and_then(serde_json::Value::as_bool) == Some(true);
            let shot = match word(one, "shot").as_str() {
                "crowd" => Shot::Crowd {
                    rows: if rows < 2 { 5 } else { rows },
                },
                "close" => Shot::Close,
                "lone" => Shot::Lone { melting },
                "empty" => Shot::Empty,
                _ => return None,
            };
            let mood = match word(one, "mood").as_str() {
                "storm" => Mood::Storm,
                "night" => Mood::Night,
                "noon" => Mood::Noon,
                "morning" => Mood::Morning,
                _ => Mood::Dusk,
            };
            let setting = match word(one, "setting").as_str() {
                "sea" => Setting::Sea,
                "ice" => Setting::Ice,
                "city" => Setting::City,
                "forest" => Setting::Forest,
                "village" => Setting::Village,
                "paddy" => Setting::Paddy,
                _ => Setting::Desert,
            };
            let face = match word(one, "face").as_str() {
                "sad" => Face::Sad,
                "angry" => Face::Angry,
                "afraid" => Face::Afraid,
                "happy" => Face::Happy,
                _ => Face::Calm,
            };
            let prop = match word(one, "prop").as_str() {
                "boat" => Prop::Boat,
                "fire" => Prop::Fire,
                "house" => Prop::House,
                "tree" => Prop::Tree,
                "rod" => Prop::Rod,
                "well" => Prop::Well,
                _ => Prop::None,
            };
            let who = (number(one, "who", 3) as usize).min(cast.len().saturating_sub(1));
            (!line.is_empty()).then_some(Scene {
                mood,
                setting,
                shot,
                face,
                who,
                prop: prop.on(setting),
                line,
            })
        })
        .take(MOST_SCENES)
        .collect();
    if scenes.len() < 3 {
        return Err("the agent wrote too little; try describing the story again".to_owned());
    }
    let mut scenes = scenes;
    let world = read_world(found.get("world"), &tidy);
    sanggar_core::comic::vary_with(&mut scenes, !world.entities.is_empty());
    Ok(Comic {
        place: tidy(found.get("place"), 30),
        episode: tidy(found.get("episode"), 60),
        question: tidy(found.get("question"), 90),
        next: tidy(found.get("next"), 30),
        cast,
        scenes,
        world,
        objects: read_objects(found.get("objects"), &tidy),
    })
}

/// The world model in the agent's answer: a few short entity names and relations, nothing else.
///
/// # Complexity
/// O(n) in the length of the answer.
fn read_world(
    world: Option<&serde_json::Value>,
    tidy: &dyn Fn(Option<&serde_json::Value>, usize) -> String,
) -> World {
    let list = |key: &str| {
        world
            .and_then(|w| w.get(key))
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
            .take(MOST_WORLD)
    };
    World {
        entities: list("entities")
            .map(|e| tidy(Some(e), 30))
            .filter(|e| !e.is_empty())
            .collect(),
        relations: list("relations")
            .map(|r| {
                (
                    tidy(r.get("from"), 30),
                    tidy(r.get("verb"), 20),
                    tidy(r.get("to"), 30),
                )
            })
            .filter(|(a, v, b)| !a.is_empty() && !v.is_empty() && !b.is_empty())
            .collect(),
    }
}

/// The most things the writer may draw itself.
const MOST_OBJECTS: usize = 4;

/// The things the writer drew: each needs a name, some words and a drawing that `safe_drawing`
/// accepts; the rest are dropped.
///
/// # Complexity
/// O(n) in the length of the answer.
fn read_objects(
    objects: Option<&serde_json::Value>,
    tidy: &dyn Fn(Option<&serde_json::Value>, usize) -> String,
) -> Vec<Drawn> {
    objects
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|one| {
            let art = safe_drawing(one.get("svg")?.as_str()?)?;
            let words: Vec<String> = one
                .get("words")?
                .as_array()?
                .iter()
                .take(8)
                .map(|w| tidy(Some(w), 24).to_lowercase())
                .filter(|w| !w.is_empty() && w.chars().all(char::is_alphabetic))
                .collect();
            let name = tidy(one.get("name"), 30);
            if words.is_empty() || name.is_empty() {
                return None;
            }
            let place = match one.get("place").and_then(serde_json::Value::as_str) {
                Some("held") => Place::Held,
                Some("air") => Place::Air,
                _ => Place::Ground,
            };
            let on_land = one.get("on_land").and_then(serde_json::Value::as_bool) != Some(false);
            Some(Drawn {
                name,
                place,
                on_land,
                words,
                art,
            })
        })
        .take(MOST_OBJECTS)
        .collect()
}

/// How long a scene stays: the narration and a breath, but never under `LEAST`.
///
/// # Complexity
/// O(1).
pub fn scene_seconds(spoken: f64) -> f64 {
    (spoken + BREATH).max(LEAST)
}

/// The word lit at `second` of a scene whose words are timed as `times`, as (chunk, word
/// within the chunk). The last word stays lit after it is said, and the first before.
///
/// # Complexity
/// O(w) in the number of words.
pub fn lit_at(times: &[(String, f64, f64)], chunks: &[Vec<String>], second: f64) -> (usize, usize) {
    let word = times
        .iter()
        .position(|(_, start, end)| second >= *start && second < *end)
        .unwrap_or(if second <= 0.0 {
            0
        } else {
            times.len().saturating_sub(1)
        });
    let mut before = 0;
    for (n, chunk) in chunks.iter().enumerate() {
        if word < before + chunk.len() {
            return (n, word - before);
        }
        before += chunk.len();
    }
    (chunks.len().saturating_sub(1), 0)
}

/// The chunks of a line as lists of words.
///
/// # Complexity
/// O(n) in the length of the line.
fn chunked(line: &str) -> Vec<Vec<String>> {
    caption_chunks(line)
        .iter()
        .map(|chunk| chunk.split_whitespace().map(str::to_owned).collect())
        .collect()
}

/// A picture of `svg` at the size of every frame.
///
/// # Complexity
/// O(s + p) for an SVG of s bytes and p pixels.
pub(crate) fn painted(svg: &str) -> Result<Picture, String> {
    let (w, h) = (WIDTH as u32, HEIGHT as u32);
    Picture::new(w, h, pixels(svg, (w, h))?).ok_or_else(|| "a picture of the wrong size".to_owned())
}

/// The emotion tag a scene's narration is acted with: the feeling of its face, and for a calm
/// one the feeling of the light.
///
/// # Complexity
/// O(1).
pub fn feeling(scene: &Scene) -> &'static str {
    match (scene.face, scene.mood) {
        (Face::Sad, _) => "[sad]",
        (Face::Angry, _) => "[angry]",
        (Face::Afraid, _) => "[nervous]",
        (Face::Happy, _) => "[happy]",
        (Face::Calm, Mood::Storm) => "[serious]",
        (Face::Calm, Mood::Night) => "[whispers]",
        (Face::Calm, Mood::Dusk | Mood::Noon | Mood::Morning) => "",
    }
}

/// A comic from lines the person wrote, one line a scene, with no writer to ask: the faces,
/// the shots and the light change along the story by a fixed pattern, and `vary` mends the rest.
///
/// # Complexity
/// O(n) in the lines.
pub fn from_lines(title: &str, lines: &[String]) -> Result<Comic, String> {
    let lines: Vec<&str> = lines
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();
    if lines.is_empty() || lines.len() > MOST_SCENES {
        return Err(format!(
            "write 1 to {MOST_SCENES} lines, one for each scene"
        ));
    }
    if lines.iter().any(|l| l.chars().count() > 200) {
        return Err("a line may have at most 200 characters".to_owned());
    }
    let person = |name: &str, skin, hair, shirt| Character {
        name: name.to_owned(),
        skin,
        hair,
        shirt,
        beard: false,
        ..Character::default()
    };
    let shots = [
        Shot::Crowd { rows: 3 },
        Shot::Close,
        Shot::Lone { melting: false },
        Shot::Close,
        Shot::Empty,
    ];
    let faces = [
        Face::Calm,
        Face::Sad,
        Face::Afraid,
        Face::Angry,
        Face::Happy,
    ];
    let total = lines.len();
    let scenes: Vec<Scene> = lines
        .iter()
        .enumerate()
        .map(|(n, line)| Scene {
            mood: match n * 3 / total {
                0 => Mood::Dusk,
                1 => Mood::Storm,
                _ => Mood::Night,
            },
            setting: Setting::Desert,
            shot: shots.iter().cycle().nth(n).copied().unwrap_or(Shot::Empty),
            face: faces.iter().cycle().nth(n).copied().unwrap_or(Face::Calm),
            who: n % 3,
            prop: Prop::None,
            line: clean_line(line),
        })
        .collect();
    let mut comic = Comic {
        place: title.trim().chars().take(24).collect(),
        episode: String::new(),
        question: String::new(),
        next: String::new(),
        cast: vec![
            person("A", 1, Hair::Short, 0),
            person("B", 2, Hair::Scarf, 3),
            person("C", 0, Hair::Long, 5),
        ],
        scenes,
        world: World::default(),
        objects: Vec::new(),
    };
    sanggar_core::comic::vary(&mut comic.scenes);
    Ok(comic)
}

/// What reads a line aloud: an audio file and its length in seconds. ElevenLabs when the
/// person chose it, with an error if it fails; otherwise the voice of this Mac, with `None`
/// (a silent scene) if that is missing.
///
/// # Complexity
/// O(n) in the length of the line, plus the time the voice takes.
fn narrate(
    speech: &Speech,
    ffmpeg: &Path,
    folder: &Path,
    n: usize,
    scene: &Scene,
) -> Result<Option<Heard>, String> {
    let line = scene.line.as_str();
    if speech.is_off() {
        return Ok(None);
    }
    let mut timed = None;
    let file = if speech.is_cloud() {
        let file = folder.join(format!("voice{n}.mp3"));
        let text = speech.with_feeling(feeling(scene), line);
        // The service's own timing of every word, so captions and cuts follow the voice; if it
        // cannot give it, the voice is asked for again without, and the words are spread by length.
        match speech.speak_timed(&text, &file) {
            Ok(words) if words.len() == line.split_whitespace().count() => timed = Some(words),
            Ok(_) => {}
            Err(_) => speech.speak(&text, &file)?,
        }
        file
    } else {
        let file = folder.join(format!("voice{n}.aiff"));
        let said = Command::new("say")
            .args(["-v", "Damayanti", "-r", "150", "-o"])
            .arg(&file)
            .arg("--")
            .arg(line)
            .status();
        if !said.is_ok_and(|status| status.success()) {
            return Ok(None);
        }
        file
    };
    let out = Command::new(ffmpeg.with_file_name("ffprobe"))
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "csv=p=0",
        ])
        .arg(&file)
        .output()
        .map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse()
        .ok()
        .map(|seconds| (file, seconds, timed)))
}

/// What a narrated scene sounds like: the file, how long it is, and when each word is said if
/// that is known.
type Heard = (PathBuf, f64, Option<Vec<(String, f64, f64)>>);

/// Makes `comic` into the video `out`, in a vertical 720 by 1280, working in `folder`.
///
/// # Complexity
/// O(f p) for f frames of p pixels; the voice and `ffmpeg` dominate.
pub fn render(
    comic: &Comic,
    speech: &Speech,
    ffmpeg: &Path,
    folder: &Path,
    out: &Path,
    progress: &mut dyn FnMut(usize),
) -> Result<(), String> {
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let silent = folder.join("silent.mp4");
    let mut video = Command::new(ffmpeg)
        .args(["-y", "-v", "error", "-f", "rawvideo", "-pix_fmt", "rgba"])
        .args(["-s", &format!("{}x{}", WIDTH as u32, HEIGHT as u32)])
        .args(["-r", &FPS.to_string(), "-i", "-"])
        .args(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "20"])
        .arg(&silent)
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut sink = video.stdin.take().ok_or("no pipe to ffmpeg")?;
    let place = painted(&place_svg(&comic.place, &comic.episode))?;
    let mut lengths = Vec::new();
    let mut voices = Vec::new();
    let mut elapsed = 0.0;
    for (n, scene) in comic.scenes.iter().enumerate() {
        progress(n + 1);
        let heard = narrate(speech, ffmpeg, folder, n, scene)?;
        let spoken = heard.as_ref().map_or_else(
            || 0.4 * scene.line.split_whitespace().count() as f64,
            |(_, seconds, _)| *seconds,
        );
        let seconds = scene_seconds(spoken);
        let cuts = beats(seconds);
        let master = painted(&scene_svg_with(scene, &comic.cast, &comic.objects, n))?;
        let times = heard
            .as_ref()
            .and_then(|(_, _, words)| words.clone())
            .unwrap_or_else(|| word_times(&scene.line, spoken.max(0.5)));
        let marks = cut_points(&times, seconds, cuts);
        let chunks = chunked(&scene.line);
        let mut captions: HashMap<(usize, usize), Picture> = HashMap::new();
        let frames = (seconds * f64::from(FPS)).round() as u32;
        for frame in 0..frames {
            let second = f64::from(frame) / f64::from(FPS);
            // A long scene is cut again so that no shot is held for more than about 3 s.
            let beat = marks.iter().filter(|at| second >= **at).count();
            let begin = beat
                .checked_sub(1)
                .and_then(|b| marks.get(b))
                .copied()
                .unwrap_or(0.0);
            let end = marks.get(beat).copied().unwrap_or(seconds);
            let (share, left, top) = reframe(
                beat as u32,
                view(movement(scene, n), second - begin, end - begin),
            );
            let (w, h, share) = (WIDTH as f32, HEIGHT as f32, share as f32);
            let area = Area {
                x: w * (1.0 - share) * left as f32,
                y: h * (1.0 - share) * top as f32,
                width: w * share,
                height: h * share,
            };
            let mut picture = master.resample(area, WIDTH as u32, HEIGHT as u32);
            if elapsed + second < PLACE_SECONDS {
                picture.over(&place, 0, 0);
            }
            if second < spoken + 0.2 {
                let key = lit_at(&times, &chunks, second);
                if let Entry::Vacant(slot) = captions.entry(key) {
                    let words = chunks.get(key.0).cloned().unwrap_or_default();
                    slot.insert(painted(&caption_svg(&words, key.1))?);
                }
                if let Some(caption) = captions.get(&key) {
                    picture.over(caption, 0, 0);
                }
            }
            sink.write_all(picture.data()).map_err(|e| e.to_string())?;
        }
        elapsed += seconds;
        lengths.push(seconds);
        voices.push(heard.map(|(file, _, _)| file));
    }
    let ending = painted(&end_svg(&comic.question, &comic.next))?;
    for _ in 0..(END_SECONDS * f64::from(FPS)) as u32 {
        sink.write_all(ending.data()).map_err(|e| e.to_string())?;
    }
    drop(sink);
    let done = video.wait().map_err(|e| e.to_string())?;
    if !done.success() {
        return Err("ffmpeg could not make the pictures into a video".to_owned());
    }
    lengths.push(END_SECONDS);
    voices.push(None);
    mix(ffmpeg, folder, &silent, &voices, &lengths, out)
}

/// The gain, in dB, that brings a mix measured at `measured` LUFS to `target`: none for
/// silence, and never more than 30 dB down or 20 dB up.
///
/// # Complexity
/// O(1).
pub fn gain_for(measured: f64, target: f64) -> f64 {
    if !measured.is_finite() || measured <= -70.0 {
        return 0.0;
    }
    (target - measured).clamp(-30.0, 20.0)
}

/// The integrated loudness, in LUFS, in what `ffmpeg`'s `ebur128` filter printed: the number
/// after the last `I:` of its summary.
///
/// # Complexity
/// O(n) in the length of the text.
pub fn integrated(printed: &str) -> Option<f64> {
    printed.lines().rev().find_map(|line| {
        let rest = line.trim().strip_prefix("I:")?;
        rest.split_whitespace().next()?.parse().ok()
    })
}

/// How loud the audio of `file` is, in LUFS, or `None` if it has none.
///
/// # Complexity
/// O(n) in the length of the audio.
pub fn loudness_of(ffmpeg: &Path, file: &Path) -> Option<f64> {
    loudness(ffmpeg, file)
}

/// How loud the audio of `file` is, in LUFS.
///
/// # Complexity
/// O(n) in the length of the audio.
fn loudness(ffmpeg: &Path, file: &Path) -> Option<f64> {
    let out = Command::new(ffmpeg)
        .args(["-nostats", "-i"])
        .arg(file)
        .args(["-af", "ebur128", "-f", "null", "-"])
        .output()
        .ok()?;
    integrated(&String::from_utf8_lossy(&out.stderr))
}

/// Lays the narration, each line padded to the length of its scene, under the silent video,
/// at one measured level with a limiter, as speech for short videos is mixed.
///
/// # Complexity
/// O(s) for s scenes, plus the time `ffmpeg` takes.
fn mix(
    ffmpeg: &Path,
    folder: &Path,
    silent: &Path,
    voices: &[Option<PathBuf>],
    lengths: &[f64],
    out: &Path,
) -> Result<(), String> {
    let mut command = Command::new(ffmpeg);
    command.args(["-y", "-v", "error"]);
    let mut graph = String::new();
    for (n, (voice, seconds)) in voices.iter().zip(lengths).enumerate() {
        match voice {
            Some(file) => {
                command.arg("-i").arg(file);
            }
            None => {
                command.args([
                    "-f",
                    "lavfi",
                    "-t",
                    &format!("{seconds:.3}"),
                    "-i",
                    "anullsrc=r=22050:cl=mono",
                ]);
            }
        }
        graph.push_str(&format!(
            "[{n}:a]aresample=22050,aformat=channel_layouts=mono,apad=whole_dur={seconds:.3},atrim=0:{seconds:.3}[a{n}];"
        ));
    }
    for n in 0..voices.len() {
        graph.push_str(&format!("[a{n}]"));
    }
    graph.push_str(&format!("concat=n={}:v=0:a=1[voice]", voices.len()));
    let narration = folder.join("narration.wav");
    let done = command
        .args(["-filter_complex", &graph, "-map", "[voice]"])
        .arg(&narration)
        .status()
        .map_err(|e| e.to_string())?;
    if !done.success() {
        return Err("ffmpeg could not join the narration".to_owned());
    }
    let gain = loudness(ffmpeg, &narration).map_or(0.0, |m| gain_for(m, TARGET_LUFS));
    let done = Command::new(ffmpeg)
        .args(["-y", "-v", "error", "-i"])
        .arg(silent)
        .arg("-i")
        .arg(&narration)
        .args([
            "-af",
            &format!("volume={gain:.2}dB,alimiter=limit=0.79:level=0"),
            "-map",
            "0:v",
            "-map",
            "1:a",
        ])
        .args(["-c:v", "copy", "-c:a", "aac", "-b:a", "128k", "-shortest"])
        .arg(out)
        .status()
        .map_err(|e| e.to_string())?;
    if done.success() {
        Ok(())
    } else {
        Err("ffmpeg could not lay the voice under the pictures".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_writer_is_told_to_plan_a_world_and_to_keep_the_time_and_place_the_idea_fixes() {
        let text = instructions();
        assert!(text.contains("First build the 'world'"));
        assert!(text.contains("keep every scene's 'mood' and 'setting' there"));
        assert!(text.contains("paddy") && text.contains("noon"));
    }

    #[test]
    fn a_thing_the_writer_draws_is_cleaned_and_shown_where_the_line_names_it() {
        let answer = r##"{"world":{"entities":["kerbau"],"relations":[]},
            "objects":[
              {"name":"buffalo","words":["Kerbau","kerbaunya"],"place":"ground","on_land":true,
               "svg":"<ellipse cx=\"50\" cy=\"60\" rx=\"38\" ry=\"22\" fill=\"#4a4a52\"/><circle cx=\"20\" cy=\"48\" r=\"12\" fill=\"#4a4a52\"/>"},
              {"name":"trick","words":["tipu"],"place":"held","on_land":true,
               "svg":"<script>alert(1)</script>"},
              {"name":"nowords","words":[],"place":"held","on_land":true,
               "svg":"<circle cx=\"5\" cy=\"5\" r=\"4\" fill=\"#fff\"/>"}],
            "place":"Sawah","episode":"Ep","question":"?","next":"n",
            "cast":[{"name":"Andi","skin":2,"hair":"short","shirt":1}],
            "scenes":[{"line":"Kerbau membajak sawah","shot":"empty","mood":"noon","setting":"paddy"},
                      {"line":"Andi melihat","shot":"lone","mood":"noon","setting":"paddy"},
                      {"line":"Hening","shot":"close","mood":"noon","setting":"paddy"}]}"##;
        let comic = read_draft(answer).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            comic.objects.len(),
            1,
            "the script and the nameless one are dropped"
        );
        assert_eq!(
            comic.objects.first().map(|o| o.words.clone()),
            Some(vec!["kerbau".to_owned(), "kerbaunya".to_owned()])
        );
        let named = scene_svg_with(&comic.scenes[0], &comic.cast, &comic.objects, 0);
        let other = scene_svg_with(&comic.scenes[1], &comic.cast, &comic.objects, 0);
        assert!(
            named.contains("#4a4a52"),
            "the buffalo is drawn where the line names it"
        );
        assert!(!other.contains("#4a4a52"));
        assert!(!named.contains("script"));
    }

    #[test]
    fn each_character_gets_an_age_and_a_build_and_the_morning_is_known() {
        let answer = r#"{"place":"S","episode":"E","question":"?","next":"n",
            "cast":[{"name":"Darto","skin":2,"hair":"short","shirt":1,"age":"elder","build":"stout"},
                    {"name":"Bayu","skin":1,"hair":"short","shirt":2,"age":"child","build":"slim"},
                    {"name":"X","skin":1,"hair":"short","shirt":2,"age":"giant","build":"huge"}],
            "scenes":[{"line":"Pagi","shot":"empty","mood":"morning","setting":"paddy"},
                      {"line":"Dua","shot":"lone","mood":"morning","setting":"paddy"},
                      {"line":"Tiga","shot":"close","mood":"morning","setting":"paddy"}]}"#;
        let comic = read_draft(answer).unwrap_or_else(|e| panic!("{e}"));
        let looks: Vec<_> = comic.cast.iter().map(|c| (c.age, c.build)).collect();
        assert_eq!(
            looks,
            [
                (Age::Elder, Build::Stout),
                (Age::Child, Build::Slim),
                (Age::Adult, Build::Average)
            ]
        );
        assert!(comic.scenes.iter().all(|s| s.mood == Mood::Morning));
        assert!(instructions().contains("a child, a farmer and a grandmother"));
    }

    #[test]
    fn the_world_comes_first_and_the_farmer_story_is_drawn_from_it() {
        let answer = r#"{"world":{"entities":["Andi","sawah","matahari","burung","orang-orangan","rokok"],
              "relations":[{"from":"orang-orangan","verb":"menakuti","to":"burung"},
                           {"from":"Andi","verb":"merokok","to":"rokok"},{"from":"","verb":"x","to":"y"}]},
            "place":"Sawah","episode":"Ep 1","question":"Siapa?","next":"Lanjut",
            "cast":[{"name":"Andi","skin":2,"hair":"scarf","shirt":1}],
            "scenes":[{"line":"Andi merokok di tengah sawah","shot":"lone","mood":"noon","setting":"paddy","who":0},
                      {"line":"Matahari siang menyengat","shot":"empty","mood":"noon","setting":"paddy"},
                      {"line":"Burung terbang mencari mangsa","shot":"empty","mood":"noon","setting":"paddy"},
                      {"line":"Orang-orangan menakuti burung","shot":"lone","mood":"noon","setting":"paddy","who":0}]}"#;
        let comic = read_draft(answer).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(comic.world.entities.len(), 6);
        assert_eq!(
            comic.world.relations.len(),
            2,
            "a relation without a side is dropped"
        );
        assert!(
            comic
                .scenes
                .iter()
                .all(|s| s.setting == Setting::Paddy && s.mood == Mood::Noon)
        );
        assert_eq!(comic.world.unnamed(&comic.scenes), Vec::<String>::new());
        let missing = World {
            entities: vec!["Andi".into(), "kerbau".into()],
            relations: Vec::new(),
        };
        assert_eq!(missing.unnamed(&comic.scenes), vec!["kerbau".to_owned()]);
    }

    #[test]
    fn the_agents_answer_becomes_scenes_and_bad_ones_are_dropped() {
        let answer = r#"{"place":"Gurun","episode":"Ep 1","question":"Siapa?","next":"Lanjut",
            "cast":[{"name":"Darma","skin":9,"hair":"scarf","shirt":2,"beard":true}],
            "scenes":[{"line":"Satu","shot":"crowd","mood":"storm","setting":"sea","rows":99},
                      {"line":"Dua","shot":"close","mood":"night","setting":"ice","face":"sad","who":7},
                      {"line":"Tiga","shot":"lone","mood":"dusk","setting":"mars","melting":true,"prop":"boat"},
                      {"line":"","shot":"empty","mood":"dusk"},
                      {"line":"Lima","shot":"dragon","mood":"dusk"}]}"#;
        let comic = read_draft(answer).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(comic.scenes.len(), 3);
        assert_eq!(comic.cast.len(), 1);
        assert_eq!(
            comic.cast.first().map(|c| (c.skin, c.hair, c.beard)),
            Some((3, Hair::Scarf, true))
        );
        let first = comic.scenes.first().map(|s| (s.shot, s.setting));
        assert_eq!(first, Some((Shot::Crowd { rows: 12 }, Setting::Sea)));
        let second = comic.scenes.get(1);
        assert_eq!(second.map(|s| (s.face, s.who)), Some((Face::Sad, 0)));
        let third = comic.scenes.get(2);
        assert_eq!(
            third.map(|s| (s.setting, s.prop, s.shot)),
            // The agent asked for a boat in the desert: a boat cannot be there, so it is dropped.
            Some((Setting::Desert, Prop::None, Shot::Lone { melting: true }))
        );
        assert!(read_draft("not json").is_err());
        assert!(read_draft(r#"{"scenes":[]}"#).is_err());
    }

    #[test]
    fn the_gain_aims_at_the_target_and_leaves_silence_alone() {
        assert!((gain_for(-24.0, -16.0) - 8.0).abs() < 1e-9);
        assert!((gain_for(-10.0, -16.0) + 6.0).abs() < 1e-9);
        assert!((gain_for(-60.0, -16.0) - 20.0).abs() < 1e-9);
        assert_eq!(gain_for(-90.0, -16.0), 0.0);
        assert_eq!(gain_for(f64::NAN, -16.0), 0.0);
    }

    #[test]
    fn the_loudness_is_read_from_the_end_of_the_summary() {
        let printed = "[Parsed_ebur128_0] t: 1.0 M: -20 S: -21 I: -30.0 LUFS\n\
                       Summary:\n\n  Integrated loudness:\n    I:         -22.4 LUFS\n    Threshold: -32.4 LUFS\n";
        assert_eq!(integrated(printed), Some(-22.4));
        assert_eq!(integrated("nothing here"), None);
    }

    #[test]
    fn rendering_tells_which_scene_it_has_reached() {
        let Some(ffmpeg) = ["/opt/homebrew/bin/ffmpeg", "/usr/local/bin/ffmpeg"]
            .iter()
            .map(Path::new)
            .find(|p| p.is_file())
        else {
            return; // without ffmpeg there is nothing to render with
        };
        let lines = vec!["Satu.".to_owned(), "Dua.".to_owned()];
        let comic = from_lines("Uji", &lines).unwrap();
        let folder = std::env::temp_dir().join(format!("sanggar-progress-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let off = Speech {
            provider: "off".into(),
            ..Speech::default()
        };
        let mut seen = Vec::new();
        let out = folder.join("out.mp4");
        render(&comic, &off, ffmpeg, &folder, &out, &mut |n| seen.push(n)).unwrap();
        assert_eq!(seen, vec![1, 2]);
        assert!(out.is_file());
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn lines_written_by_hand_become_a_comic_that_changes_as_it_goes() {
        let lines: Vec<String> = (1..=8).map(|n| format!("Baris {n}")).collect();
        let comic = from_lines("Desa Sunyi", &lines).unwrap();
        assert_eq!(comic.scenes.len(), 8);
        assert_eq!(comic.place, "Desa Sunyi");
        assert!(sanggar_core::comic::repeats(&comic.scenes).is_empty());
        assert_eq!(comic.scenes.first().map(|s| s.mood), Some(Mood::Dusk));
        assert_eq!(comic.scenes.last().map(|s| s.mood), Some(Mood::Night));
        assert!(from_lines("x", &[]).is_err());
        assert!(from_lines("x", &vec!["a".to_owned(); 17]).is_err());
        assert!(from_lines("x", &["a".repeat(201)]).is_err());
    }

    #[test]
    fn the_narration_is_acted_with_the_feeling_of_the_picture() {
        let scene = |face, mood| Scene {
            mood,
            setting: Setting::Desert,
            shot: Shot::Empty,
            face,
            who: 0,
            prop: Prop::None,
            line: "x".into(),
        };
        assert_eq!(feeling(&scene(Face::Sad, Mood::Dusk)), "[sad]");
        assert_eq!(feeling(&scene(Face::Angry, Mood::Night)), "[angry]");
        assert_eq!(feeling(&scene(Face::Calm, Mood::Night)), "[whispers]");
        assert_eq!(feeling(&scene(Face::Calm, Mood::Dusk)), "");
    }

    #[test]
    fn a_short_line_still_gets_its_two_seconds() {
        assert!((scene_seconds(0.3) - LEAST).abs() < 1e-9);
        assert!((scene_seconds(3.0) - 3.45).abs() < 1e-9);
    }

    #[test]
    fn the_lit_word_follows_the_voice_across_chunks() {
        let line = "air matamu jatuh di atas sumur";
        let times = word_times(line, 3.0);
        let chunks = chunked(line);
        assert_eq!(lit_at(&times, &chunks, 0.0), (0, 0));
        let last = lit_at(&times, &chunks, 99.0);
        assert_eq!(last.0, chunks.len() - 1);
        let (chunk, word) = lit_at(&times, &chunks, 1.5);
        assert!(chunks.get(chunk).is_some_and(|c| word < c.len()));
    }
}
