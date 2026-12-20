//! Routes of explainer videos.

use sanggar_app::ads::Error;
use sanggar_app::director::{ACTIONS, PLACES, THINGS};
use sanggar_app::entities::detect;
use sanggar_app::explainers::Explainer;
use sanggar_app::studio::Studio;
use serde_json::{Value, json};

use crate::ads::{progress, told};
use crate::routes::{Outgoing, parameter, refusal, reply, sent};

/// Answers a request under `/api/explainers`.
///
/// # Complexity
/// O(n s) to list n projects of size s; a preview is O(p) pixels.
pub fn route(studio: &Studio, method: &str, rest: &[&str], query: &str, body: &[u8]) -> Outgoing {
    let outcome = match (method, rest) {
        ("GET", []) => list(studio),
        ("POST", []) => create(studio, body),
        ("GET", ["vocabulary"]) => Ok(vocabulary()),
        ("POST", ["direct"]) => direct(studio, body),
        ("GET", ["direct"]) => Ok(reply(200, &studio.explainers().writing_steps())),
        ("POST", ["next"]) => next(studio, body),
        ("POST", ["shape"]) => keep_shape(studio, query, body),
        ("POST", ["scan"]) => keep_scan(studio, body),
        ("POST", ["scan-video"]) => keep_scan_video(studio, query, body),
        ("POST", ["photo-to-3d"]) => keep_photo(studio, query, body),
        ("POST", ["scene"]) => scene(studio, body),
        (_, [id, rest @ ..]) => match id.parse() {
            Ok(id) => one(studio, method, id, rest, query, body),
            Err(_) => Err(Error::Missing),
        },
        _ => return refusal(404, "no such route"),
    };
    outcome.unwrap_or_else(|error| told(error, "another film is being made"))
}

/// Answers a request about one explainer.
///
/// # Complexity
/// O(s) in its size; a preview is O(p) pixels.
fn one(
    studio: &Studio,
    method: &str,
    id: u32,
    rest: &[&str],
    query: &str,
    body: &[u8],
) -> Result<Outgoing, Error> {
    let explainers = studio.explainers();
    match (method, rest) {
        ("GET", []) => describe(studio, id),
        ("PUT", []) => {
            let asked: Explainer = serde_json::from_slice(body)
                .map_err(|e| Error::Invalid(format!("not an explainer: {e}")))?;
            explainers.save(id, &asked)?;
            describe(studio, id)
        }
        ("GET", ["preview"]) => {
            let line = parameter(query, "line").and_then(|v| v.parse().ok());
            Ok(Outgoing {
                status: 200,
                content_type: "image/png",
                body: explainers.preview(id, line.unwrap_or(0))?,
                file: None,
            })
        }
        ("POST", ["render"]) => {
            explainers.render(id)?;
            Ok(reply(202, &json!({})))
        }
        ("GET", ["check"]) => Ok(match explainers.check(id) {
            Ok(report) => reply(200, &json!(report)),
            Err(why) => refusal(409, &why),
        }),
        ("GET", ["sheet"]) => Ok(match explainers.sheet(id) {
            Ok(path) => sent("image/png", path),
            Err(why) => refusal(409, &why),
        }),
        ("GET", ["video"]) => Ok(sent(
            "video/mp4",
            explainers.video(id).ok_or(Error::Missing)?,
        )),
        _ => Ok(refusal(404, "no such route")),
    }
}

/// Every explainer with whether its film exists.
///
/// # Complexity
/// O(n s) for n projects of size s.
fn list(studio: &Studio) -> Result<Outgoing, Error> {
    let explainers = studio.explainers();
    let found: Vec<Value> = explainers
        .list()?
        .into_iter()
        .map(|(id, name)| {
            json!({
                "id": id,
                "name": name,
                "video": explainers.video(id).is_some(),
                "at": explainers.touched(id),
            })
        })
        .collect();
    Ok(reply(200, &json!({ "explainers": found })))
}

/// A new explainer.
///
/// # Complexity
/// O(n) projects.
fn create(studio: &Studio, body: &[u8]) -> Result<Outgoing, Error> {
    let asked: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let name = asked
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::Invalid("`name` must be a string".to_owned()))?;
    let id = studio.explainers().create(name)?;
    Ok(reply(201, &json!({ "id": id })))
}

/// What a scene can be made of, for the page to offer.
///
/// # Complexity
/// O(t) for t things.
fn vocabulary() -> Outgoing {
    let things: Vec<Value> = THINGS
        .iter()
        .map(|(name, means)| json!([name, means]))
        .collect();
    reply(
        200,
        &json!({ "places": PLACES, "things": things, "actions": ACTIONS }),
    )
}

