//! The calls under `/api/cloudclips`: a clip made at ElevenLabs, labelled, to compare with one
//! made on this Mac.

use sanggar_app::cloudclips::{Stage, label_of};
use sanggar_app::elevenclip::Clip;
use sanggar_app::studio::Studio;
use serde_json::{Value, json};

use crate::routes::{Outgoing, refusal, reply, sent};

/// The variable that holds the ElevenLabs key.
const KEY: &str = "ELEVENLABS_API_KEY";

/// The models offered, as (id, what it is). Wan is not among them: the service does not offer it
/// through its API.
const MODELS: [(&str, &str); 2] = [
    ("veo-3.1-fast-generate-001", "Veo 3.1 Fast, the cheapest"),
    ("veo-3.1-generate-001", "Veo 3.1, best quality"),
];

/// Answers a request under `/api/cloudclips`.
///
/// # Complexity
/// O(1) plus the response.
pub fn route(studio: &Studio, method: &str, rest: &[&str], body: &[u8]) -> Outgoing {
    let clips = studio.clips();
    match (method, rest) {
        ("GET", ["options"]) => reply(
            200,
            &json!({
                "key_present": std::env::var(KEY).is_ok_and(|k| !k.trim().is_empty()),
                "key_variable": KEY,
                "models": MODELS.iter().map(|(id, about)| json!({"id": id, "about": about})).collect::<Vec<_>>(),
                "seconds": [4, 6, 8],
                "leaves_your_mac": "the prompt goes to ElevenLabs and uses its credits",
                "default_label": label_of(&Clip::default()),
            }),
        ),
        ("POST", []) => {
            let asked: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
            let text = |key: &str| asked.get(key).and_then(Value::as_str).unwrap_or("");
            let mut clip = Clip::default();
            if let Some((id, _)) = MODELS.iter().find(|(id, _)| *id == text("model")) {
                clip.model = (*id).to_owned();
            }
            if let Some(s) = asked.get("seconds").and_then(Value::as_u64) {
                if ![4, 6, 8].contains(&s) {
                    return refusal(400, "`seconds` is 4, 6 or 8");
                }
                clip.seconds = s as u32;
            }
            clip.avoid = text("avoid").chars().take(300).collect();
            clip.seed = asked
                .get("seed")
                .and_then(Value::as_u64)
                .and_then(|s| u32::try_from(s).ok());
            match clips.start(clip.clone(), text("prompt"), KEY) {
                Ok(id) => reply(202, &json!({ "id": id, "label": label_of(&clip) })),
                Err(why) => refusal(409, &why),
            }
        }
        ("GET", [id]) => match id
            .parse()
            .ok()
            .and_then(|id| clips.state(id).map(|s| (id, s)))
        {
            Some((id, Stage::Working)) => reply(
                200,
                &json!({ "state": "working", "label": clips.label(id) }),
            ),
            Some((id, Stage::Done)) => {
                reply(200, &json!({ "state": "done", "label": clips.label(id) }))
            }
            Some((_, Stage::Failed(why))) => {
                reply(200, &json!({ "state": "failed", "error": why }))
            }
            None => refusal(404, "no such clip"),
        },
        ("GET", [id, "video"]) => match id.parse().ok().and_then(|id| clips.video(id)) {
            Some(path) => sent("video/mp4", path),
            None => refusal(404, "no video yet"),
        },
        _ => refusal(404, "no such route"),
    }
}
