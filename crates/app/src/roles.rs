//! Who does each job of a film, in one place: the writer, the pictures, the motion and the
//! voice, each on this Mac, online or off.
//!
//! The writer's and the voice's choices stay where they always were (`agent.json`,
//! `speech.json`); this module only reads and switches them together, and keeps the one
//! choice that had no home yet (who makes clips move) in `roles.json`. A role that has no
//! online service built in says so instead of offering a switch that does nothing.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::cloud::Agent;
use crate::speech::Speech;

/// Where a job is done.
pub const PLACES: [&str; 3] = ["local", "cloud", "off"];

/// The variable that holds the key of the online clip service.
const CLIP_KEY: &str = "ELEVENLABS_API_KEY";

/// The choices that have no file of their own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kept {
    /// Who makes pictures move: `local`, `cloud` or `off`.
    #[serde(default = "local")]
    pub motion: String,
    /// The online writer used last, so switching back to online returns to it.
    #[serde(default)]
    pub cloud_writer: String,
}

/// The default place of a job.
///
/// # Complexity
/// O(1).
fn local() -> String {
    "local".to_owned()
}

impl Default for Kept {
    /// Everything on this Mac.
    ///
    /// # Complexity
    /// O(1).
    fn default() -> Self {
        Self {
            motion: local(),
            cloud_writer: String::new(),
        }
    }
}

impl Kept {
    /// The choices kept in `file`; the defaults if there is none or it cannot be read.
    ///
    /// # Complexity
    /// O(1).
    #[must_use]
    pub fn load(file: &Path) -> Self {
        std::fs::read_to_string(file)
            .ok()
            .and_then(|text| serde_json::from_str::<Self>(&text).ok())
            .filter(|kept| PLACES.contains(&kept.motion.as_str()))
            .unwrap_or_default()
    }

    /// Keeps the choices in `file`.
    ///
    /// # Complexity
    /// O(1).
    pub fn save(&self, file: &Path) -> Result<(), String> {
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(file, text).map_err(|e| e.to_string())
    }
}

/// The three files the roles live in.
#[derive(Debug, Clone, Copy)]
pub struct Files<'a> {
    /// `agent.json`: the writer.
    pub agent: &'a Path,
    /// `speech.json`: the voice.
    pub speech: &'a Path,
    /// `roles.json`: the rest.
    pub kept: &'a Path,
}

/// Whether a variable holds something.
///
/// # Complexity
/// O(1).
fn has(variable: &str) -> bool {
    std::env::var(variable).is_ok_and(|key| !key.trim().is_empty())
}

/// One way of doing a job, as the page shows it.
///
/// # Complexity
/// O(1).
fn choice(place: &str, name: &str, ready: bool, why: &str, sends: &str) -> Value {
    json!({ "where": place, "name": name, "ready": ready,
        "why": if ready { "" } else { why }, "sends": sends })
}

/// Where the writer works now.
///
/// # Complexity
/// O(1).
fn writer_place(agent: &Agent) -> &'static str {
    if agent.is_cloud() { "cloud" } else { "local" }
}

/// Where the voice comes from now.
///
/// # Complexity
/// O(1).
fn voice_place(speech: &Speech) -> &'static str {
    if speech.is_cloud() {
        "cloud"
    } else if speech.is_off() {
        "off"
    } else {
        "local"
    }
}

/// The online writer to switch to: the one in use, else the one used last, else Claude.
///
/// # Complexity
/// O(1).
fn cloud_writer(agent: &Agent, kept: &Kept) -> String {
    if agent.is_cloud() {
        agent.provider.clone()
    } else if kept.cloud_writer == "openai" {
        "openai".to_owned()
    } else {
        "anthropic".to_owned()
    }
}

