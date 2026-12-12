//! The calls under `/api/comics`: a motion comic from a topic.

use sanggar_app::comics::State;
use sanggar_app::studio::Studio;
use serde_json::{Value, json};

use crate::routes::{Outgoing, refusal, reply, sent};

/// Answers a request under `/api/comics`.
///
/// # Complexity
/// O(log n) in the comics kept, plus the response.
pub fn route(studio: &Studio, method: &str, rest: &[&str], body: &[u8]) -> Outgoing {
    let comics = studio.comics();
    match (method, rest) {
        ("POST", []) => {
            let asked: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
            let lines: Vec<String> = asked
                .get("scenes")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|l| l.as_str().map(str::to_owned))
                .collect();
            let topic = asked.get("topic").and_then(Value::as_str).unwrap_or("");
            if topic.is_empty() && lines.is_empty() {
                return refusal(400, "give a `topic`, or your own `scenes`");
            }
            let Some(ffmpeg) = studio.tools().ffmpeg_path() else {
                return refusal(409, "ffmpeg is not installed");
            };
            let reference = asked.get("reference").and_then(Value::as_str);
            match comics.start(topic, &lines, reference, ffmpeg) {
                Ok(id) => reply(202, &json!({ "id": id })),
                Err(why) => refusal(409, &why),
            }
        }
        ("POST", ["reference"]) => {
            let Some(ffmpeg) = studio.tools().ffmpeg_path() else {
                return refusal(409, "ffmpeg is not installed");
            };
            match comics.read_reference(body, &ffmpeg) {
                Ok(read) => reply(
                    200,
                    &json!({ "reference": read, "describe": read.describe() }),
                ),
                Err(why) => refusal(400, &why),
            }
        }
        ("GET", [id]) => match id.parse().ok().and_then(|id| comics.state(id)) {
            Some(State::Writing) => reply(200, &json!({ "state": "writing" })),
            Some(State::Drawing { scene, of }) => reply(
                200,
                &json!({ "state": "drawing", "scene": scene, "of": of }),
            ),
            Some(State::Done) => reply(200, &json!({ "state": "done" })),
            Some(State::Failed(why)) => reply(200, &json!({ "state": "failed", "error": why })),
            None => refusal(404, "no such comic"),
        },
        ("GET", [id, "video"]) => match id.parse().ok().and_then(|id| comics.video(id)) {
            Some(path) => sent("video/mp4", path),
            None => refusal(404, "no video yet"),
        },
        ("GET", [id, "check"]) => match id.parse().map(|id| comics.check(id)) {
            Ok(Ok(report)) => reply(200, &json!(report)),
            Ok(Err(why)) => refusal(409, &why),
            Err(_) => refusal(404, "no such comic"),
        },
        ("GET", [id, "sheet"]) => match id.parse().map(|id| comics.sheet(id)) {
            Ok(Ok(path)) => sent("image/png", path),
            Ok(Err(why)) => refusal(409, &why),
            Err(_) => refusal(404, "no such comic"),
        },
        _ => refusal(404, "no such route"),
    }
}
