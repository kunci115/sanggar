//! The agent that turns a topic into an explainer: what it is told, what it may answer and how
//! its answer is made safe. It names places, things and actions from fixed lists; nothing it
//! writes is ever run.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// How to write and picture a short video, built in.
const SKILL: &str = include_str!("../../../helpers/director/SKILL.md");
/// How much of the person's own skills is read, so the model's memory is not overrun.
const OWN_SKILLS: usize = 6000;

/// Where a scene can be set (`PLACES` in helpers/stage/world.py).
pub const PLACES: [&str; 7] = [
    "park", "city", "room", "office", "night", "desert", "studio",
];

/// What a thing can do. People and vehicles can also travel, which the 3D program decides.
pub const ACTIONS: [&str; 9] = [
    "appear", "grow", "shrink", "fall", "shake", "bounce", "rise", "spin", "still",
];

/// Everything that can stand in a scene, with what it can stand for.
pub const THINGS: [(&str, &str); 60] = [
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
}

/// A scene put together from parts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shot {
    /// A name from [`PLACES`].
    #[serde(default)]
    pub place: String,
    /// One to three things, the most important first.
    #[serde(default)]
    pub things: Vec<Prop>,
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
/// O(1): the list is fixed.
fn known(thing: &str) -> bool {
    THINGS.iter().any(|(name, _)| *name == thing)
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
        "You write and direct a short vertical 3D explainer. Answer with JSON only, 5 to 7 scenes. \
         'line' is what the narrator says, in the language of the request, at most 90 characters. \
         Each scene has a 'place' and 2 or 3 'things', each with an 'action'.\n\n{SKILL}\n{own}\n\
         The things and what each can stand for: {}.",
        things.join("; ")
    )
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
        "scenes": { "type": "array", "minItems": 4, "maxItems": 8, "items": scene } } })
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

/// The agent's answer made safe: unknown names replaced, lengths kept, places varied.
///
/// # Complexity
/// O(n) in the size of the answer.
pub fn read(answer: &str) -> Result<Draft, String> {
    let found: Value =
        serde_json::from_str(answer).map_err(|_| "the agent did not answer with JSON")?;
    let scenes = found.get("scenes").and_then(Value::as_array);
    let mut draft = Draft::default();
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
            });
        }
        let asked = text("place");
        let mut place = PLACES.iter().position(|p| *p == asked).unwrap_or(0);
        // A third scene in the same place would look stuck.
        let last_two = draft.shots.iter().rev().take(2);
        if draft.shots.len() >= 2
            && last_two
                .clone()
                .all(|s| Some(&s.place.as_str()) == PLACES.get(place))
        {
            place = (place + 1) % PLACES.len();
        }
        draft.lines.push(line);
        draft.signs.push(tidy(text("sign"), 24));
        draft.shots.push(Shot {
            place: PLACES.get(place).copied().unwrap_or("park").to_owned(),
            things,
        });
    }
    if draft.lines.len() < 2 {
        return Err("the agent wrote too little; try describing the topic again".to_owned());
    }
    Ok(draft)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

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
}
