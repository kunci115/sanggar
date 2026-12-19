//! A Model Context Protocol server that drives the studio through its HTTP API.

use serde_json::{Value, json};

/// The studio's API as the MCP server reaches it.
pub trait Remote {
    /// Performs a call and returns the status and JSON answer.
    ///
    /// # Complexity
    /// O(n) in the sizes of request and answer.
    fn call(&mut self, method: &str, path: &str, body: &Value) -> Result<(u16, Value), String>;
    /// Waits before asking again.
    ///
    /// # Complexity
    /// O(1).
    fn pause(&mut self);
}

/// The newest protocol revision this server was written against.
const PROTOCOL: &str = "2025-06-18";

/// Answers one JSON-RPC message; notifications get no answer.
///
/// # Complexity
/// O(p) API calls while a generation is awaited, otherwise O(1).
pub fn respond(message: &str, remote: &mut impl Remote) -> Option<Value> {
    let Ok(message) = serde_json::from_str::<Value>(message) else {
        return Some(error(&Value::Null, -32700, "parse error"));
    };
    let id = message.get("id")?;
    let params = message.get("params").unwrap_or(&Value::Null);
    let result = match message.get("method").and_then(Value::as_str) {
        Some("initialize") => json!({
            "protocolVersion": params.get("protocolVersion").and_then(Value::as_str).unwrap_or(PROTOCOL),
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "sanggar", "version": env!("CARGO_PKG_VERSION") },
        }),
        Some("ping") => json!({}),
        Some("tools/list") => json!({ "tools": tools() }),
        Some("tools/call") => {
            let arguments = params.get("arguments").unwrap_or(&Value::Null);
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let (text, failed) = match call(name, arguments, remote) {
                Ok(text) => (text, false),
                Err(text) => (text, true),
            };
            json!({ "content": [{ "type": "text", "text": text }], "isError": failed })
        }
        _ => return Some(error(id, -32601, "method not found")),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

/// A JSON-RPC error.
///
/// # Complexity
/// O(1).
fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

/// What a client may call.
///
/// # Complexity
/// O(1).
fn tools() -> Value {
    let number = |description: &str| json!({ "type": "integer", "description": description });
    let job = json!({
        "type": "object",
        "properties": { "id": number("Job id") },
        "required": ["id"],
    });
    json!([
        {
            "name": "generate_image",
            "description": "Generate an image on this computer and wait for it; takes from half a minute to a few minutes.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "prompt": { "type": "string" },
                    "width": number("Multiple of 16, default 1024"),
                    "height": number("Multiple of 16, default 1024"),
                    "seed": number("Same seed and settings give the same image"),
                },
                "required": ["prompt"],
            },
        },
        {
            "name": "make_comic",
            "description": "Write and draw a vertical motion comic with narration from a topic (or from scenes you wrote), optionally following the style of a reference video, and wait for it; takes about a minute. Give a topic, scenes, or both.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "topic": { "type": "string", "description": "What the story is about" },
                    "scenes": { "type": "array", "items": { "type": "string" }, "description": "Optional: your own scenes, one line each (1 to 16). Then no writer is needed and the topic is only a title." },
                    "reference": { "type": "string", "description": "Optional description of a reference video to imitate in format only, from read_reference" },
                },
            },
        },
        {
            "name": "get_comic",
            "description": "State of a comic, its quality check and where to fetch the video.",
            "inputSchema": job,
        },
        {
            "name": "make_place_film",
            "description": "Start a vertical film of a real place from one sentence (for example: Malioboro Yogyakarta at dusk, batik shops and a becak). The place is built from OpenStreetMap, each shot is checked for composition and colour, and the voice is the one of this Mac. It takes ten to thirty minutes, so this returns an id at once: ask get_place_film until it is done. Only one is made at a time.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "request": { "type": "string", "description": "Which place, and what the film should show, 5 to 400 characters" },
                },
                "required": ["request"],
            },
        },
        {
            "name": "get_place_film",
            "description": "How a place film stands: the stage it is at, or where to fetch the finished video and the contact sheet of its colour review, with what the quality gates found that the scene still lacks.",
            "inputSchema": job,
        },
        {
            "name": "get_pipeline",
            "description": "Which ways of making a video are open now: the writer (agent on the internet, agent on this Mac, or you) and the voice (ElevenLabs, this Mac, or none), which of the nine combinations work, and what leaves this Mac.",
            "inputSchema": { "type": "object", "properties": {} },
        },
        {
            "name": "get_speech",
            "description": "The narrator settings: provider (system or elevenlabs), voice id, model, stability, and whether the ElevenLabs key is present. The key itself is never shown.",
            "inputSchema": { "type": "object", "properties": {} },
        },
        {
            "name": "set_speech",
            "description": "Choose the narrator. With ElevenLabs and the v3 model, every scene is acted with the emotion of its picture.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "provider": { "type": "string", "enum": ["system", "elevenlabs", "off"], "description": "off makes a video with captions only (and the music of films that have any)" },
                    "voice_id": { "type": "string", "description": "An id from list_voices" },
                    "model": { "type": "string", "description": "Empty means eleven_v3" },
                    "stability": number("0 to 100: low is more expressive"),
                },
                "required": ["provider"],
            },
        },
        {
            "name": "list_voices",
            "description": "The voices of the person's ElevenLabs account, with their ids.",
            "inputSchema": { "type": "object", "properties": {} },
        },
        { "name": "get_job", "description": "State of a job.", "inputSchema": job },
        { "name": "cancel_job", "description": "Cancel a waiting or running job.", "inputSchema": job },
    ])
}

