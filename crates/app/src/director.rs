//! The agent that turns a topic into an explainer: what it is told, what it may answer and how
//! its answer is made safe. It names places, things and actions from fixed lists; nothing it
//! writes is ever run.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::entities::{
    DRAWN_NOW, Entity, Policy, Resolution, Resolved, Role, Wanted, budgeted, crowd, detect, dried,
    matching, resolve, sank, stood_in, wanted, weather,
};
use crate::recipes::{Recipes, is_built};

/// How to write and picture a short video, built in.
const SKILL: &str = include_str!("../../../helpers/director/SKILL.md");
/// How much of the person's own skills is read, so the model's memory is not overrun.
const OWN_SKILLS: usize = 6000;

/// Where a scene can be set (`PLACES` in helpers/stage/world.py).
pub const PLACES: [&str; 15] = [
    "park",
    "city",
    "room",
    "office",
    "night",
    "desert",
    "studio",
    "sea",
    "beach",
    "forest",
    "mountain",
    "snow",
    "space",
    "underwater",
    "river",
];

/// What a thing can do. People and vehicles can also travel, which the 3D program decides.
pub const ACTIONS: [&str; 11] = [
    "appear",
    "grow",
    "shrink",
    "fall",
    "shake",
    "bounce",
    "rise",
    "spin",
    "still",
    "sink",
    "hop_across",
];

/// Everything that can stand in a scene, with what it can stand for.
pub const THINGS: [(&str, &str); 65] = [
    ("person", "a human"),
    ("tree", "nature, growth"),
    ("plant", "small start, growing"),
    ("heart", "health, love"),
    ("brain", "mind, thinking, habit"),
    ("apple", "fruit, healthy eating"),
    ("house", "home, rent"),
    ("building", "company, city"),
    ("shop", "store, seller"),
    ("factory", "production, industry"),
    ("bank", "bank, loan, interest"),
    ("hospital", "hospital, illness"),
    ("car", "car"),
    ("motorbike", "motorcycle"),
    ("truck", "delivering goods"),
    ("bus", "public transport"),
    ("plane", "flying, travel"),
    ("rocket", "fast growth, launch"),
    ("ship", "sea trade, import"),
    ("train", "metro or commuter train, rail line"),
    ("station", "train or metro station, platform"),
    ("tunnel", "underground line, tunnel"),
    ("crane", "construction site, building works"),
    ("excavator", "digging, groundwork"),
    ("coins", "savings, small money"),
    ("money", "salary, cash"),
    ("wallet", "spending money"),
    ("piggy_bank", "saving up"),
    ("parcel", "online order"),
    ("shopping_bag", "buying"),
    ("cart", "online or grocery shopping"),
    ("chart_up", "increase, profit"),
    ("chart_down", "decrease, loss"),
    ("arrow_up", "goes up"),
    ("arrow_down", "goes down"),
    ("check", "yes, solution"),
    ("cross", "no, wrong, stop"),
    ("question", "why, unsure"),
    ("warning", "danger, careful"),
    ("flag", "goal, target"),
    ("trophy", "success"),
    ("phone", "apps, subscriptions, social media"),
    ("laptop", "work, internet"),
    ("book", "notes, recording, studying"),
    ("bed", "sleep, rest"),
    ("chair", "sitting"),
    ("cup", "coffee, drink"),
    ("bottle", "drinking water"),
    ("food", "meals, eating out"),
    ("cigarette", "smoking"),
    ("medicine", "treatment"),
    ("clock", "time, deadline"),
    ("calendar", "date, month, schedule"),
    ("lightbulb", "idea, tip"),
    ("lock", "locked, security"),
    ("shield", "protection, safety fund"),
    ("gear", "system, automation"),
    ("magnifier", "checking, research"),
    ("globe", "world"),
    ("fire", "burning money, urgent"),
    ("water_drop", "water, leak"),
    ("rain", "bad times, emergency"),
    ("sun", "morning, good days"),
    ("rock", "obstacle, burden"),
    ("gold", "gold, investment"),
];

/// One thing in a scene and what it does.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Prop {
    /// A name from [`THINGS`].
    pub thing: String,
    /// A name from [`ACTIONS`].
    pub action: String,
    /// How many of it stand there, up to [`CROWD`]; 0 and 1 mean one.
    #[serde(default)]
    pub count: u32,
}

/// Most copies of a thing drawn in one place.
pub const CROWD: u32 = 5;

/// A scene put together from parts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shot {
    /// A name from [`PLACES`].
    #[serde(default)]
    pub place: String,
    /// One to three things, the most important first.
    #[serde(default)]
    pub things: Vec<Prop>,
    /// Water and weather the 3D program draws: `flood`, `rain`, `storm`, `night`.
    #[serde(default)]
    pub weather: Vec<String>,
}

impl Shot {
    /// Whether every name is known and there is something to look at.
    ///
    /// # Complexity
    /// O(t) for t things.
    pub fn drawable(&self) -> bool {
        PLACES.contains(&self.place.as_str())
            && (1..=3).contains(&self.things.len())
            && self
                .things
                .iter()
                .all(|p| known(&p.thing) && ACTIONS.contains(&p.action.as_str()))
    }
}

/// Whether the 3D program can make this thing.
///
/// # Complexity
/// O(1): the list is fixed, and a built name is checked by its length.
fn known(thing: &str) -> bool {
    THINGS.iter().any(|(name, _)| *name == thing) || is_built(thing)
}

/// What the agent wrote, ready to be edited: one line, sign and shot a scene.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Draft {
    /// What is said.
    pub lines: Vec<String>,
    /// The words on top.
    pub signs: Vec<String>,
    /// What is seen.
    pub shots: Vec<Shot>,
    /// Things the story asked for that nothing could stand for; they appear as words.
    pub wanted: Vec<Wanted>,
    /// Real things the catalog stood in for, which a shape made from a picture would replace.
    pub stood_in: Vec<Wanted>,
    /// What was built from shapes for the scenes, by name.
    pub recipes: Recipes,
    /// The setting painted behind every scene, in words; empty keeps the built places.
    pub backdrop: String,
}