/// Every role with its choices, which one is on, whether it can work, and what it sends
/// away; then one word for the whole (`local`, `cloud` or `mix`) and the list of everything
/// that leaves the Mac as things stand.
///
/// # Complexity
/// O(1).
#[must_use]
pub fn summary(agent: &Agent, speech: &Speech, kept: &Kept) -> Value {
    let online = Agent {
        provider: cloud_writer(agent, kept),
        ..agent.clone()
    };
    let online_name = if online.provider == "openai" {
        "OpenAI-compatible service"
    } else {
        "Claude"
    };
    let need = |variable: &str| format!("put its key in the {variable} variable, then restart");
    let voice_online = Speech {
        provider: "elevenlabs".to_owned(),
        ..speech.clone()
    };
    let roles = json!([
        { "id": "writer", "label": "Writer and director", "now": writer_place(agent),
          "does": "turns your idea into scenes and narration",
          "choices": [
            choice("local", "A model on this Mac (Ollama)", true, "", ""),
            choice("cloud", online_name, online.has_key(), &need(&online.key_name()),
                "your idea and the script"),
          ] },
        { "id": "pictures", "label": "Pictures", "now": "local",
          "does": "draws every scene",
          "choices": [
            choice("local", "Z-Image, Blender and code on this Mac", true, "", ""),
            choice("cloud", "Online pictures", false, "no online picture service is built in yet", ""),
          ] },
        { "id": "motion", "label": "Motion", "now": kept.motion,
          "does": "makes a picture or a sentence into a moving clip",
          "note": "Kept for the next step: stories, ads and the anime look still move pictures on this Mac, whatever is chosen here.",
          "choices": [
            choice("local", "Wan on this Mac", true, "", ""),
            choice("cloud", "Veo through ElevenLabs", has(CLIP_KEY), &need(CLIP_KEY),
                "the prompt of each clip, and uses credits"),
            choice("off", "No motion: still pictures", true, "", ""),
          ] },
        { "id": "voice", "label": "Voice", "now": voice_place(speech),
          "does": "reads the narration aloud",
          "choices": [
            choice("local", "The voice of this Mac", true, "", ""),
            choice("cloud", "ElevenLabs", voice_online.has_key(), &need(&voice_online.key_name()),
                "the words of the film, and uses credits"),
            choice("off", "No voice: captions only", true, "", ""),
          ] },
    ]);
    let places = [
        writer_place(agent),
        kept.motion.as_str(),
        voice_place(speech),
    ];
    let preset = if places.iter().all(|p| *p == "local") {
        "local"
    } else if places.iter().all(|p| *p == "cloud") {
        "cloud"
    } else {
        "mix"
    };
    let leaves: Vec<String> = roles
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|role| {
            let now = role.get("now")?.as_str()?;
            let on = role
                .get("choices")?
                .as_array()?
                .iter()
                .find(|c| c.get("where").and_then(Value::as_str) == Some(now))?;
            let sends = on.get("sends")?.as_str().filter(|s| !s.is_empty())?;
            Some(format!("{}: {sends}", role.get("label")?.as_str()?))
        })
        .collect();
    json!({ "roles": roles, "preset": preset, "leaves_your_mac": leaves })
}