/// Runs a tool; the error text goes to the model.
///
/// # Complexity
/// O(p) API calls for p polls.
fn call(name: &str, arguments: &Value, remote: &mut impl Remote) -> Result<String, String> {
    let id = || {
        arguments
            .get("id")
            .and_then(Value::as_u64)
            .ok_or_else(|| "`id` must be a number".to_owned())
    };
    match name {
        "generate_image" => generate(arguments, remote),
        "make_comic" => make_comic(arguments, remote),
        "get_comic" => {
            let path = format!("/api/comics/{}", id()?);
            let state = ask(remote, "GET", &path, &Value::Null)?;
            let check = ask(remote, "GET", &format!("{path}/check"), &Value::Null).ok();
            Ok(
                json!({ "state": state, "check": check, "video": format!("{path}/video") })
                    .to_string(),
            )
        }
        "make_place_film" => {
            let made = ask(remote, "POST", "/api/places", arguments)?;
            let id = made
                .get("id")
                .and_then(Value::as_u64)
                .ok_or("the studio gave no film id")?;
            Ok(json!({ "id": id, "next": "ask get_place_film with this id until its state is done" }).to_string())
        }
        "get_place_film" => {
            let path = format!("/api/places/{}", id()?);
            let state = ask(remote, "GET", &path, &Value::Null)?;
            let ready = state.get("state").and_then(Value::as_str) == Some("done");
            Ok(json!({
                "state": state,
                "video": ready.then(|| format!("{path}/video")),
                "sheet": ready.then(|| format!("{path}/sheet")),
            })
            .to_string())
        }
        "get_pipeline" => Ok(ask(remote, "GET", "/api/pipeline", &Value::Null)?.to_string()),
        "get_speech" => Ok(ask(remote, "GET", "/api/speech", &Value::Null)?.to_string()),
        "set_speech" => Ok(ask(remote, "PUT", "/api/speech", arguments)?.to_string()),
        "list_voices" => Ok(ask(remote, "GET", "/api/speech/voices", &Value::Null)?.to_string()),
        "get_job" => {
            let job = ask(remote, "GET", &format!("/api/jobs/{}", id()?), &Value::Null)?;
            Ok(job.to_string())
        }
        "cancel_job" => {
            let path = format!("/api/jobs/{}/cancel", id()?);
            ask(remote, "POST", &path, &Value::Null)?;
            Ok("cancelled".to_owned())
        }
        _ => Err(format!("unknown tool {name}")),
    }
}