/// What the agent is told: its task, the skills and the things it may use. The person's own
/// `.md` files in `skills` are read after the built-in one, in name order.
///
/// # Complexity
/// O(s + k log k) for s bytes of skills in k files.
pub fn instructions(skills: &Path) -> String {
    let mut own: Vec<_> = std::fs::read_dir(skills)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "md"))
        .collect();
    own.sort();
    let own: String = own
        .iter()
        .filter_map(|path| std::fs::read_to_string(path).ok())
        .collect::<Vec<_>>()
        .join("\n");
    let own: String = own.chars().take(OWN_SKILLS).collect();
    let things: Vec<String> = THINGS
        .iter()
        .map(|(name, means)| format!("{name} = {means}"))
        .collect();
    format!(
        "You write and direct a short vertical 3D explainer. Answer with JSON only, 7 or 8 scenes. \
         'line' is what the narrator says, at most 55 characters (one short sentence, a cut every few seconds keeps people watching), in exactly the language the request is written in: an English request gets English lines, an Indonesian request Indonesian lines, and never another language. \
         Each scene has a 'place' and 1 to 3 'things', each with an 'action'. Put in a scene only what its line is about: never add water, rain, arrows or any other thing just to fill the picture. An action must mean something: use 'still' when nothing changes, and let at least one scene be still. \
         'backdrop' is the setting all scenes share, painted by a picture model as a wide empty view: say where it is, its light and its mood in English, at most 25 words, with no people, text or logos in it (for example a bright motorcycle showroom with a polished floor and glass walls).\n\n{SKILL}\n{own}\n\
         The things and what each can stand for: {}.",
        things.join("; ")
    )
}

/// What a capable agent is first asked to do: think before it writes. Used only when a cloud
/// agent is switched on; a small local model would not follow so long a way.
pub const PLAN_TASK: &str = "You plan a short vertical explainer film before anyone writes it. \
    Answer with JSON only. Decide: 'idea' (the one thing the viewer can repeat afterwards), \
    'audience' (who is watching and what they already worry about), 'hook' (a first line that \
    starts inside the viewer's own problem, no greeting), 'comparison' (one everyday comparison \
    that carries the whole film, or empty), 'hardest_scene' (the scene that is hardest to picture, \
    to be shown in the first half), 'backdrop' (one place, light and mood for a picture model, in \
    English, at most 25 words, no people or text) and 'beats' (7 or 8 short notes, one per scene, \
    each saying what changes on screen and what it means to the viewer; one beat may be stillness). \
    Never invent numbers, names or quotes.";

/// The questions a reviewer asks of a draft, one by one.
pub const REVIEW_TASK: &str = "You are the editor of a short vertical 3D film. You get the \
    request, the plan and a draft in JSON. Check the draft against the plan and rewrite it better, \
    answering in the same JSON form as the draft. Check: does the first line start inside the \
    viewer's problem? Does each line add one new fact and never repeat the one before? Is every \
    line at most 55 characters, spoken, in the language of the request? Does each action mean \
    something (otherwise 'still'), and is at least one scene still? Does each cut either keep one \
    thing as a bridge or change place and things together? Is the hardest scene in the first half? \
    Is any thing there only to fill the picture? Does any line use hype words, an invented number, \
    name or claim, or an em dash? Does the 'backdrop' fit the plan? Does the last \
    line say what to do next? Fix what fails, keep what works, and add nothing that is not asked for.";

/// What a capable agent that can see is asked about a made 3D object before it is put in a
/// film. The first picture is the one the mesh was made from, then four views of the mesh.
pub const APPRAISE_TASK: &str = "You inspect one 3D object before it is placed in a short \
    product or explainer film. Picture 1 is the drawing the mesh was made from; pictures 2 to 5 \
    are the mesh seen from the front, the side, the back and from above. Judge only what you see. \
    Is it recognisably the named thing, whole and in one piece (not flat, melted, hollow or \
    broken into fragments), with the parts that make the thing what it is, standing the right way \
    up, with plausible colours? Answer 'keep' if it can be shown large on screen, 'redraw' if a \
    better drawing would probably fix it, or 'drop' if it is hopeless. In 'flaw' say in one \
    sentence what is wrong (or empty). In 'fix' give at most 20 English words to add to the \
    drawing prompt so the next drawing avoids the flaw (or empty).";

/// What a capable agent is asked to write to make a man-made object: a Blender script.
pub const SCULPT_TASK: &str = "You write Blender 4 Python (bpy) scripts that model ONE object \
    for a short film. Only import bpy, bmesh, math, mathutils or random; no files, no network, \
    no lights, no camera, no world, no rendering: the scene is empty and the studio does the rest. \
    Z is up. Build the object standing on z = 0, centred on x and y, in real proportions. Make it \
    read at a glance: its defining parts all there and clearly separate (a handle, a lid, buttons, \
    legs), bevelled edges, smooth shading, and every part TOUCHING OR OVERLAPPING the part it hangs \
    from: nothing may float. Give each part a Principled BSDF material with a believable base \
    colour (a glowing part: a bright flat colour); the studio reads only that base colour. Keep it \
    under 150000 vertices. Answer JSON: {\"code\": \"...python...\"}. If you are given an \
    earlier script with an error or a flaw to fix, return the whole corrected script.";

/// What the agent that can see is asked about a scripted object: four views of it, no drawing.
pub const SCULPT_REVIEW_TASK: &str = "You inspect one 3D object made by a Blender script, before it \
    is placed in a short film. The four pictures show it from the front, the side, the back and \
    from above. Judge only what you see. Is it recognisably the named thing, whole, in real \
    proportions, with its defining parts present, all parts connected (nothing floating or \
    detached), upright, with plausible colours and nothing too dark or too bright to read? Answer \
    'keep' if it can be shown large on screen, or 'redraw' if the script can be fixed, or 'drop' \
    if it is hopeless. In 'flaw' say in one sentence what is wrong (or empty). In 'fix' say what \
    to change in the script, concretely (lengths, positions, parts), in at most 40 words (or empty).";

/// What a capable agent is asked first about a made object: one piece or many parts.
pub const PARTS_TASK: &str = "You plan how to build one real object for a 3D film. Decide \
    'modular': false if one script can build it as a single piece (an umbrella, a bottle, a \
    chair, a speaker), true if it is a machine of many different components (a vehicle, an \
    appliance, an instrument). If modular, list 6 to 12 'parts'. Each part: 'name' (snake_case), \
    'how' = 'photo' when that part, detached, can be photographed alone as a spare part (a wheel, \
    a fork, a seat, an exhaust, a mirror, a lamp, a tank, an engine block, a propeller), or \
    'script' for structure that only exists attached (a frame, a swingarm, a body shell, a tail \
    section, connecting bars), 'draw' = for a photo part the prompt for a picture model: 'spare \
    part catalogue photo of the detached <part> alone, seen from the object's left side with its \
    front pointing to the right, plain white background, nothing else'; for a script part a short \
    description of its shape, 'center' [x, y, z] and 'size' [x, y, z] of its bounding box in \
    metres, all in ONE frame: x along the length (front at +x, centred on 0), y across the width \
    (centred on 0), z up from the ground (z = 0). Parts touch their neighbours; a symmetric pair \
    (two fork legs) is ONE part. If not modular, leave 'parts' empty.";