/// Has the agent draft a video about the topic asked.
///
/// # Complexity
/// O(n) in the sizes involved; the model dominates.
fn direct(studio: &Studio, body: &[u8]) -> Result<Outgoing, Error> {
    let asked: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let topic = asked
        .get("topic")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::Invalid("`topic` must be a string".to_owned()))?;
    let draft = studio.explainers().direct(topic)?;
    Ok(reply(200, &json!(draft)))
}

/// Keeps the picture sent as a 3D shape: `name`, `size_cm` and `words` (comma apart) come in the
/// query, the PNG or JPEG is the body.
///
/// # Complexity
/// O(b) in the size of the picture; the shape program dominates.
fn keep_shape(studio: &Studio, query: &str, body: &[u8]) -> Result<Outgoing, Error> {
    let name = parameter(query, "name").unwrap_or_default();
    let size = parameter(query, "size_cm").and_then(|v| v.parse().ok());
    let words: Vec<String> = parameter(query, "words")
        .unwrap_or_default()
        .split(',')
        .map(|w| w.trim().to_lowercase())
        .filter(|w| !w.is_empty())
        .collect();
    let Some(size) = size else {
        return Ok(refusal(400, "`size_cm` must be a number"));
    };
    Ok(
        match studio.explainers().keep_shape(name, words, size, body) {
            Ok(()) => reply(201, &json!({ "name": name })),
            Err(why) => refusal(400, &why),
        },
    )
}

/// Makes the photographs in a folder of this machine, taken all around one object, into a 3D
/// shape: `folder`, `name`, `size_cm` and `words` (a list) come in the body.
///
/// # Complexity
/// O(p) in the photographs; the photogrammetry dominates.
fn keep_scan(studio: &Studio, body: &[u8]) -> Result<Outgoing, Error> {
    let asked: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let text = |key: &str| asked.get(key).and_then(Value::as_str).unwrap_or_default();
    let Some(size) = asked
        .get("size_cm")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
    else {
        return Ok(refusal(400, "`size_cm` must be a number"));
    };
    let words: Vec<String> = asked
        .get("words")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|w| w.as_str().map(|w| w.trim().to_lowercase()))
        .filter(|w| !w.is_empty())
        .collect();
    let name = text("name");
    Ok(
        match studio
            .explainers()
            .keep_scan(name, words, size, std::path::Path::new(text("folder")))
        {
            Ok(()) => reply(201, &json!({ "name": name })),
            Err(why) => refusal(400, &why),
        },
    )
}

/// Makes a video that goes once around one object, sent as the body, into a 3D shape:
/// `name`, `size_cm` and `words` (a comma list) come in the query.
///
/// # Complexity
/// O(f) in the frames of the video; the photogrammetry dominates.
fn keep_scan_video(studio: &Studio, query: &str, body: &[u8]) -> Result<Outgoing, Error> {
    let name = parameter(query, "name").unwrap_or_default();
    let Some(size) = parameter(query, "size_cm").and_then(|v| v.parse().ok()) else {
        return Ok(refusal(400, "`size_cm` must be a number"));
    };
    let words: Vec<String> = parameter(query, "words")
        .unwrap_or_default()
        .split(',')
        .map(|w| w.trim().to_lowercase())
        .filter(|w| !w.is_empty())
        .collect();
    Ok(
        match studio.explainers().keep_scan_video(name, words, size, body) {
            Ok(()) => reply(201, &json!({ "name": name })),
            Err(why) => refusal(400, &why),
        },
    )
}

/// A 3D shape from one picture (the body) of an object on a plain background.
///
/// # Complexity
/// O(b + w·h + n log n) in the picture and the model's faces; the model dominates.
fn keep_photo(studio: &Studio, query: &str, body: &[u8]) -> Result<Outgoing, Error> {
    let name = parameter(query, "name").unwrap_or_default();
    let Some(size) = parameter(query, "size_cm").and_then(|v| v.parse().ok()) else {
        return Ok(refusal(400, "`size_cm` must be a number"));
    };
    let words: Vec<String> = parameter(query, "words")
        .unwrap_or_default()
        .split(',')
        .map(|w| w.trim().to_lowercase())
        .filter(|w| !w.is_empty())
        .collect();
    Ok(
        match studio.explainers().keep_photo(name, words, size, body) {
            Ok(()) => reply(201, &json!({ "name": name })),
            Err(why) => refusal(400, &why),
        },
    )
}