/// An API call whose refusals become errors.
///
/// # Complexity
/// O(n) in the sizes of request and answer.
fn ask(remote: &mut impl Remote, method: &str, path: &str, body: &Value) -> Result<Value, String> {
    let (status, answer) = remote.call(method, path, body)?;
    if status < 300 {
        return Ok(answer);
    }
    let why = answer.get("error").and_then(Value::as_str);
    Err(why.map_or_else(|| format!("HTTP {status}"), str::to_owned))
}

/// Submits a job and waits for its end.
///
/// # Complexity
/// O(p) API calls for p polls.
fn generate(arguments: &Value, remote: &mut impl Remote) -> Result<String, String> {
    let made = ask(remote, "POST", "/api/jobs", arguments)?;
    let id = made
        .get("id")
        .and_then(Value::as_u64)
        .ok_or("the studio gave no job id")?;
    loop {
        let job = ask(remote, "GET", &format!("/api/jobs/{id}"), &Value::Null)?;
        let state = job.get("state").and_then(Value::as_str).unwrap_or("");
        if state == "done" {
            let path = job.get("image_path").and_then(Value::as_str).unwrap_or("");
            return Ok(format!("job {id} saved {path}"));
        }
        if state == "cancelled" || state.starts_with("failed") {
            return Err(format!("job {id} ended as {state}"));
        }
        remote.pause();
    }
}