/// What the agent is asked about a picture drawn for one part.
pub const PART_PICTURE_TASK: &str = "A picture model was asked to draw ONE detached part of an \
    object, alone, to be turned into a 3D mesh. Look at the picture. Answer 'keep' if it shows \
    that single part alone on a plain background, whole and unobstructed, seen from the side; \
    'redraw' if it shows more than the part (the whole object, a rider, other parts), is cropped, \
    or is seen from the wrong side; 'drop' if it is hopeless. In 'flaw' say what is wrong \
    (or empty); in 'fix' give at most 20 English words to add to the prompt (or empty).";

/// What the agent is asked about an object assembled from parts.
pub const ASSEMBLY_REVIEW_TASK: &str = "You inspect an object assembled from separately made \
    parts, before it is placed in a short film. The four pictures show it from the front, the \
    side, the back and from above. Judge only what you see: is it one recognisable whole, parts \
    in the right places and proportions, nothing floating apart, mirrored, too big or too small, \
    no stray whole objects inside it? Answer 'keep' if it can be shown large on screen, 'redraw' \
    if moving or resizing parts would fix it, 'drop' if it is hopeless. In 'flaw' say what is \
    wrong (or empty). In 'moves' list the parts to change: 'name', and the new 'center' and \
    'size' [x, y, z] of its box in metres, in the same frame as the parts list you are given.";

/// One part of a modular object: where it goes and how it is made.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    /// Snake-case name, also the file of its mesh.
    pub name: String,
    /// Photographed (`true`) or built from a script (`false`).
    pub photo: bool,
    /// The prompt for a picture, or the description for a script.
    pub draw: String,
    /// The middle of its box, in metres, in the shared frame.
    pub center: [f64; 3],
    /// The size of its box, in metres.
    pub size: [f64; 3],
}

/// The schema of the answer about how to build an object.
///
/// # Complexity
/// O(1).
pub fn parts_schema() -> Value {
    let text = json!({ "type": "string" });
    let three = json!({ "type": "array", "items": { "type": "number" } });
    json!({ "type": "object", "required": ["modular", "parts"], "properties": {
        "modular": { "type": "boolean" },
        "parts": { "type": "array", "items": { "type": "object",
            "required": ["name", "how", "draw", "center", "size"],
            "properties": { "name": text, "how": { "enum": ["photo", "script"] },
                "draw": text, "center": three, "size": three } } } } })
}

/// Three finite numbers, none beyond a hundred, from a JSON list.
///
/// # Complexity
/// O(1).
fn three(value: &Value) -> Option<[f64; 3]> {
    let list = value.as_array()?;
    let at = |i: usize| {
        list.get(i)?
            .as_f64()
            .filter(|n| n.is_finite() && n.abs() <= 100.0)
    };
    (list.len() == 3).then_some([at(0)?, at(1)?, at(2)?])
}

/// Whether to build modularly, and the parts, from the agent's answer. Parts that cannot be
/// read, or that are too many or too few, give none.
///
/// # Complexity
/// O(p) for p parts.
pub fn parts_in(answer: &str) -> Option<(bool, Vec<Part>)> {
    let value: Value = serde_json::from_str(answer).ok()?;
    let modular = value.get("modular")?.as_bool()?;
    if !modular {
        return Some((false, Vec::new()));
    }
    let mut parts = Vec::new();
    for one in value.get("parts")?.as_array()? {
        let name: String = one
            .get("name")?
            .as_str()?
            .chars()
            .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '_')
            .take(30)
            .collect();
        let size = three(one.get("size")?)?;
        if name.is_empty()
            || size.iter().any(|n| *n <= 0.0)
            || parts.iter().any(|p: &Part| p.name == name)
        {
            return None;
        }
        parts.push(Part {
            name,
            photo: one.get("how")?.as_str()? == "photo",
            draw: one.get("draw")?.as_str()?.chars().take(400).collect(),
            center: three(one.get("center")?)?,
            size,
        });
    }
    (3..=12).contains(&parts.len()).then_some((true, parts))
}

/// The schema of the verdict on an assembled object.
///
/// # Complexity
/// O(1).
pub fn assembly_schema() -> Value {
    let text = json!({ "type": "string" });
    let three = json!({ "type": "array", "items": { "type": "number" } });
    json!({ "type": "object", "required": ["verdict", "flaw", "moves"], "properties": {
        "verdict": { "enum": ["keep", "redraw", "drop"] }, "flaw": text,
        "moves": { "type": "array", "items": { "type": "object",
            "required": ["name", "center", "size"],
            "properties": { "name": text, "center": three, "size": three } } } } })
}

/// A part to move: its name, new centre and new size.
pub type Move = (String, [f64; 3], [f64; 3]);

/// The verdict, the flaw and the moves from the agent's answer about an assembly.
///
/// # Complexity
/// O(m) for m moves.
pub fn assembly_in(answer: &str) -> Option<(Verdict, String, Vec<Move>)> {
    let value: Value = serde_json::from_str(answer).ok()?;
    let verdict = match value.get("verdict")?.as_str()? {
        "keep" => Verdict::Keep,
        "redraw" => Verdict::Redraw,
        "drop" => Verdict::Drop,
        _ => return None,
    };
    let flaw = value
        .get("flaw")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_owned();
    let moves = value
        .get("moves")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|m| {
            let size = three(m.get("size")?)?;
            (size.iter().all(|n| *n > 0.0)).then(|| {
                Some((
                    m.get("name")?.as_str()?.to_owned(),
                    three(m.get("center")?)?,
                    size,
                ))
            })?
        })
        .collect();
    Some((verdict, flaw, moves))
}

/// The schema of a script answer.
///
/// # Complexity
/// O(1).
pub fn sculpt_schema() -> Value {
    json!({ "type": "object", "required": ["code"], "properties": { "code": { "type": "string" } } })
}

/// The script in an answer; empty or missing is no script.
///
/// # Complexity
/// O(n) in the answer.
pub fn code_in(answer: &str) -> Option<String> {
    let value: Value = serde_json::from_str(answer).ok()?;
    let code = value.get("code")?.as_str()?.trim();
    (!code.is_empty() && code.len() <= 60_000).then(|| code.to_owned())
}

/// The schema of the verdict on an object.
///
/// # Complexity
/// O(1).
pub fn appraisal_schema() -> Value {
    let text = json!({ "type": "string" });
    json!({ "type": "object", "required": ["verdict", "flaw", "fix"],
        "properties": { "verdict": { "enum": ["keep", "redraw", "drop"] },
            "flaw": text, "fix": text } })
}

