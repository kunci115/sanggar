//! Which ways of making a video are open right now: who writes it and who reads it aloud.

use serde_json::{Value, json};

use crate::cloud::Agent;
use crate::speech::Speech;

/// The writers a person can choose, and the voices.
const WRITERS: [&str; 3] = ["agent on the internet", "agent on this Mac", "you"];
const VOICES: [&str; 3] = ["ElevenLabs", "this Mac", "no voice"];

/// The name of an agent's provider as a person writes it.
///
/// # Complexity
/// O(1).
fn provider_name(provider: &str) -> &str {
    match provider {
        "anthropic" => "Anthropic",
        "openai" => "OpenAI",
        other => other,
    }
}

/// What is ready, what each choice sends away, and whether each of the nine ways to combine
/// a writer with a voice can be made now.
///
/// # Complexity
/// O(1).
#[must_use]
pub fn summary(agent: &Agent, speech: &Speech) -> Value {
    let writer_open = [agent.has_key(), true, true];
    let voice_open = [speech.has_key(), true, true];
    let writer_now = if agent.is_cloud() { 0 } else { 1 };
    let voice_now = if speech.is_cloud() {
        0
    } else if speech.is_off() {
        2
    } else {
        1
    };
    let mut combos = Vec::new();
    for (w, writer) in WRITERS.iter().enumerate() {
        for (v, voice) in VOICES.iter().enumerate() {
            let open = writer_open.get(w).copied().unwrap_or(false)
                && voice_open.get(v).copied().unwrap_or(false);
            combos.push(json!({
                "writer": writer,
                "voice": voice,
                "works": open,
                "private": w != 0 && v != 0,
            }));
        }
    }
    let mut leaves = Vec::new();
    if agent.is_cloud() {
        leaves.push(format!(
            "the topic goes to {}",
            provider_name(&agent.provider)
        ));
    }
    if speech.is_cloud() {
        leaves.push("the words of the video go to ElevenLabs".to_owned());
    }
    json!({
        "writer": {
            "now": WRITERS.get(writer_now),
            "provider": agent.provider,
            "model": agent.model_name(),
            "ready": writer_open.get(writer_now).copied().unwrap_or(false),
            "why": if writer_open.get(writer_now).copied().unwrap_or(false) { "" }
                else { "its key is missing: put it in the variable named in /api/agent" },
        },
        "voice": {
            "now": VOICES.get(voice_now),
            "provider": speech.provider,
            "ready": voice_open.get(voice_now).copied().unwrap_or(false),
            "why": if voice_open.get(voice_now).copied().unwrap_or(false) { "" }
                else { "its key is missing: put it in the variable named in /api/speech" },
        },
        "leaves_your_mac": leaves,
        "combos": combos,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(provider: &str) -> Agent {
        Agent {
            provider: provider.to_owned(),
            ..Agent::default()
        }
    }

    fn voice(provider: &str) -> Speech {
        Speech {
            provider: provider.to_owned(),
            ..Speech::default()
        }
    }

    #[test]
    fn nine_ways_are_listed_and_the_private_ones_send_nothing_away() {
        let said = summary(&agent("ollama"), &voice("system"));
        let combos = said["combos"].as_array().unwrap();
        assert_eq!(combos.len(), 9);
        assert_eq!(said["leaves_your_mac"], json!([]));
        let private = combos.iter().filter(|c| c["private"] == true).count();
        assert_eq!(private, 4);
        assert_eq!(said["writer"]["now"], "agent on this Mac");
        assert_eq!(said["voice"]["now"], "this Mac");
    }

    #[test]
    fn the_internet_choices_need_their_keys_and_the_others_never_do() {
        let said = summary(&agent("anthropic"), &voice("elevenlabs"));
        let works = |w: &str, v: &str| {
            said["combos"]
                .as_array()
                .unwrap()
                .iter()
                .find(|c| c["writer"] == w && c["voice"] == v)
                .map(|c| c["works"] == true)
        };
        // Whatever the keys of this machine, writing it oneself with no voice always works.
        assert_eq!(works("you", "no voice"), Some(true));
        assert_eq!(works("agent on this Mac", "this Mac"), Some(true));
        assert_eq!(said["leaves_your_mac"].as_array().unwrap().len(), 2);
        assert_eq!(said["voice"]["now"], "ElevenLabs");
        let silent = summary(&agent("ollama"), &voice("off"));
        assert_eq!(silent["voice"]["now"], "no voice");
        assert_eq!(silent["voice"]["ready"], true);
    }
}