/// Starts a comic and waits for its end.
///
/// # Complexity
/// O(p) API calls for p polls.
fn make_comic(arguments: &Value, remote: &mut impl Remote) -> Result<String, String> {
    let made = ask(remote, "POST", "/api/comics", arguments)?;
    let id = made
        .get("id")
        .and_then(Value::as_u64)
        .ok_or("the studio gave no comic id")?;
    loop {
        let comic = ask(remote, "GET", &format!("/api/comics/{id}"), &Value::Null)?;
        match comic.get("state").and_then(Value::as_str).unwrap_or("") {
            "done" => return Ok(format!("comic {id} is ready at /api/comics/{id}/video")),
            "failed" => {
                let why = comic.get("error").and_then(Value::as_str).unwrap_or("");
                return Err(format!("comic {id} failed: {why}"));
            }
            _ => remote.pause(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use super::*;

    #[derive(Default)]
    struct Fake {
        answers: VecDeque<(u16, Value)>,
        calls: Vec<(String, String, Value)>,
    }

    impl Remote for Fake {
        fn call(&mut self, method: &str, path: &str, body: &Value) -> Result<(u16, Value), String> {
            self.calls.push((method.into(), path.into(), body.clone()));
            self.answers
                .pop_front()
                .ok_or_else(|| "studio is not running".to_owned())
        }
        fn pause(&mut self) {}
    }

    fn ask(remote: &mut Fake, method: &str, params: Value) -> Value {
        let message = json!({"jsonrpc":"2.0","id":7,"method":method,"params":params});
        let answer = respond(&message.to_string(), remote).unwrap();
        assert_eq!(answer["id"], 7);
        answer
    }

    #[test]
    fn introduces_itself_and_lists_its_tools() {
        let mut remote = Fake::default();
        let hello = ask(
            &mut remote,
            "initialize",
            json!({"protocolVersion":"2025-06-18"}),
        );
        assert_eq!(hello["result"]["protocolVersion"], "2025-06-18");
        assert!(hello["result"]["capabilities"]["tools"].is_object());
        let listed = ask(&mut remote, "tools/list", json!({}));
        let names: Vec<_> = listed["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "generate_image",
                "make_comic",
                "get_comic",
                "make_place_film",
                "get_place_film",
                "get_pipeline",
                "get_speech",
                "set_speech",
                "list_voices",
                "get_job",
                "cancel_job"
            ]
        );
    }

    #[test]
    fn stays_quiet_on_notifications() {
        let message = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
        assert_eq!(respond(message, &mut Fake::default()), None);
    }

    #[test]
    fn reports_protocol_errors() {
        let unknown = ask(&mut Fake::default(), "resources/list", json!({}));
        assert_eq!(unknown["error"]["code"], -32601);
        let garbage = respond("{", &mut Fake::default()).unwrap();
        assert_eq!(garbage["error"]["code"], -32700);
    }

    #[test]
    fn waits_for_the_image_and_returns_where_it_is() {
        let mut remote = Fake {
            answers: [
                (201, json!({"id": 3})),
                (200, json!({"id":3,"state":"sampling"})),
                (
                    200,
                    json!({"id":3,"state":"done","image_path":"/o/image-3.png"}),
                ),
            ]
            .into(),
            ..Fake::default()
        };
        let answer = ask(
            &mut remote,
            "tools/call",
            json!({"name":"generate_image","arguments":{"prompt":"kopi"}}),
        );
        assert_eq!(answer["result"]["isError"], false);
        let text = answer["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("/o/image-3.png"), "{text}");
        assert_eq!(remote.calls[0].2["prompt"], "kopi");
        assert_eq!(remote.calls.len(), 3);
    }

    #[test]
    fn tells_the_model_why_a_generation_failed() {
        for answers in [
            vec![(400, json!({"error":"the prompt is empty"}))],
            vec![
                (201, json!({"id":1})),
                (200, json!({"id":1,"state":"failed:download"})),
            ],
            Vec::new(),
        ] {
            let mut remote = Fake {
                answers: answers.into(),
                ..Fake::default()
            };
            let answer = ask(
                &mut remote,
                "tools/call",
                json!({"name":"generate_image","arguments":{"prompt":"a"}}),
            );
            assert_eq!(answer["result"]["isError"], true, "{answer}");
        }
    }

    #[test]
    fn makes_a_comic_and_tells_where_the_video_is() {
        let mut remote = Fake {
            answers: [
                (202, json!({"id": 4})),
                (200, json!({"state":"drawing"})),
                (200, json!({"state":"done"})),
            ]
            .into(),
            ..Fake::default()
        };
        let answer = ask(
            &mut remote,
            "tools/call",
            json!({"name":"make_comic","arguments":{"topic":"hujan"}}),
        );
        assert_eq!(answer["result"]["isError"], false, "{answer}");
        let text = answer["result"]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("/api/comics/4/video"), "{text}");
        assert_eq!(remote.calls[0].2["topic"], "hujan");
    }

    #[test]
    fn a_place_film_starts_at_once_and_its_video_is_named_only_when_it_is_done() {
        let mut remote = Fake {
            answers: [
                (202, json!({"id": 3})),
                (200, json!({"state":"working","stage":2})),
                (200, json!({"state":"done"})),
            ]
            .into(),
            ..Fake::default()
        };
        let started = ask(
            &mut remote,
            "tools/call",
            json!({"name":"make_place_film","arguments":{"request":"Malioboro at dusk"}}),
        );
        assert_eq!(started["result"]["isError"], false, "{started}");
        assert!(
            started["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("\"id\":3")
        );
        let early = ask(
            &mut remote,
            "tools/call",
            json!({"name":"get_place_film","arguments":{"id":3}}),
        );
        assert!(
            early["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("\"video\":null")
        );
        let done = ask(
            &mut remote,
            "tools/call",
            json!({"name":"get_place_film","arguments":{"id":3}}),
        );
        assert!(
            done["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("/api/places/3/video")
        );
        assert_eq!(remote.calls[0].1, "/api/places");
    }

    #[test]
    fn a_failed_comic_and_the_narrator_settings_go_through() {
        let mut remote = Fake {
            answers: [
                (202, json!({"id": 1})),
                (200, json!({"state":"failed","error":"no key"})),
            ]
            .into(),
            ..Fake::default()
        };
        let failed = ask(
            &mut remote,
            "tools/call",
            json!({"name":"make_comic","arguments":{"topic":"x"}}),
        );
        assert_eq!(failed["result"]["isError"], true);
        assert!(
            failed["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("no key")
        );
        let mut remote = Fake {
            answers: [(200, json!({"speech":{"provider":"elevenlabs"}}))].into(),
            ..Fake::default()
        };
        let set = ask(
            &mut remote,
            "tools/call",
            json!({"name":"set_speech","arguments":{"provider":"elevenlabs","stability":30}}),
        );
        assert_eq!(set["result"]["isError"], false);
        assert_eq!(remote.calls[0].0, "PUT");
        assert_eq!(remote.calls[0].1, "/api/speech");
    }
}