/// What the agent decided about an object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// Good enough for the film.
    Keep,
    /// Draw it again, with `fix` added to the prompt.
    Redraw,
    /// Not worth showing.
    Drop,
}

/// The verdict, the flaw and the words to add to the next drawing, from the agent's answer.
/// An answer that cannot be read is no verdict.
///
/// # Complexity
/// O(n) in the answer.
pub fn appraisal_in(answer: &str) -> Option<(Verdict, String, String)> {
    let value: Value = serde_json::from_str(answer).ok()?;
    let word = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned()
    };
    let verdict = match word("verdict").as_str() {
        "keep" => Verdict::Keep,
        "redraw" => Verdict::Redraw,
        "drop" => Verdict::Drop,
        _ => return None,
    };
    Some((
        verdict,
        word("flaw"),
        word("fix").chars().take(200).collect(),
    ))
}

/// The schema of the plan.
///
/// # Complexity
/// O(1).
pub fn plan_schema() -> Value {
    let text = json!({ "type": "string" });
    json!({ "type": "object",
        "required": ["idea", "audience", "hook", "hardest_scene", "backdrop", "beats"],
        "properties": { "idea": text, "audience": text, "hook": text, "comparison": text,
            "hardest_scene": text, "backdrop": text,
            "beats": { "type": "array", "minItems": 4, "maxItems": 8, "items": text } } })
}

/// The shape the answer must have.
///
/// # Complexity
/// O(t) for t things.
pub fn schema() -> Value {
    let names: Vec<&str> = THINGS.iter().map(|(name, _)| *name).collect();
    let prop = json!({ "type": "object", "required": ["thing", "action"],
        "properties": { "thing": { "enum": names }, "action": { "enum": ACTIONS } } });
    let scene = json!({ "type": "object", "required": ["line", "sign", "place", "things"],
        "properties": { "line": { "type": "string" }, "sign": { "type": "string" },
            "place": { "enum": PLACES },
            "things": { "type": "array", "minItems": 1, "maxItems": 3, "items": prop } } });
    json!({ "type": "object", "required": ["scenes"], "properties": {
        "backdrop": { "type": "string" },
        "scenes": { "type": "array", "minItems": 4, "maxItems": 8, "items": scene } } })
}

/// The setting the agent wants painted behind the film: one short line, empty if none.
///
/// # Complexity
/// O(n).
fn backdrop_in(answer: &Value) -> String {
    tidy(
        answer.get("backdrop").and_then(Value::as_str).unwrap_or(""),
        160,
    )
}

/// `text` as one line of at most `most` characters, cut between words where possible.
///
/// # Complexity
/// O(n).
fn tidy(text: &str, most: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= most {
        return flat;
    }
    let cut: String = flat.chars().take(most).collect();
    match cut.rsplit_once(' ') {
        Some((words, _)) => words.to_owned(),
        None => cut,
    }
}

impl Draft {
    /// The first `count` scenes only; the wants of later scenes are dropped.
    ///
    /// # Complexity
    /// O(n) in the size of the draft.
    #[must_use]
    pub fn first(mut self, count: usize) -> Self {
        self.lines.truncate(count);
        self.signs.truncate(count);
        self.shots.truncate(count);
        for want in &mut self.wanted {
            want.scenes.retain(|n| *n <= count);
        }
        self.wanted.retain(|want| !want.scenes.is_empty());
        let used: Vec<&String> = self
            .shots
            .iter()
            .flat_map(|s| &s.things)
            .map(|p| &p.thing)
            .collect();
        self.recipes.retain(|name, _| used.contains(&name));
        self
    }
}

/// The place for the next scene: the one asked for, unless two scenes in a row already stood
/// there, which would look stuck.
///
/// # Complexity
/// O(1): the lists are fixed.
fn next_place(asked: &str, before: &[Shot]) -> String {
    let mut place = PLACES.iter().position(|p| *p == asked).unwrap_or(0);
    let last_two = before.iter().rev().take(2);
    if before.len() >= 2
        && last_two
            .clone()
            .all(|s| Some(&s.place.as_str()) == PLACES.get(place))
    {
        place = (place + 1) % PLACES.len();
    }
    PLACES.get(place).copied().unwrap_or("park").to_owned()
}

/// The agent's answer made safe: unknown names replaced, lengths kept, places varied.
///
/// # Complexity
/// O(n) in the size of the answer.
pub fn read(answer: &str) -> Result<Draft, String> {
    let found: Value =
        serde_json::from_str(answer).map_err(|_| "the agent did not answer with JSON")?;
    let scenes = found.get("scenes").and_then(Value::as_array);
    let mut draft = Draft {
        backdrop: backdrop_in(&found),
        ..Draft::default()
    };
    for scene in scenes.into_iter().flatten().take(12) {
        let text = |key: &str| scene.get(key).and_then(Value::as_str).unwrap_or("");
        let line = tidy(text("line"), 120);
        if line.is_empty() {
            continue;
        }
        let mut things: Vec<Prop> = scene
            .get("things")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|one| serde_json::from_value::<Prop>(one.clone()).ok())
            .filter(|prop| known(&prop.thing))
            .take(3)
            .collect();
        for prop in &mut things {
            if !ACTIONS.contains(&prop.action.as_str()) {
                "appear".clone_into(&mut prop.action);
            }
        }
        if things.is_empty() {
            things.push(Prop {
                thing: "question".to_owned(),
                action: "appear".to_owned(),
                count: 1,
            });
        }
        let place = next_place(text("place"), &draft.shots);
        draft.lines.push(line);
        draft.signs.push(tidy(text("sign"), 24));
        draft.shots.push(Shot {
            place,
            things,
            ..Shot::default()
        });
    }
    if draft.lines.len() < 2 {
        return Err("the agent wrote too little; try describing the topic again".to_owned());
    }
    Ok(draft)
}

