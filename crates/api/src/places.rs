//! The calls under `/api/places`: a film of a real place from one sentence.

use sanggar_app::places::State;
use sanggar_app::studio::Studio;
use serde_json::{Value, json};

use crate::routes::{Outgoing, refusal, reply, sent};

/// A state as the answer of the API.
///
/// # Complexity
/// O(1).
pub fn state_json(state: &State) -> Value {
    match state {
        State::Working { what, stage, of } => {
            json!({ "state": "working", "what": what, "stage": stage, "of": of })
        }
        State::Done => json!({ "state": "done" }),
        State::Failed(why) => json!({ "state": "failed", "error": why }),
    }
}

/// Answers a request under `/api/places`.
///
/// # Complexity
/// O(1) per call; the film itself is made on another thread.
pub fn route(studio: &Studio, method: &str, rest: &[&str], body: &[u8]) -> Outgoing {
    let places = studio.places();
    match (method, rest) {
        ("POST", []) => {
            let asked: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
            let request = asked.get("request").and_then(Value::as_str).unwrap_or("");
            match places.start(request) {
                Ok(id) => reply(202, &json!({ "id": id })),
                Err(why) => refusal(409, &why),
            }
        }
        ("GET", []) => {
            let films: Vec<Value> = places
                .list()
                .into_iter()
                .map(|(id, state, about)| {
                    let mut film = state_json(&state);
                    if let Some(fields) = film.as_object_mut() {
                        fields.insert("id".to_owned(), json!(id));
                        fields.insert("about".to_owned(), about);
                        fields.insert("thumb".to_owned(), json!(places.thumb(id).is_some()));
                        fields.insert("at".to_owned(), json!(places.touched(id)));
                    }
                    film
                })
                .collect();
            reply(200, &json!({ "films": films }))
        }
        ("GET", [id]) => match id.parse().ok().and_then(|id| Some((id, places.state(id)?))) {
            Some((id, state)) => {
                let mut said = state_json(&state);
                if let Some(fields) = said.as_object_mut() {
                    fields.insert("notes".to_owned(), json!(places.notes(id)));
                    fields.insert("steps".to_owned(), json!(places.steps(id)));
                    fields.insert("credits".to_owned(), json!(places.credits(id)));
                    fields.insert("about".to_owned(), places.about(id));
                }
                reply(200, &said)
            }
            None => refusal(404, "no such film"),
        },
        ("POST", [id, "stop"]) => match id.parse().map_err(|_| ()).map(|id| places.stop(id)) {
            Ok(Ok(())) => reply(200, &json!({ "stopped": true })),
            Ok(Err(why)) => refusal(409, &why),
            Err(()) => refusal(404, "no such film"),
        },
        ("GET", [id, "thumb"]) => match id.parse().ok().and_then(|id| places.thumb(id)) {
            Some(path) => sent("image/png", path),
            None => refusal(404, "no picture yet"),
        },
        ("GET", [id, "video"]) => match id.parse().ok().and_then(|id| places.video(id)) {
            Some(path) => sent("video/mp4", path),
            None => refusal(404, "no video yet"),
        },
        ("GET", [id, "sheet"]) => match id.parse().ok().and_then(|id| places.sheet(id)) {
            Some(path) => sent("image/png", path),
            None => refusal(404, "no contact sheet yet"),
        },
        _ => refusal(404, "no such route"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_state_has_its_words_and_a_failure_carries_its_reason() {
        let working = state_json(&State::Working {
            what: "Rendering".to_owned(),
            stage: 4,
            of: 6,
        });
        assert_eq!(
            (working["state"].as_str(), working["stage"].as_u64()),
            (Some("working"), Some(4))
        );
        assert_eq!(state_json(&State::Done)["state"], "done");
        assert_eq!(
            state_json(&State::Failed("no map".to_owned()))["error"],
            "no map"
        );
    }
}