/// Switches roles. `asked` may hold `preset` (`local` or `cloud`: every role that can)
/// and/or one place per role (`writer`, `motion`, `voice`); a role left out stays. A place
/// that a role does not have, or an online one whose key is missing, is refused and nothing
/// is changed, so a film never falls back to a service the person did not choose.
///
/// # Complexity
/// O(1).
pub fn set(files: Files<'_>, asked: &Value) -> Result<Value, String> {
    let mut agent = Agent::load(files.agent);
    let mut speech = Speech::load(files.speech);
    let mut kept = Kept::load(files.kept);
    let preset = asked.get("preset").and_then(Value::as_str);
    if preset.is_some_and(|p| p != "local" && p != "cloud") {
        return Err("the preset is local or cloud".to_owned());
    }
    let want = |role: &str| asked.get(role).and_then(Value::as_str).or(preset);
    let shown = summary(&agent, &speech, &kept);
    for role in ["writer", "motion", "voice"] {
        let Some(place) = want(role) else { continue };
        let found = shown
            .get("roles")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .find(|r| r.get("id").and_then(Value::as_str) == Some(role))
            .and_then(|r| r.get("choices")?.as_array())
            .into_iter()
            .flatten()
            .find(|c| c.get("where").and_then(Value::as_str) == Some(place));
        let Some(found) = found else {
            return Err(format!("the {role} cannot be '{place}'"));
        };
        if found.get("ready").and_then(Value::as_bool) != Some(true) {
            let why = found.get("why").and_then(Value::as_str).unwrap_or("");
            return Err(format!("the {role} cannot go online: {why}"));
        }
    }
    if let Some(place) = want("writer") {
        if agent.is_cloud() {
            kept.cloud_writer = agent.provider.clone();
        }
        let next = if place == "cloud" {
            cloud_writer(&agent, &kept)
        } else {
            "ollama".to_owned()
        };
        if next != agent.provider {
            agent = Agent {
                provider: next,
                model: String::new(),
                base_url: String::new(),
                ..agent
            };
        }
    }
    if let Some(place) = want("voice") {
        speech.provider = match place {
            "cloud" => "elevenlabs",
            "off" => "off",
            _ => "system",
        }
        .to_owned();
    }
    if let Some(place) = want("motion") {
        kept.motion = place.to_owned();
    }
    agent.save(files.agent)?;
    speech.save(files.speech)?;
    kept.save(files.kept)?;
    Ok(summary(&agent, &speech, &kept))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("sanggar-roles-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn now(shown: &Value, role: &str) -> String {
        shown["roles"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == role)
            .unwrap()["now"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    #[test]
    fn everything_local_sends_nothing_away_and_is_called_local() {
        let shown = summary(&Agent::default(), &Speech::default(), &Kept::default());
        assert_eq!(shown["preset"], "local");
        assert_eq!(shown["leaves_your_mac"], json!([]));
        assert_eq!(shown["roles"].as_array().unwrap().len(), 4);
        assert_eq!(now(&shown, "pictures"), "local");
    }

    #[test]
    fn a_mix_names_exactly_what_leaves_the_mac() {
        let speech = Speech {
            provider: "elevenlabs".to_owned(),
            ..Speech::default()
        };
        let shown = summary(&Agent::default(), &speech, &Kept::default());
        assert_eq!(shown["preset"], "mix");
        let leaves = shown["leaves_your_mac"].as_array().unwrap();
        assert_eq!(leaves.len(), 1, "{leaves:?}");
        assert!(leaves[0].as_str().unwrap().starts_with("Voice:"));
    }

    #[test]
    fn roles_switch_one_by_one_and_the_others_stay() {
        let dir = folder("one");
        let (a, s, k) = (
            dir.join("agent.json"),
            dir.join("speech.json"),
            dir.join("roles.json"),
        );
        let files = Files {
            agent: &a,
            speech: &s,
            kept: &k,
        };
        let shown = set(files, &json!({ "voice": "off", "motion": "off" })).unwrap();
        assert_eq!(now(&shown, "voice"), "off");
        assert_eq!(now(&shown, "motion"), "off");
        assert_eq!(now(&shown, "writer"), "local");
        let shown = set(files, &json!({ "motion": "local" })).unwrap();
        assert_eq!(now(&shown, "voice"), "off", "a role left out stays");
        assert_eq!(Kept::load(&k).motion, "local");
        let shown = set(files, &json!({ "preset": "local" })).unwrap();
        assert_eq!(shown["preset"], "local");
    }

    #[test]
    fn a_place_a_role_does_not_have_is_refused_and_nothing_changes() {
        let dir = folder("refuse");
        let (a, s, k) = (
            dir.join("agent.json"),
            dir.join("speech.json"),
            dir.join("roles.json"),
        );
        let files = Files {
            agent: &a,
            speech: &s,
            kept: &k,
        };
        assert!(
            set(files, &json!({ "writer": "off" })).is_err(),
            "a film needs a writer"
        );
        assert!(set(files, &json!({ "preset": "moon" })).is_err());
        assert!(set(files, &json!({ "voice": "off", "writer": "off" })).is_err());
        assert_eq!(
            Speech::load(&s).provider,
            "system",
            "the voice was not switched either"
        );
    }

    #[test]
    fn an_online_role_without_its_key_is_refused() {
        let dir = folder("key");
        let (a, s, k) = (
            dir.join("agent.json"),
            dir.join("speech.json"),
            dir.join("roles.json"),
        );
        let files = Files {
            agent: &a,
            speech: &s,
            kept: &k,
        };
        let agent = Agent {
            key_env: "SANGGAR_TEST_NO_SUCH_KEY".to_owned(),
            ..Agent::default()
        };
        agent.save(&a).unwrap();
        let refused = set(files, &json!({ "writer": "cloud" }));
        assert!(refused.is_err_and(|why| why.contains("SANGGAR_TEST_NO_SUCH_KEY")));
        assert!(!Agent::load(&a).is_cloud());
    }
}