/// What the agent is told when it may name anything a scene needs: the same task, the same
/// skills, and the entity rules in place of a closed list.
///
/// # Complexity
/// O(s + k log k) as for [`instructions`].
pub fn instructions_open(skills: &Path) -> String {
    let base = instructions(skills);
    let (head, _) = base.split_once("\n\n").unwrap_or((&base, ""));
    let rest = base.get(head.len()..).unwrap_or("");
    let rest = rest
        .split("The things and what each can stand for:")
        .next()
        .unwrap_or("");
    let have: Vec<&str> = THINGS.iter().map(|(name, _)| *name).collect();
    let head = head.replace(
        "Each scene has a 'place' and 2 or 3 'things', each with an 'action'.",
        "Each scene has a 'place' and 'entities': 2 to 5 things the picture needs.",
    );
    format!(
        "{head}\n\nEach entity has: 'name' (in the language of the request, never another), 'english' (the same \
         in English, one or two words), 'kind' (object, creature, plant, building, symbol or \
         feature), 'about' (one short sentence on how it looks), 'size_cm' (how long its longest side is in real \
         life, in centimetres: a hammer 30, a camel 220, a boat 600), 'count' (how many), 'role' \
         (lead for what the line is about, support, or background) and 'action'. Name what the \
         line truly needs, even when it is not on the list below: a thing that is not on the list \
         is shown as a written label, and a wrong picture is worse than a label. Never use a \
         person to stand for a prophet, an angel or a holy figure. Show what the line says \
         literally, never as a metaphor: no light bulb for an order, no coin for a reward. \
         Water, rain, storm and night are drawn by the studio when the line says them, so \
         write the words in the line. Use a count above 1 for a crowd. A person speaks with \
         'still'; do not use 'shake' for a person. Use 'sink' for what goes under water. \
         What happened in the scene before still holds: after a flood the ground is wet and \
         what drowned stays gone.{rest}\n\
         Things the 3D program already has, which are used when a name fits: {}.",
        have.join(", ")
    )
}

/// The shape the open answer must have.
///
/// # Complexity
/// O(1): the lists are fixed.
pub fn schema_open() -> Value {
    let entity = json!({ "type": "object",
        "required": ["name", "english", "kind", "about", "count", "role", "action"],
        "properties": {
            "name": { "type": "string" }, "english": { "type": "string" },
            "kind": { "enum": ["object", "creature", "plant", "building", "symbol", "feature"] },
            "about": { "type": "string" },
            "size_cm": { "type": "integer", "minimum": 3, "maximum": 3000 },
            "count": { "type": "integer", "minimum": 1, "maximum": 50 },
            "role": { "enum": ["lead", "support", "background"] },
            "action": { "enum": ACTIONS } } });
    let scene = json!({ "type": "object", "required": ["line", "sign", "place", "entities"],
        "properties": { "line": { "type": "string" }, "sign": { "type": "string" },
            "place": { "enum": PLACES },
            "entities": { "type": "array", "minItems": 1, "maxItems": 6, "items": entity } } });
    json!({ "type": "object", "required": ["scenes"], "properties": {
        "backdrop": { "type": "string" },
        "scenes": { "type": "array", "minItems": 4, "maxItems": 8, "items": scene } } })
}

/// One entity of an open answer, or nothing if it has no name.
///
/// # Complexity
/// O(1).
fn entity_in(value: &Value) -> Option<Entity> {
    let text = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    let action = text("action");
    Some(Entity {
        name: text("name").trim().to_owned(),
        english: text("english"),
        kind: text("kind"),
        about: tidy(&text("about"), 160),
        size_cm: value
            .get("size_cm")
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
            .map_or(0, |n| n.clamp(3, 3000)),
        count: value
            .get("count")
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or(1),
        role: Role::parse(&text("role")),
        action: if ACTIONS.contains(&action.as_str()) {
            action
        } else {
            "appear".to_owned()
        },
    })
    .filter(|e| !e.name.is_empty())
}