/// The next lines of a video, written by the agent from the lines so far.
///
/// # Complexity
/// O(l + n) for l lines so far; the model dominates.
fn next(studio: &Studio, body: &[u8]) -> Result<Outgoing, Error> {
    let asked: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let lines: Vec<String> = asked
        .get("lines")
        .and_then(Value::as_array)
        .ok_or_else(|| Error::Invalid("`lines` must be a list".to_owned()))?
        .iter()
        .filter_map(|l| l.as_str().map(str::to_owned))
        .collect();
    let count = asked
        .get("count")
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or(1);
    let topic = asked.get("topic").and_then(Value::as_str).unwrap_or("");
    let draft = studio.explainers().next_lines(&lines, count, topic)?;
    Ok(reply(200, &json!(draft)))
}

/// What a line of words shows: every thing it mentions that the 3D program has, at most three.
/// No agent is asked, so this is quick enough to run as the person types.
///
/// # Complexity
/// O(w a) for w words in the line and a aliases.
fn scene(studio: &Studio, body: &[u8]) -> Result<Outgoing, Error> {
    let asked: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let line = asked
        .get("line")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::Invalid("`line` must be a string".to_owned()))?;
    let built = studio.explainers().built_in(line);
    let things: Vec<&str> = detect(line)
        .into_iter()
        .chain(built.keys().map(String::as_str))
        .take(3)
        .collect();
    Ok(reply(200, &json!({ "things": things, "recipes": built })))
}