/// The agent's open answer made safe and resolved: each name becomes an asset or a label, a
/// scene shows the first [`DRAWN_NOW`] assets, and what could not be made is reported. An
/// answer in the closed form is read as before.
///
/// # Complexity
/// O(n a) in the size of the answer and the alias list.
pub fn read_open(
    answer: &str,
    policy: &Policy,
    built: &dyn Fn(&Entity) -> Option<String>,
) -> Result<Draft, String> {
    let found: Value =
        serde_json::from_str(answer).map_err(|_| "the agent did not answer with JSON")?;
    let scenes: Vec<&Value> = found
        .get("scenes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(12)
        .collect();
    if !scenes.iter().any(|s| s.get("entities").is_some()) {
        return read(answer);
    }
    let mut draft = Draft {
        backdrop: backdrop_in(&found),
        ..Draft::default()
    };
    let mut all: Vec<Vec<Resolved>> = Vec::new();
    // Once the water has come it stays until the story says it went down.
    let mut flooded = false;
    for scene in scenes {
        let text = |key: &str| scene.get(key).and_then(Value::as_str).unwrap_or("");
        let line = tidy(text("line"), 120);
        if line.is_empty() {
            continue;
        }
        let asked: Vec<Entity> = scene
            .get("entities")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(entity_in)
            .collect();
        let (kept, _left_out) = budgeted(asked);
        let resolved: Vec<Resolved> = kept
            .into_iter()
            .map(|entity| {
                let (resolution, why) = resolve(&entity, policy, built);
                Resolved {
                    entity,
                    resolution,
                    why,
                }
            })
            .collect();
        // What a made thing stands for in the catalog, so the catalog's own is not added beside it.
        let stands_for: Vec<(&str, &str)> = resolved
            .iter()
            .filter_map(|r| match &r.resolution {
                Resolution::Custom(name) => Some((name.as_str(), matching(&r.entity)?)),
                _ => None,
            })
            .collect();
        let mut things: Vec<Prop> = Vec::new();
        for one in &resolved {
            let name = match &one.resolution {
                Resolution::Asset(name) => (*name).to_owned(),
                Resolution::Custom(name) => name.clone(),
                Resolution::Label(_) => continue,
            };
            if things.len() < DRAWN_NOW && things.iter().all(|p| p.thing != name) {
                // A person speaks; hands on the head is worry, which a story rarely means.
                let action = if name == "person" && one.entity.action == "shake" {
                    "still".to_owned()
                } else {
                    one.entity.action.clone()
                };
                things.push(Prop {
                    thing: name,
                    action,
                    count: one.entity.count.clamp(1, CROWD),
                });
            }
        }
        // What the line itself mentions is shown too, even when the agent left it out.
        for asset in detect(&line) {
            let replaced = stands_for.iter().any(|(_, stood)| *stood == asset);
            if !replaced && things.len() < DRAWN_NOW && things.iter().all(|p| p.thing != asset) {
                things.push(Prop {
                    thing: asset.to_owned(),
                    action: "appear".to_owned(),
                    count: if asset == "person" && crowd(&line) {
                        CROWD
                    } else {
                        1
                    },
                });
            }
        }
        // What cannot be drawn is written over the scene: the label is the honest picture.
        let label = resolved.iter().find_map(|r| match &r.resolution {
            Resolution::Label(words) => Some(words.as_str()),
            Resolution::Asset(_) | Resolution::Custom(_) => None,
        });
        let sign = tidy(label.unwrap_or_else(|| text("sign")), 24);
        // A story stays where it is; only the closed form rotates places to avoid a stuck look.
        let place = PLACES
            .iter()
            .find(|p| **p == text("place"))
            .map_or("park", |p| *p)
            .to_owned();
        // What sinks goes under, whatever the agent chose for it.
        if sank(&line) {
            let ships = |p: &Prop| {
                p.thing == "ship"
                    || stands_for
                        .iter()
                        .any(|(made, stood)| *made == p.thing && *stood == "ship")
            };
            for prop in things.iter_mut().filter(|p| ships(p)) {
                "sink".clone_into(&mut prop.action);
            }
        }
        let names = resolved
            .iter()
            .map(|r| format!("{} {}", r.entity.name, r.entity.english))
            .collect::<Vec<_>>()
            .join(" ");
        let mut kinds: Vec<String> = weather(&format!("{line} {names}"))
            .into_iter()
            .map(str::to_owned)
            .collect();
        if dried(&line) {
            flooded = false;
        } else if kinds.iter().any(|k| k == "flood") {
            flooded = true;
        } else if flooded {
            kinds.push("flooded".to_owned());
        }
        // The studio draws water and rain itself: a drop or a streak beside it is a symbol of
        // what is already there. The story goes on with what it was about.
        if !kinds.is_empty() {
            things.retain(|p| !matches!(p.thing.as_str(), "rain" | "water_drop" | "arrow_down"));
        }
        if things.is_empty() {
            let before = draft.shots.last().map(|shot| shot.things.clone());
            things = before.filter(|b| !b.is_empty()).unwrap_or_else(|| {
                vec![Prop {
                    thing: "question".to_owned(),
                    action: "appear".to_owned(),
                    count: 1,
                }]
            });
        }
        draft.lines.push(line.clone());
        draft.signs.push(sign);
        draft.shots.push(Shot {
            place,
            things,
            weather: kinds,
        });
        all.push(resolved);
    }
    if draft.lines.len() < 2 {
        return Err("the agent wrote too little; try describing the topic again".to_owned());
    }
    draft.wanted = wanted(&all);
    draft.stood_in = stood_in(&all);
    Ok(draft)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn the_agent_is_told_to_write_in_the_language_of_the_request_and_no_other() {
        let told = instructions(Path::new("/nonexistent"));
        assert!(
            told.contains("exactly the language the request is written in"),
            "{told}"
        );
        assert!(told.contains("never another language"), "{told}");
        assert!(instructions_open(Path::new("/nonexistent")).contains("never another"));
    }

    #[test]
    fn places_cover_water_mountains_snow_space_and_the_deep_as_well_as_towns() {
        for place in [
            "sea",
            "beach",
            "forest",
            "mountain",
            "snow",
            "space",
            "underwater",
        ] {
            assert!(PLACES.contains(&place), "{place} is not offered");
        }
        let unique: std::collections::BTreeSet<_> = PLACES.iter().collect();
        assert_eq!(unique.len(), PLACES.len(), "a place is listed twice");
    }

    #[test]
    fn the_lists_are_those_the_3d_program_knows() {
        let world = include_str!("../../../helpers/stage/world.py");
        let built: Vec<&str> = world
            .split("@thing\ndef ")
            .skip(1)
            .filter_map(|rest| rest.split_once('(').map(|(name, _)| name))
            .collect();
        assert_eq!(built.len() + 1, THINGS.len(), "every builder and `person`");
        for name in built {
            assert!(known(name), "{name} is built but not offered");
        }
        for place in PLACES {
            assert!(world.contains(&format!("\"{place}\": {place}")), "{place}");
        }
        for action in ACTIONS {
            assert!(world.contains(&format!("\"{action}\"")), "{action}");
        }
    }

    #[test]
    fn the_answer_is_made_safe() {
        let long = "word ".repeat(40);
        let answer = json!({ "scenes": [
            { "line": "One\ntwo", "sign": "A sign that is much too long to fit", "place": "room",
              "things": [{ "thing": "money", "action": "explode" }, { "thing": "dragon", "action": "appear" }] },
            { "line": "", "sign": "", "place": "room", "things": [] },
            { "line": long, "sign": "b", "place": "room", "things": [] },
            { "line": "Three.", "sign": "c", "place": "room", "things": [] },
        ] });
        let draft = read(&answer.to_string()).unwrap();
        assert_eq!(draft.lines.first().unwrap(), "One two");
        assert!(draft.lines.get(1).unwrap().chars().count() <= 120);
        assert!(draft.signs.first().unwrap().chars().count() <= 24);
        let first = draft.shots.first().unwrap();
        assert_eq!(first.things.len(), 1);
        assert_eq!(first.things.first().unwrap().action, "appear");
        assert!(draft.shots.iter().all(Shot::drawable));
        let places: Vec<&str> = draft.shots.iter().map(|s| s.place.as_str()).collect();
        assert_eq!(places, ["room", "room", "office"]);
        assert!(read("not json").is_err());
        assert!(read(r#"{"scenes":[]}"#).is_err());
    }

    #[test]
    fn an_open_answer_becomes_assets_labels_and_a_list_of_wants() {
        let entity = |name: &str, english: &str, role: &str| {
            json!({ "name": name, "english": english, "kind": "object", "about": "x",
                "count": 2, "role": role, "action": "grow" })
        };
        let answer = json!({ "scenes": [
            { "line": "Bahtera itu dibuat.", "sign": "Bahtera", "place": "desert",
              "entities": [entity("unta", "camel", "support"), entity("bahtera", "ark", "lead"),
                           entity("hujan", "rain", "background")] },
            { "line": "Nabi Nuh bekerja.", "sign": "Kerja", "place": "desert",
              "entities": [entity("Nabi Nuh", "prophet Noah", "lead"), entity("kapal", "ship", "support")] },
            { "line": "Air naik.", "sign": "Air", "place": "desert",
              "entities": [entity("unta", "camel", "lead")] },
        ] });
        let draft = read_open(&answer.to_string(), &Policy::standard(), &|_| None).unwrap();
        let things = |n: usize| -> Vec<&str> {
            draft.shots[n]
                .things
                .iter()
                .map(|p| p.thing.as_str())
                .collect()
        };
        assert_eq!(
            things(0),
            ["ship"],
            "the lead first, the camel is not an asset, and the rain is the studio's own"
        );
        assert_eq!(things(1), ["ship"], "no person stands for a prophet");
        assert_eq!(
            things(2),
            ["water_drop", "arrow_up"],
            "the line says water rises"
        );
        // A word is written over a scene whose subject cannot be drawn.
        assert_eq!(draft.signs[0], "unta");
        assert_eq!(draft.signs[1], "Nabi Nuh");
        assert_eq!(draft.wanted.len(), 1, "the prophet is policy, not a want");
        assert_eq!(draft.wanted[0].name, "unta");
        assert_eq!(draft.wanted[0].scenes, vec![1, 3]);
        assert!(draft.shots.iter().all(Shot::drawable));
        // The closed form still reads.
        let closed = json!({ "scenes": [
            { "line": "A", "sign": "a", "place": "room", "things": [{"thing":"money","action":"appear"}] },
            { "line": "B", "sign": "b", "place": "room", "things": [] }] });
        assert_eq!(
            read_open(&closed.to_string(), &Policy::standard(), &|_| None)
                .unwrap()
                .lines
                .len(),
            2
        );
        assert!(read_open("nope", &Policy::standard(), &|_| None).is_err());
    }

    #[test]
    fn a_draft_can_be_cut_to_its_first_scenes() {
        let entity = |name: &str| {
            json!({ "name": name, "english": name, "kind": "object",
            "about": "", "count": 1, "role": "lead", "action": "appear" })
        };
        let scene = |line: &str, name: &str| {
            json!({ "line": line, "sign": "s", "place": "room",
            "entities": [entity(name)] })
        };
        let answer =
            json!({ "scenes": [scene("A", "unta"), scene("B", "keledai"), scene("C", "unta")] });
        let draft = read_open(&answer.to_string(), &Policy::standard(), &|_| None).unwrap();
        assert_eq!(draft.wanted.len(), 2);
        let cut = draft.first(1);
        assert_eq!(
            (cut.lines.len(), cut.signs.len(), cut.shots.len()),
            (1, 1, 1)
        );
        assert_eq!(cut.wanted.len(), 1, "only what scene 1 wanted");
        assert_eq!(cut.wanted.first().map(|w| w.scenes.clone()), Some(vec![1]));
    }

    #[test]
    fn a_story_scene_gets_its_weather_its_crowd_and_a_speaking_person() {
        let entity = |name: &str, english: &str, count: u32, action: &str| {
            json!({ "name": name, "english": english, "kind": "creature", "about": "",
                "count": count, "role": "lead", "action": action })
        };
        let scene = |line: &str, entities: Value| json!({ "line": line, "sign": "s", "place": "desert", "entities": entities });
        let answer = json!({ "scenes": [
            scene("Air bah menenggelamkan semuanya.", json!([entity("kapal", "ship", 1, "grow")])),
            scene("Nuh berdakwah kepada kaum itu.", json!([entity("kaum", "people", 40, "shake")])),
            scene("Hujan turun di padang pasir.", json!([entity("orang", "man", 1, "shake")])),
            scene("Sore hari.", json!([entity("pohon", "tree", 1, "appear")])),
        ] });
        let draft = read_open(&answer.to_string(), &Policy::standard(), &|_| None).unwrap();
        assert_eq!(draft.shots[0].weather, ["flood"]);
        let crowd = &draft.shots[1].things[0];
        assert_eq!(
            (crowd.thing.as_str(), crowd.count, crowd.action.as_str()),
            ("person", CROWD, "still")
        );
        assert_eq!(
            draft.shots[2].weather,
            ["rain", "flooded"],
            "the flood of scene 1 still stands"
        );
        assert_eq!(draft.shots[3].weather, ["flooded"]);
        let places: Vec<&str> = draft.shots.iter().map(|s| s.place.as_str()).collect();
        assert_eq!(places, ["desert"; 4], "a story stays where it is");
        assert!(draft.shots.iter().all(Shot::drawable));
    }

    #[test]
    fn every_weather_the_words_name_is_one_the_3d_program_draws() {
        let world = include_str!("../../../helpers/stage/world.py");
        for kind in ["flood", "flooded", "rain", "storm", "night"] {
            assert!(
                world.contains(&format!("\"{kind}\" in kinds")),
                "{kind} is drawn"
            );
        }
        let said = weather("banjir hujan badai malam");
        assert_eq!(said, ["flood", "rain", "storm", "night"]);
        assert!(world.contains("def crowd_spots") && world.contains("\"count\""));
    }

    #[test]
    fn a_flood_stays_until_it_dries_and_what_drowns_goes_under() {
        let scene = |line: &str, thing: &str| {
            json!({ "line": line, "sign": "s", "place": "desert", "entities": [
                { "name": thing, "english": thing, "kind": "object", "about": "", "count": 1,
                  "role": "lead", "action": "appear" }] })
        };
        let answer = json!({ "scenes": [
            scene("Hujan turun deras.", "ship"),
            scene("Air bah datang.", "ship"),
            scene("Kapal orang sombong itu tenggelam.", "ship"),
            scene("Hanya bahtera Nuh yang terapung.", "ship"),
            scene("Air mulai surut.", "ship"),
            scene("Daratan tampak lagi.", "tree"),
        ] });
        let draft = read_open(&answer.to_string(), &Policy::standard(), &|_| None).unwrap();
        let weather = |n: usize| draft.shots[n].weather.clone();
        assert_eq!(weather(0), ["rain"]);
        assert_eq!(weather(1), ["flood"]);
        assert_eq!(weather(2), ["flooded"], "the water is already there");
        assert_eq!(weather(3), ["flooded"]);
        assert!(weather(4).is_empty(), "it went down");
        assert!(weather(5).is_empty());
        assert_eq!(draft.shots[2].things[0].action, "sink");
        assert_eq!(draft.shots[3].things[0].action, "appear");
        assert!(draft.shots.iter().all(Shot::drawable));
    }

    #[test]
    fn two_scenes_that_differ_only_in_weather_are_built_apart() {
        let stage = include_str!("../../../helpers/stage/stage.py");
        let key = stage
            .split("def key_of")
            .nth(1)
            .and_then(|r| r.split("def main").next())
            .unwrap();
        for part in ["kind", "place", "things", "custom", "weather"] {
            assert!(
                key.contains(&format!("cut.get(\"{part}\")"))
                    || key.contains(&format!("cut[\"{part}\"]")),
                "{part}"
            );
        }
        let world = include_str!("../../../helpers/stage/world.py");
        assert!(world.contains("\"sink\"") && ACTIONS.contains(&"sink"));
    }

    #[test]
    fn films_look_like_pictures_by_default_and_toys_only_when_asked() {
        let stage = include_str!("../../../helpers/stage/stage.py");
        assert!(stage.contains("job.get(\"look\", \"film\") == \"film\""));
        assert!(stage.contains("parts.GRADE[:]") && stage.contains("dof.use_dof"));
        let parts = include_str!("../../../helpers/stage/parts.py");
        assert!(
            parts.contains("def graded") && parts.contains("GRADE = [1.0, 1.0]"),
            "toy is the plain grade"
        );
    }

    #[test]
    fn a_made_ship_stands_alone_and_sinks_when_the_line_says_so() {
        let answer = json!({ "scenes": [
            { "line": "Bahtera itu tenggelam di lautan.", "sign": "x", "place": "desert", "entities": [
                { "name": "bahtera", "english": "ark", "kind": "object", "about": "",
                  "count": 1, "role": "lead", "action": "still" }] },
            { "line": "Orang menunggu.", "sign": "y", "place": "desert", "entities": [
                { "name": "orang", "english": "man", "kind": "creature", "about": "",
                  "count": 1, "role": "lead", "action": "still" }] },
            { "line": "Hari berlalu.", "sign": "z", "place": "desert", "entities": [
                { "name": "pohon", "english": "tree", "kind": "plant", "about": "",
                  "count": 1, "role": "lead", "action": "still" }] },
            { "line": "Selesai.", "sign": "w", "place": "desert", "entities": [
                { "name": "pohon", "english": "tree", "kind": "plant", "about": "",
                  "count": 1, "role": "lead", "action": "still" }] }] });
        let built = |e: &Entity| (e.name == "bahtera").then(|| "c_ark".to_owned());
        let draft = read_open(&answer.to_string(), &Policy::standard(), &built).unwrap();
        let seen: Vec<_> = draft.shots[0]
            .things
            .iter()
            .map(|p| (p.thing.as_str(), p.action.as_str()))
            .collect();
        assert_eq!(
            seen,
            [("c_ark", "sink")],
            "no catalog ship beside it, and it goes under"
        );
    }

    #[test]
    fn weather_is_not_also_drawn_as_symbols_and_the_story_keeps_its_subject() {
        let scene = |line: &str, thing: &str, english: &str, kind: &str| {
            json!({ "line": line, "sign": "s", "place": "desert", "entities": [
                { "name": thing, "english": english, "kind": kind, "about": "",
                  "count": 1, "role": "lead", "action": "still" }] })
        };
        let answer = json!({ "scenes": [
            scene("Kapal berdiri.", "kapal", "ship", "object"),
            scene("Banjir besar datang.", "tetes", "water drop", "symbol"),
            scene("Hari lain.", "pohon", "tree", "plant"),
            scene("Selesai.", "pohon", "tree", "plant")] });
        let draft = read_open(&answer.to_string(), &Policy::standard(), &|_| None).unwrap();
        assert!(draft.shots[1].weather.contains(&"flood".to_owned()));
        let flood: Vec<_> = draft.shots[1]
            .things
            .iter()
            .map(|p| p.thing.as_str())
            .collect();
        assert_eq!(
            flood,
            ["ship"],
            "no drop beside the water; the ship it floods round"
        );
    }

    #[test]
    fn huge_things_are_squeezed_so_the_camera_frames_them() {
        let world = include_str!("../../../helpers/stage/world.py");
        assert!(world.contains("def drawn_length(size_cm)"));
        assert!(world.contains("MESH_LEAST, MESH_MOST = 0.5, 3.0"));
        assert!(world.contains("k = drawn_length(size_cm) / longest"));
    }

    #[test]
    fn the_open_instructions_allow_any_name_and_still_list_what_exists() {
        let told = instructions_open(Path::new("/no/such"));
        assert!(told.contains("'english'") && told.contains("written label"));
        assert!(told.contains("ship, coins") || told.contains("ship"));
        assert!(!told.contains("The things and what each can stand for"));
        assert!(
            told.contains("Short vertical"),
            "the skills still come with it"
        );
        let schema = schema_open();
        assert!(schema.to_string().contains("entities"));
    }

    #[test]
    fn the_persons_own_skills_are_read_after_the_built_in_one() {
        let dir = std::env::temp_dir().join(format!("sanggar-skills-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("b.md"), "SECOND").unwrap();
        std::fs::write(dir.join("a.md"), "FIRST").unwrap();
        std::fs::write(dir.join("c.txt"), "NEVER").unwrap();
        let told = instructions(&dir);
        let at = |s: &str| told.find(s).unwrap();
        assert!(at("# Short vertical explainer") < at("FIRST") && at("FIRST") < at("SECOND"));
        assert!(!told.contains("NEVER") && told.contains("piggy_bank = saving up"));
        assert!(instructions(Path::new("/no/such")).contains("Short vertical"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_director_is_told_not_to_fill_a_scene_with_things_its_line_is_not_about() {
        let told = instructions(Path::new("/nonexistent"));
        assert!(told.contains("1 to 3 'things'"), "{told}");
        assert!(told.contains("never add water, rain, arrows"), "{told}");
        assert!(!told.contains("2 or 3 'things'"), "{told}");
    }

    #[test]
    fn the_director_and_its_editor_are_told_to_use_plain_words_and_invent_nothing() {
        let told = instructions(Path::new("/nonexistent"));
        for rule in [
            "Say only what is given",
            "No hype",
            "language of the request",
        ] {
            assert!(told.contains(rule), "{rule}");
        }
        assert!(REVIEW_TASK.contains("invented number"));
    }

    #[test]
    fn the_director_is_taught_that_motion_must_mean_something_and_stillness_is_allowed() {
        let told = instructions(Path::new("/nonexistent"));
        assert!(told.contains("An action must mean something"), "{told}");
        assert!(told.contains("at least one scene `still`"), "{told}");
        assert!(told.contains("Cut on purpose"), "{told}");
        assert!(
            told.contains("Two scenes in a row never say the same fact"),
            "{told}"
        );
        assert!(
            told.chars().count() < 6000 + 4000,
            "the skill stays short for a small model"
        );
    }

    #[test]
    fn a_scene_can_be_set_on_a_river_and_a_thing_can_cross_it() {
        assert!(PLACES.contains(&"river"));
        assert!(ACTIONS.contains(&"hop_across"));
        let world = include_str!("../../../helpers/stage/world.py");
        assert!(world.contains("\"river\": river") && world.contains("\"hop_across\"]"));
    }

    #[test]
    fn the_director_asks_for_many_short_scenes_so_the_film_cuts_often() {
        let told = instructions(Path::new("/nonexistent"));
        assert!(told.contains("7 or 8 scenes"), "{told}");
        assert!(told.contains("at most 55 characters"), "{told}");
    }

    #[test]
    fn a_mesh_whose_length_runs_towards_the_camera_is_turned_broadside() {
        // Found on a motorbike made from a side photo: it came out end-on and tiny.
        let world = include_str!("../../../helpers/stage/world.py");
        assert!(world.contains("turned broadside"), "the rule is explained");
        assert!(world.contains("1.25 * (max(wide) - min(wide))"));
    }
}