/// A project, how its film stands and what this machine can do.
///
/// # Complexity
/// O(s) in its size.
fn describe(studio: &Studio, id: u32) -> Result<Outgoing, Error> {
    let explainers = studio.explainers();
    let tools = studio.tools();
    Ok(reply(
        200,
        &json!({
            "id": id,
            "explainer": explainers.get(id)?,
            "render": progress(explainers.rendering(id)),
            "video": explainers.video(id).is_some(),
            "tools": {
                "voice": tools.voice_command().is_some(),
                "ffmpeg": tools.ffmpeg_path().is_some(),
                "stage": tools.stage_command().is_some(),
            },
        }),
    ))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::path::PathBuf;
    use std::time::Duration;

    use sanggar_app::layout::Layout;
    use sanggar_engine::protocol::Report;
    use sanggar_engine::runner::{Backend, BackendError};
    use sanggar_models::manifest::Manifest;
    use serde_json::{Value, json};

    use super::*;

    struct Idle;

    impl Backend for Idle {
        fn ensure_running(&mut self) -> Result<(), BackendError> {
            Ok(())
        }
        fn restart(&mut self) -> Result<(), BackendError> {
            Ok(())
        }
        fn submit(
            &mut self,
            _: &sanggar_core::job::Request,
            _: bool,
        ) -> Result<String, BackendError> {
            Ok("job".into())
        }
        fn poll(&mut self, _: &str) -> Result<Report, BackendError> {
            Ok(Report::Completed(Vec::new()))
        }
        fn cancel(&mut self, _: &str) -> Result<(), BackendError> {
            Ok(())
        }
    }

    struct Bench(Option<Studio>, PathBuf);

    impl Drop for Bench {
        fn drop(&mut self) {
            self.0 = None;
            let _ = std::fs::remove_dir_all(&self.1);
        }
    }

    impl Bench {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("sanggar-api-explain-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let manifest = Manifest {
                id: "m".into(),
                folder: None,
                name: "M".into(),
                files: Vec::new(),
            };
            let studio =
                Studio::start(Layout::new(&dir), manifest, Idle, Duration::from_millis(2)).unwrap();
            Self(Some(studio), dir)
        }

        fn raw(&self, method: &str, path: &str, query: &str, body: &Value) -> Outgoing {
            let rest: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
            let body = body.to_string();
            route(
                self.0.as_ref().unwrap(),
                method,
                &rest,
                query,
                body.as_bytes(),
            )
        }

        fn call(&self, method: &str, path: &str, body: &Value) -> (u16, Value) {
            let out = self.raw(method, path, "", body);
            let value = serde_json::from_slice(&out.body).unwrap_or(Value::Null);
            (out.status, value)
        }
    }

    #[test]
    fn an_explainer_is_written_and_looked_at() {
        let bench = Bench::new("write");
        let (status, made) = bench.call("POST", "", &json!({ "name": "Money" }));
        assert_eq!((status, made["id"].as_u64()), (201, Some(1)));
        let words = json!({
            "name": "Money", "template": "number", "language": "en",
            "lines": ["Saved already.", "Three months to go."], "labels": ["70%"],
        });
        let (status, found) = bench.call("PUT", "1", &words);
        assert_eq!(status, 200);
        assert_eq!(found["explainer"]["labels"], json!(["70%"]));
        assert_eq!(found["video"], json!(false));
        assert!(found["tools"]["voice"].is_boolean());
        let (_, all) = bench.call("GET", "", &json!(null));
        assert_eq!(all["explainers"][0]["name"], "Money");
        let picture = bench.raw("GET", "1/preview", "line=1&v=3", &json!(null));
        assert_eq!((picture.status, picture.content_type), (200, "image/png"));
        assert!(picture.body.starts_with(b"\x89PNG"));
    }

    #[test]
    fn what_is_missing_or_unfinished_is_refused() {
        let bench = Bench::new("refuse");
        assert_eq!(bench.call("GET", "9", &json!(null)).0, 404);
        assert_eq!(bench.call("POST", "", &json!({})).0, 400);
        bench.call("POST", "", &json!({ "name": "x" }));
        assert_eq!(
            bench
                .call("PUT", "1", &json!({ "name": "x", "template": "opera" }))
                .0,
            400
        );
        assert_eq!(bench.call("POST", "1/render", &json!(null)).0, 400);
        assert_eq!(bench.call("GET", "1/video", &json!(null)).0, 404);
        assert_eq!(
            bench
                .raw("GET", "1/preview", "line=40", &json!(null))
                .status,
            404
        );
    }

    #[test]
    fn a_scan_needs_a_size_a_name_and_a_folder_of_photographs() {
        let bench = Bench::new("scan");
        assert_eq!(bench.call("POST", "/scan", &json!({})).0, 400, "no size");
        let bad = json!({ "name": "bike", "size_cm": 200, "folder": "/nonexistent" });
        assert_eq!(bench.call("POST", "/scan", &bad).0, 400, "bad name");
        let none = json!({ "name": "c_bike", "size_cm": 200, "folder": "/nonexistent" });
        let (status, why) = bench.call("POST", "/scan", &none);
        assert_eq!(status, 400, "no such folder");
        assert!(
            why["error"].as_str().unwrap_or_default().contains("folder"),
            "{why}"
        );
    }

    #[test]
    fn a_scan_video_needs_a_size_a_name_and_a_video() {
        let bench = Bench::new("scanvideo");
        let said = |query: &str| {
            let out = bench.raw("POST", "/scan-video", query, &json!({}));
            let why: Value = serde_json::from_slice(&out.body).unwrap_or(Value::Null);
            (
                out.status,
                why["error"].as_str().unwrap_or_default().to_owned(),
            )
        };
        assert_eq!(said("").0, 400, "no size");
        let (status, why) = said("name=bike&size_cm=200");
        assert_eq!(status, 400, "bad name");
        assert!(why.contains("c_"), "{why}");
    }

    #[test]
    fn a_picture_to_3d_needs_a_size_a_name_and_a_picture() {
        let bench = Bench::new("photo3d");
        let said = |query: &str| {
            let out = bench.raw("POST", "/photo-to-3d", query, &json!({}));
            let why: Value = serde_json::from_slice(&out.body).unwrap_or(Value::Null);
            (
                out.status,
                why["error"].as_str().unwrap_or_default().to_owned(),
            )
        };
        assert_eq!(said("").0, 400, "no size");
        let (status, why) = said("name=bike&size_cm=200");
        assert_eq!(status, 400, "bad name");
        assert!(why.contains("c_"), "{why}");
    }

    #[test]
    fn the_page_learns_what_scenes_are_made_of_and_a_topic_is_asked_for() {
        let bench = Bench::new("vocabulary");
        let (status, found) = bench.call("GET", "/vocabulary", &Value::Null);
        assert_eq!(status, 200);
        assert_eq!(found["things"].as_array().map(Vec::len), Some(THINGS.len()));
        assert_eq!(found["places"][0], "park");
        assert_eq!(bench.call("POST", "/direct", &json!({})).0, 400);
        assert_eq!(
            bench.call("POST", "/direct", &json!({ "topic": "x" })).0,
            400
        );
        let (status, shown) = bench.call(
            "POST",
            "/scene",
            &json!({ "line": "Nuh membangun kapal, lalu hujan." }),
        );
        assert_eq!(
            (status, shown["things"].clone()),
            (200, json!(["ship", "rain"]))
        );
        assert_eq!(bench.call("POST", "/scene", &json!({})).0, 400);
        assert_eq!(bench.call("POST", "/next", &json!({})).0, 400);
        assert_eq!(bench.call("POST", "/next", &json!({ "lines": [] })).0, 400);
        assert_eq!(
            bench
                .call("POST", "/next", &json!({ "lines": ["Hai."], "count": 9 }))
                .0,
            400
        );
    }
}
