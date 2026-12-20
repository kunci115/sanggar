//! Requests in, responses out; no sockets here.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use sanggar_app::studio::{Error, Studio};
use sanggar_app::system::free_memory;
use sanggar_core::job::{Init, Lora, Request, VIDEO_AREA, fit};
use sanggar_core::queue::JobId;
use sanggar_core::realism::grounded;
use sanggar_store::queue::Job;
use sanggar_store::state::encode;
use serde_json::{Value, json};

use crate::{ads, cloudclips, comics, explainers, places, publish, stories};

/// What the socket layer read.
#[derive(Debug, Default)]
pub struct Incoming {
    /// `GET` or `POST`.
    pub method: String,
    /// Path with its query.
    pub url: String,
    /// The `Host` header.
    pub host: String,
    /// The `Authorization` header.
    pub authorization: String,
    /// Request body.
    pub body: Vec<u8>,
}

/// What to send back.
#[derive(Debug)]
pub struct Outgoing {
    /// HTTP status.
    pub status: u16,
    /// MIME type.
    pub content_type: &'static str,
    /// Response body.
    pub body: Vec<u8>,
    /// A file to send instead of `body`, read as it goes out and in parts if asked.
    pub file: Option<std::path::PathBuf>,
}

/// Who may talk to the server.
#[derive(Debug)]
pub struct Guard {
    /// The port being listened on.
    pub port: u16,
    /// Secret every API call must carry.
    pub token: String,
}

/// The single page of the interface; it holds no secret.
const PAGE: &str = include_str!("../ui/index.html");

/// Jobs listed when the caller does not say.
const DEFAULT_LIMIT: u32 = 30;

/// The photographs on the first screen. Like the page itself they are the same for everyone,
/// so they need no token.
///
/// # Complexity
/// O(1).
fn art(path: &str) -> Option<&'static [u8]> {
    match path {
        "/art/ad.jpg" => Some(include_bytes!("../ui/art/ad.jpg")),
        "/art/anime.jpg" => Some(include_bytes!("../ui/art/anime.jpg")),
        "/art/clip.jpg" => Some(include_bytes!("../ui/art/clip.jpg")),
        "/art/story.jpg" => Some(include_bytes!("../ui/art/story.jpg")),
        "/art/explain.jpg" => Some(include_bytes!("../ui/art/explain.jpg")),
        _ => None,
    }
}

/// Answers one request.
///
/// # Complexity
/// That of the studio operation it names, plus O(n) in the size of the response.
pub fn handle(studio: &Studio, guard: &Guard, request: &Incoming) -> Outgoing {
    let port = guard.port;
    if request.host != format!("127.0.0.1:{port}") && request.host != format!("localhost:{port}") {
        return refusal(403, "unknown host name");
    }
    let (path, query) = request.url.split_once('?').unwrap_or((&request.url, ""));
    if path == "/" && request.method == "GET" {
        return Outgoing {
            status: 200,
            content_type: "text/html; charset=utf-8",
            body: PAGE.into(),
            file: None,
        };
    }
    if let Some(picture) = art(path).filter(|_| request.method == "GET") {
        return Outgoing {
            status: 200,
            content_type: "image/jpeg",
            body: picture.to_vec(),
            file: None,
        };
    }
    let bearer = request.authorization.strip_prefix("Bearer ");
    let offered = bearer.or_else(|| parameter(query, "token"));
    if !offered.is_some_and(|token| same(token, &guard.token)) {
        return refusal(401, "missing or wrong token");
    }
    let segments: Vec<&str> = path.split('/').skip(1).collect();
    match (request.method.as_str(), segments.as_slice()) {
        ("GET", ["api", "status"]) => status(studio),
        ("GET", ["api", "setup"]) => reply(200, &json!({ "parts": studio.setup().parts() })),
        ("POST", ["api", "setup", part]) => match studio.setup().install(part) {
            Ok(()) => reply(202, &json!({})),
            Err(why) => refusal(409, &why),
        },
        ("DELETE", ["api", "setup", part]) => {
            studio.setup().cancel(part);
            reply(200, &json!({}))
        }
        ("GET", ["api", "agent"]) => agent_state(studio),
        ("PUT", ["api", "agent"]) => agent_set(studio, &request.body),
        ("GET", ["api", "pipeline"]) => pipeline_state(studio),
        ("GET", ["api", "roles"]) => roles_state(studio),
        ("PUT", ["api", "roles"]) => roles_set(studio, &request.body),
        ("GET", ["api", "speech"]) => speech_state(studio),
        ("GET", ["api", "speech", "voices"]) => speech_voices(studio),
        ("PUT", ["api", "speech"]) => speech_set(studio, &request.body),
        ("GET", ["api", "loras"]) => reply(200, &json!({ "loras": studio.loras() })),
        ("GET", ["api", "jobs"]) => {
            let limit = parameter(query, "limit").and_then(|v| v.parse().ok());
            list(studio, limit.unwrap_or(DEFAULT_LIMIT).min(500))
        }
        ("POST", ["api", "jobs"]) => submit(studio, &request.body),
        ("POST", ["api", "estimate"]) => match parse(studio, &request.body) {
            Ok(asked) => reply(200, &json!({ "seconds": studio.estimate(&asked) })),
            Err(why) => refusal(400, &why),
        },
        (method, ["api", "ads", rest @ ..]) => {
            ads::route(studio, method, rest, query, &request.body)
        }
        (method, ["api", "explainers", rest @ ..]) => {
            explainers::route(studio, method, rest, query, &request.body)
        }
        (method, ["api", "publish", rest @ ..]) => {
            publish::route(studio, method, rest, query, &request.body)
        }
        (method, ["api", "cloudclips", rest @ ..]) => {
            cloudclips::route(studio, method, rest, &request.body)
        }
        (method, ["api", "places", rest @ ..]) => {
            places::route(studio, method, rest, &request.body)
        }
        (method, ["api", "comics", rest @ ..]) => {
            comics::route(studio, method, rest, &request.body)
        }
        (method, ["api", "stories", rest @ ..]) => {
            stories::route(studio, method, rest, query, &request.body)
        }
        (method, ["api", "jobs", id, rest @ ..]) => match id.parse() {
            Ok(id) => one(studio, method, JobId::new(id), rest, query),
            Err(_) => refusal(404, "no such job"),
        },
        _ => refusal(404, "no such route"),
    }
}

/// A file as a response, read only when it is sent.
///
/// # Complexity
/// O(1).
pub(crate) fn sent(content_type: &'static str, path: std::path::PathBuf) -> Outgoing {
    Outgoing {
        status: 200,
        content_type,
        body: Vec::new(),
        file: Some(path),
    }
}

/// Calls that name a job.
///
/// # Complexity
/// O(log n), plus O(b) to send an image of b bytes.
fn one(studio: &Studio, method: &str, id: JobId, rest: &[&str], query: &str) -> Outgoing {
    match (method, rest) {
        ("GET", []) => match studio.job(id) {
            Ok(Some(job)) => reply(200, &describe(studio, &job)),
            Ok(None) => refusal(404, "no such job"),
            Err(error) => failure(&error),
        },
        ("GET", ["image"]) => match studio.image(id) {
            Some(path) => {
                let webm = path.extension().is_some_and(|e| e == "webm");
                sent(if webm { "video/webm" } else { "image/png" }, path)
            }
            None => refusal(404, "no image"),
        },
        ("GET", ["export"]) => {
            // Anything that is not a number is refused like any size not offered.
            let size = parameter(query, "size").and_then(|v| v.parse().ok());
            match studio.export(
                id,
                size.unwrap_or(0),
                parameter(query, "smooth") == Some("1"),
            ) {
                Ok(path) => sent("video/mp4", path),
                Err(error) => failure(&error),
            }
        }
        ("POST", ["cancel"]) => match studio.cancel(id) {
            Ok(()) => reply(200, &json!({})),
            Err(error) => failure(&error),
        },
        _ => refusal(404, "no such route"),
    }
}

/// Reads the settings of a new job, filling in what was left out.
///
/// # Complexity
/// O(n) in the size of the body, which may carry images.
fn parse(studio: &Studio, body: &[u8]) -> Result<Request, String> {
    let value: Value = serde_json::from_slice(body).map_err(|e| format!("not JSON: {e}"))?;
    let prompt = value
        .get("prompt")
        .and_then(Value::as_str)
        .ok_or("`prompt` must be a string")?;
    let size = |key: &str, default: u32| match value.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(given) => given
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .ok_or(format!("`{key}` must be a positive number")),
    };
    let frames = match value.get("frames").and_then(Value::as_u64) {
        None => 1,
        Some(n) => u32::try_from(n).map_err(|_| "`frames` is too large")?,
    };
    let (still_width, still_height, default_steps) = if frames > 1 {
        (832, 480, 4)
    } else {
        (1024, 1024, 8)
    };
    let source = source(studio, &value)?;
    let (init, default_width, default_height) = match source {
        // A video keeps the shape of its picture but not its size.
        Some((init, width, height)) if frames > 1 => {
            let (width, height) = fit(width, height, VIDEO_AREA);
            (Some(init), width, height)
        }
        Some((init, width, height)) => (Some(init), width, height),
        None => (None, still_width, still_height),
    };
    let loras = value
        .get("loras")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|lora| {
            let name = lora.get("name").and_then(Value::as_str);
            let weight = lora.get("weight").and_then(Value::as_f64).unwrap_or(1.0);
            Ok(Lora {
                name: name.ok_or("a LoRA needs a `name`")?.to_owned(),
                weight: percent(weight),
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    // Without a seed, every request makes a new picture.
    let random = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| i64::from(since.subsec_nanos()));
    // A video is told how the real world behaves, unless asked not to.
    let realism = value.get("realism").and_then(Value::as_bool) != Some(false);
    let prompt = if frames > 1 && realism {
        grounded(prompt)
    } else {
        prompt.to_owned()
    };
    Ok(Request {
        prompt,
        width: size("width", default_width)?,
        height: size("height", default_height)?,
        steps: size("steps", default_steps)?,
        seed: value.get("seed").and_then(Value::as_i64).unwrap_or(random),
        init,
        loras,
        frames,
    })
}

/// Strength used when an edit does not say.
const DEFAULT_STRENGTH: f64 = 0.5;

/// The image an edit starts from, with the size a new image would take from it.
///
/// # Complexity
/// O(n) in the size of an uploaded image, O(log n) for an earlier job.
fn source(studio: &Studio, value: &Value) -> Result<Option<(Init, u32, u32)>, String> {
    let upload = |key: &str| -> Result<Option<String>, String> {
        let Some(text) = value.get(key).and_then(Value::as_str) else {
            return Ok(None);
        };
        let bytes = BASE64
            .decode(text)
            .map_err(|_| format!("`{key}` is not base64"))?;
        match studio.store_input(&bytes) {
            Ok(path) => Ok(Some(path)),
            Err(Error::Invalid(why)) => Err(why),
            Err(error) => Err(format!("{error:?}")),
        }
    };
    let (image, width, height) = if let Some(id) = value.get("init_job").and_then(Value::as_u64) {
        let id = JobId::new(id);
        let earlier = studio.job(id).ok().flatten();
        match (earlier, studio.image(id)) {
            (Some(job), Some(path)) if job.request.frames == 1 => (
                path.display().to_string(),
                job.request.width,
                job.request.height,
            ),
            _ => return Err("`init_job` has no image".to_owned()),
        }
    } else if let Some(path) = upload("init_image")? {
        (path, 1024, 1024)
    } else {
        return Ok(None);
    };
    let strength = value
        .get("strength")
        .and_then(Value::as_f64)
        .unwrap_or(DEFAULT_STRENGTH);
    let init = Init {
        image,
        mask: upload("mask_image")?,
        strength: u8::try_from(percent(strength)).unwrap_or(0),
    };
    Ok(Some((init, width, height)))
}

/// A fraction as a whole percentage; out of range values stay out of range.
///
/// # Complexity
/// O(1).
fn percent(fraction: f64) -> i16 {
    // A float to integer cast saturates, so the range check still sees the excess.
    (fraction * 100.0).round() as i16
}

/// Queues a job.
///
/// # Complexity
/// O(log n + p) for a prompt of length p.
fn submit(studio: &Studio, body: &[u8]) -> Outgoing {
    let asked = match parse(studio, body) {
        Ok(asked) => asked,
        Err(why) => return refusal(400, &why),
    };
    let seconds = studio.estimate(&asked);
    match studio.submit(&asked) {
        Ok(id) => reply(201, &json!({ "id": id.get(), "estimate_seconds": seconds })),
        Err(error) => failure(&error),
    }
}

/// The newest jobs.
///
/// # Complexity
/// O(k + log n) for k jobs.
fn list(studio: &Studio, limit: u32) -> Outgoing {
    match studio.jobs(limit) {
        Ok(jobs) => {
            let jobs: Vec<Value> = jobs.iter().map(|job| describe(studio, job)).collect();
            reply(200, &json!({ "jobs": jobs }))
        }
        Err(error) => failure(&error),
    }
}

/// What the studio is busy with besides jobs.
///
/// # Complexity
/// O(1).
fn status(studio: &Studio) -> Outgoing {
    let download = studio
        .download()
        .map(|d| json!({ "file": d.file, "have": d.have, "total": d.total }));
    reply(
        200,
        &json!({
            "download": download,
            "setup": studio.setup().fetching(),
            "doing": studio.doing(),
            "free_memory_percent": free_memory(),
        }),
    )
}

/// A job as JSON.
///
/// # Complexity
/// O(p) for a prompt of length p.
fn describe(studio: &Studio, job: &Job) -> Value {
    let (state, step, total) = encode(job.state);
    json!({
        "id": job.id.get(),
        "state": state,
        "step": step,
        "total": total,
        "prompt": job.request.prompt,
        "width": job.request.width,
        "height": job.request.height,
        "steps": job.request.steps,
        "seed": job.request.seed,
        "frames": job.request.frames,
        "seconds": job.seconds,
        "strength": job.request.init.as_ref().map(|i| f64::from(i.strength) / 100.0),
        "loras": job.request.loras.iter()
            .map(|l| json!({ "name": l.name, "weight": f64::from(l.weight) / 100.0 }))
            .collect::<Vec<_>>(),
        "image_path": studio.image(job.id).map(|p| p.display().to_string()),
    })
}

/// What agent writes the films, and whether its key is there (never the key).
///
/// # Complexity
/// O(1).
fn agent_state(studio: &Studio) -> Outgoing {
    let agent = sanggar_app::cloud::Agent::load(&studio.agent_file());
    reply(
        200,
        &json!({ "agent": agent, "cloud": agent.is_cloud(), "key_variable": agent.key_name(),
            "key_present": agent.has_key(), "model": agent.model_name(),
            "providers": sanggar_app::cloud::PROVIDERS }),
    )
}

/// Switches the agent. The key itself is never taken here: it stays in the environment.
///
/// # Complexity
/// O(1).
fn agent_set(studio: &Studio, body: &[u8]) -> Outgoing {
    let Ok(agent) = serde_json::from_slice::<sanggar_app::cloud::Agent>(body) else {
        return refusal(400, "the settings are not valid JSON");
    };
    match agent.save(&studio.agent_file()) {
        Ok(()) => agent_state(studio),
        Err(why) => refusal(400, &why),
    }
}

/// Which ways of making a video are open now: who writes it, who reads it, what leaves the Mac.
///
/// # Complexity
/// O(1).
fn pipeline_state(studio: &Studio) -> Outgoing {
    let agent = sanggar_app::cloud::Agent::load(&studio.agent_file());
    let speech = sanggar_app::speech::Speech::load(&studio.speech_file());
    reply(200, &sanggar_app::pipeline::summary(&agent, &speech))
}

/// Who does each job of a film (writer, pictures, motion, voice), where, and what leaves the Mac.
///
/// # Complexity
/// O(1).
fn roles_state(studio: &Studio) -> Outgoing {
    let agent = sanggar_app::cloud::Agent::load(&studio.agent_file());
    let speech = sanggar_app::speech::Speech::load(&studio.speech_file());
    let kept = sanggar_app::roles::Kept::load(&studio.roles_file());
    reply(200, &sanggar_app::roles::summary(&agent, &speech, &kept))
}

/// Switches roles between this Mac, online and off, one by one or all at once.
///
/// # Complexity
/// O(1).
fn roles_set(studio: &Studio, body: &[u8]) -> Outgoing {
    let Ok(asked) = serde_json::from_slice::<Value>(body) else {
        return refusal(400, "the settings are not valid JSON");
    };
    let (agent, speech, kept) = (
        studio.agent_file(),
        studio.speech_file(),
        studio.roles_file(),
    );
    let files = sanggar_app::roles::Files {
        agent: &agent,
        speech: &speech,
        kept: &kept,
    };
    match sanggar_app::roles::set(files, &asked) {
        Ok(shown) => reply(200, &shown),
        Err(why) => refusal(400, &why),
    }
}

/// Who reads the narration, and whether ElevenLabs has its key (never the key).
///
/// # Complexity
/// O(1).
fn speech_state(studio: &Studio) -> Outgoing {
    let speech = sanggar_app::speech::Speech::load(&studio.speech_file());
    reply(
        200,
        &json!({ "speech": speech, "cloud": speech.is_cloud(), "key_variable": speech.key_name(),
            "key_present": speech.has_key(), "providers": sanggar_app::speech::PROVIDERS }),
    )
}

/// The voices of the person's ElevenLabs account, so one can be picked by its id.
///
/// # Complexity
/// O(v) for v voices; the service dominates.
fn speech_voices(studio: &Studio) -> Outgoing {
    let speech = sanggar_app::speech::Speech::load(&studio.speech_file());
    match speech.voices() {
        Ok(found) => reply(
            200,
            &json!({ "voices": found.iter()
                .map(|(id, name, about)| json!({ "id": id, "name": name, "about": about }))
                .collect::<Vec<_>>() }),
        ),
        Err(why) => refusal(409, &why),
    }
}

/// Switches the narrator. The key itself is never taken here: it stays in the environment.
///
/// # Complexity
/// O(1).
fn speech_set(studio: &Studio, body: &[u8]) -> Outgoing {
    let Ok(speech) = serde_json::from_slice::<sanggar_app::speech::Speech>(body) else {
        return refusal(400, "the settings are not valid JSON");
    };
    match speech.save(&studio.speech_file()) {
        Ok(()) => speech_state(studio),
        Err(why) => refusal(400, &why),
    }
}

/// A JSON response.
///
/// # Complexity
/// O(n) in the size of the value.
pub(crate) fn reply(status: u16, value: &Value) -> Outgoing {
    Outgoing {
        status,
        content_type: "application/json",
        body: value.to_string().into_bytes(),
        file: None,
    }
}

/// An error response.
///
/// # Complexity
/// O(n) in the length of the message.
pub(crate) fn refusal(status: u16, why: &str) -> Outgoing {
    reply(status, &json!({ "error": why }))
}

/// The response to a studio error.
///
/// # Complexity
/// O(n) in the length of the message.
fn failure(error: &Error) -> Outgoing {
    match error {
        Error::Invalid(why) => refusal(400, why),
        Error::NotRunnable => refusal(409, "the job does not exist or already ended"),
        Error::AlreadyRunning => refusal(409, "already running"),
        Error::Storage(why) => refusal(500, why),
    }
}

/// A query parameter, as written.
///
/// # Complexity
/// O(n) in the length of the query.
pub(crate) fn parameter<'a>(query: &'a str, name: &str) -> Option<&'a str> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find_map(|(key, value)| (key == name).then_some(value))
}

/// Compares secrets without leaking where they differ.
///
/// # Complexity
/// O(n) in the length of the expected secret.
fn same(offered: &str, expected: &str) -> bool {
    let difference = offered
        .bytes()
        .zip(expected.bytes())
        .fold(0, |seen, (a, b)| seen | (a ^ b));
    offered.len() == expected.len() && difference == 0
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use sanggar_app::layout::Layout;
    use sanggar_engine::protocol::Report;
    use sanggar_engine::runner::{Backend, BackendError};
    use sanggar_models::manifest::Manifest;

    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\0IHDR\0\0\0\0\0\0\0\0IEND\0\0\0\0";

    struct Instantly;

    impl Backend for Instantly {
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
            Ok(Report::Completed(vec![PNG.to_vec()]))
        }
        fn cancel(&mut self, _: &str) -> Result<(), BackendError> {
            Ok(())
        }
    }

    struct Server {
        studio: Option<Studio>,
        guard: Guard,
        dir: PathBuf,
    }

    impl Server {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("sanggar-api-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let manifest = Manifest {
                id: "m".into(),
                folder: None,
                name: "M".into(),
                files: Vec::new(),
            };
            let studio = Studio::start(
                Layout::new(&dir),
                manifest,
                Instantly,
                Duration::from_millis(2),
            )
            .unwrap();
            Self {
                studio: Some(studio),
                guard: Guard {
                    port: 7000,
                    token: "secret".into(),
                },
                dir,
            }
        }

        fn send(&self, request: &Incoming) -> Outgoing {
            handle(self.studio.as_ref().unwrap(), &self.guard, request)
        }

        fn call(&self, method: &str, url: &str, body: &str) -> (u16, Value) {
            let answer = self.send(&Incoming {
                method: method.into(),
                url: url.into(),
                host: "127.0.0.1:7000".into(),
                authorization: "Bearer secret".into(),
                body: body.into(),
            });
            let value = serde_json::from_slice(&answer.body).unwrap_or(Value::Null);
            (answer.status, value)
        }
    }

    impl Drop for Server {
        fn drop(&mut self) {
            self.studio = None;
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn get(url: &str, host: &str, authorization: &str) -> Incoming {
        Incoming {
            method: "GET".into(),
            url: url.into(),
            host: host.into(),
            authorization: authorization.into(),
            body: Vec::new(),
        }
    }

    /// A web page elsewhere can point a name at 127.0.0.1; its `Host` gives it away.
    #[test]
    fn refuses_other_host_names() {
        let server = Server::new("host");
        for host in ["evil.example:7000", "127.0.0.1:7001", ""] {
            let answer = server.send(&get("/api/jobs", host, "Bearer secret"));
            assert_eq!(answer.status, 403, "{host}");
        }
        let local = server.send(&get("/api/jobs", "localhost:7000", "Bearer secret"));
        assert_eq!(local.status, 200);
    }

    #[test]
    fn requires_the_token_for_the_api_but_not_the_page() {
        let server = Server::new("token");
        let host = "127.0.0.1:7000";
        for authorization in ["", "Bearer wrong", "secret"] {
            let answer = server.send(&get("/api/jobs", host, authorization));
            assert_eq!(answer.status, 401, "{authorization}");
        }
        // Image tags cannot send headers.
        assert_eq!(
            server.send(&get("/api/jobs?token=secret", host, "")).status,
            200
        );
        let page = server.send(&get("/", host, ""));
        assert_eq!(page.status, 200);
        assert!(page.content_type.starts_with("text/html"));
    }

    #[test]
    fn generates_an_image_end_to_end() {
        let server = Server::new("generate");
        let (status, made) = server.call(
            "POST",
            "/api/jobs",
            r#"{"prompt":"kopi","width":512,"height":512}"#,
        );
        assert_eq!(status, 201);
        let id = made["id"].as_u64().unwrap();
        let started = Instant::now();
        let job = loop {
            let (_, job) = server.call("GET", &format!("/api/jobs/{id}"), "");
            if job["state"] == "done" {
                break job;
            }
            assert!(started.elapsed() < Duration::from_secs(5), "{job}");
            std::thread::sleep(Duration::from_millis(2));
        };
        assert_eq!(job["prompt"], "kopi");
        assert_eq!(job["steps"], 8);
        assert!(job["image_path"].as_str().unwrap().ends_with(".png"));
        let (status, list) = server.call("GET", "/api/jobs?limit=5", "");
        assert_eq!((status, list["jobs"].as_array().unwrap().len()), (200, 1));
        let image = server.send(&get(
            &format!("/api/jobs/{id}/image?token=secret"),
            "127.0.0.1:7000",
            "",
        ));
        assert_eq!((image.status, image.content_type), (200, "image/png"));
        let bytes = std::fs::read(image.file.unwrap()).unwrap();
        assert!(bytes.starts_with(b"\x89PNG"));
        let (status, _) = server.call("POST", &format!("/api/jobs/{id}/cancel"), "");
        assert_eq!(status, 409);
    }

    #[test]
    fn explains_bad_requests() {
        let server = Server::new("bad");
        for body in [
            "not json",
            "{}",
            r#"{"prompt":"a","width":13}"#,
            r#"{"prompt":"a","steps":-1}"#,
        ] {
            let (status, answer) = server.call("POST", "/api/jobs", body);
            assert_eq!(status, 400, "{body}");
            assert!(answer["error"].is_string(), "{answer}");
        }
        for url in ["/api/jobs/99", "/api/jobs/x", "/api/jobs/99/image", "/nope"] {
            assert_eq!(server.call("GET", url, "").0, 404, "{url}");
        }
        assert_eq!(server.call("GET", "/api/status", "").0, 200);
        let (status, estimate) =
            server.call("POST", "/api/estimate", &json!({"prompt":"a"}).to_string());
        assert_eq!((status, estimate["seconds"].is_null()), (200, true));
    }

    #[test]
    fn edits_the_image_of_an_earlier_job() {
        let server = Server::new("edit");
        let (_, made) = server.call(
            "POST",
            "/api/jobs",
            r#"{"prompt":"a","width":512,"height":768}"#,
        );
        let first = made["id"].as_u64().unwrap();
        let started = Instant::now();
        while server.call("GET", &format!("/api/jobs/{first}"), "").1["state"] != "done" {
            assert!(started.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(2));
        }
        let body = json!({"prompt":"b","init_job":first,"strength":0.3}).to_string();
        let (status, made) = server.call("POST", "/api/jobs", &body);
        assert_eq!(status, 201, "{made}");
        let (_, job) = server.call("GET", &format!("/api/jobs/{}", made["id"]), "");
        // The size follows the source unless asked otherwise.
        assert_eq!((&job["width"], &job["height"]), (&json!(512), &json!(768)));
        assert_eq!(job["strength"], 0.3);
        let body = json!({"prompt":"b","init_job":999}).to_string();
        assert_eq!(server.call("POST", "/api/jobs", &body).0, 400);
    }

    #[test]
    fn accepts_an_uploaded_image_and_lists_loras() {
        let server = Server::new("upload");
        let body = json!({"prompt":"b","init_image":"iVBORw0KGgo=","width":512,"height":512});
        assert_eq!(server.call("POST", "/api/jobs", &body.to_string()).0, 201);
        for bad in ["not base64!", "aGVsbG8="] {
            let body = json!({"prompt":"b","init_image":bad}).to_string();
            assert_eq!(server.call("POST", "/api/jobs", &body).0, 400, "{bad}");
        }
        std::fs::write(server.dir.join("models/loras/z.safetensors"), b"").unwrap();
        std::fs::write(server.dir.join("models/loras/notes.txt"), b"").unwrap();
        let (status, answer) = server.call("GET", "/api/loras", "");
        assert_eq!((status, &answer["loras"]), (200, &json!(["z.safetensors"])));
    }

    #[test]
    fn makes_videos_with_their_own_defaults() {
        let server = Server::new("video");
        let (status, made) = server.call("POST", "/api/jobs", r#"{"prompt":"a","frames":49}"#);
        assert_eq!(status, 201, "{made}");
        let url = format!("/api/jobs/{}", made["id"]);
        let started = Instant::now();
        let job = loop {
            let (_, job) = server.call("GET", &url, "");
            if job["state"] == "done" {
                break job;
            }
            assert!(started.elapsed() < Duration::from_secs(5), "{job}");
            std::thread::sleep(Duration::from_millis(2));
        };
        assert_eq!((&job["width"], &job["height"]), (&json!(832), &json!(480)));
        assert_eq!((&job["steps"], &job["frames"]), (&json!(4), &json!(49)));
        let output = server.send(&get(
            &format!("{url}/image?token=secret"),
            "127.0.0.1:7000",
            "",
        ));
        assert_eq!((output.status, output.content_type), (200, "video/webm"));
    }

    #[test]
    fn animates_the_picture_of_an_earlier_job() {
        let server = Server::new("animate");
        let make = |body: String| {
            let (status, made) = server.call("POST", "/api/jobs", &body);
            assert_eq!(status, 201, "{made}");
            let id = made["id"].as_u64().unwrap();
            let started = Instant::now();
            loop {
                let (_, job) = server.call("GET", &format!("/api/jobs/{id}"), "");
                if job["state"] == "done" {
                    return (id, job);
                }
                assert!(started.elapsed() < Duration::from_secs(5), "{job}");
                std::thread::sleep(Duration::from_millis(2));
            }
        };
        let (still, _) = make(r#"{"prompt":"a","width":1024,"height":1024}"#.to_owned());
        let (clip, job) = make(json!({"prompt":"b","init_job":still,"frames":49}).to_string());
        assert_eq!((&job["width"], &job["height"]), (&json!(608), &json!(608)));
        assert_eq!((&job["steps"], &job["frames"]), (&json!(4), &json!(49)));
        let again = json!({"prompt":"c","init_job":clip,"frames":49}).to_string();
        assert_eq!(server.call("POST", "/api/jobs", &again).0, 400);
    }

    fn has(parts: &[&str]) {
        for part in parts {
            assert!(PAGE.contains(part), "the page lacks `{part}`");
        }
    }

    /// The text between the first `from` and the next closing brace line of a function in the page.
    fn body_of(function: &str) -> &'static str {
        let start = PAGE
            .find(function)
            .unwrap_or_else(|| panic!("the page lacks `{function}`"));
        let rest = &PAGE[start..];
        &rest[..rest.find("\n}\n").unwrap_or(rest.len())]
    }

    #[test]
    fn no_two_parts_of_the_page_share_an_id() {
        // A second `id="recent"` sent the anime pictures into the first screen's list of work.
        let mut seen = std::collections::BTreeSet::new();
        for piece in PAGE.split(" id=\"").skip(1) {
            let id = piece.split('"').next().unwrap_or_default();
            assert!(seen.insert(id), "the id `{id}` is used twice in the page");
        }
    }

    #[test]
    fn projects_are_listed_by_kind_and_the_first_screen_by_time() {
        let kinds = [
            "Story videos",
            "Films of a place",
            "Explainers",
            "Product ads",
        ];
        let places: Vec<usize> = kinds
            .iter()
            .map(|kind| {
                PAGE.find(&format!("\"{kind}\"]"))
                    .unwrap_or_else(|| panic!("no list of {kind}"))
            })
            .collect();
        assert!(
            places.windows(2).all(|two| two[0] < two[1]),
            "the kinds keep their order"
        );
        let listing = body_of("async function home(");
        assert!(
            listing.contains("$(\"projectKinds\")"),
            "projects are drawn one kind after the other"
        );
        assert!(
            listing.contains("b[0] - a[0]"),
            "the newest work of any kind comes first"
        );
    }

    #[test]
    fn a_film_that_is_playing_stops_when_its_screen_is_put_away() {
        assert!(body_of("function pauseHidden()").contains("film.pause()"));
        // Leaving a screen, and any panel hidden within one, ends the sound.
        assert!(body_of("function show(name, stay)").contains("pauseHidden();"));
        assert!(PAGE.contains("new MutationObserver(() => {\n  clearTimeout(pausing);"));
    }

    #[test]
    fn the_first_screen_asks_what_to_make() {
        has(&[
            "<html lang=\"en\">",
            "What do you want to make?",
            "Product ad",
            "Anime look",
            "Image &amp; clip",
            "Pick up where you left off",
        ]);
        for indonesian in ["Iklan", "Buat ", "Latar", "Gerakkan", "Unduh"] {
            assert!(!PAGE.contains(indonesian), "still says `{indonesian}`");
        }
    }

    #[test]
    fn the_home_page_groups_tools_by_goal_and_explains_itself() {
        has(&[
            "Make a video",
            "Product ad",
            "Scan a product",
            "Make one picture or clip",
            "data-gaya=\"comic\"",
            "data-gaya=\"painted\"",
            "data-gaya=\"3d\"",
            "How it works",
            "Why it runs on your Mac",
            "Technical details: what does the work",
            "Advanced: change a picture file",
            "Open Setup to add it",
            "Common questions",
        ]);
        for tool in ["ad", "video", "scan"] {
            let card = format!("class=\"tool\" data-open=\"{tool}\"");
            assert_eq!(PAGE.matches(&card).count(), 1, "one card for {tool}");
        }
        // Building blocks used by other tools are small links, not cards of their own.
        for piece in ["anime", "studio"] {
            let card = format!("class=\"tool\" data-open=\"{piece}\"");
            assert!(!PAGE.contains(&card), "{piece} is not a home card");
            let link = format!("class=\"link\" data-open=\"{piece}\"");
            assert_eq!(PAGE.matches(&link).count(), 1, "one link for {piece}");
        }
    }

    #[test]
    fn the_work_list_is_short_and_the_privacy_note_is_true() {
        has(&[
            "Show all ${items.length}",
            "only if you switch on an online writer",
        ]);
        assert!(!PAGE.contains("Nothing is sent to a cloud service to make them"));
    }

    #[test]
    fn switching_the_voice_keeps_the_chosen_one_and_own_scenes_send_no_topic() {
        has(&[
            "keeps the voice that was chosen before",
            "no topic is sent to a writer",
            "kept.voice_id",
        ]);
        assert!(
            !PAGE.contains(
                "voice_id: \"\", stability: Number($(\"setStable\").value) }).then(showVoice)"
            ),
            "the source switch must not reset the voice"
        );
    }

    #[test]
    fn settings_has_the_elevenlabs_voice_and_says_where_the_key_goes() {
        has(&[
            "Who reads your films aloud",
            "id=\"setProvider\"",
            "id=\"setVoice\"",
            "id=\"setStable\"",
            "id=\"voiceSave\"",
            "ElevenLabs - sends the words online",
        ]);
    }

    #[test]
    fn the_home_page_has_one_card_for_every_narrated_video_and_no_separate_comic_card() {
        for gone in ["story", "explain", "comic"] {
            let card = format!("class=\"tool\" data-open=\"{gone}\"");
            assert!(!PAGE.contains(&card), "{gone} is a style, not a card");
        }
        assert_eq!(
            PAGE.matches("class=\"tool\" data-open=\"video\"").count(),
            1
        );
        has(&["id=\"comicProvider\"", "id=\"comicVoice\"", "ElevenLabs"]);
    }

    #[test]
    fn the_narrator_panel_serves_every_style_and_says_the_words_go_to_the_cloud() {
        has(&[
            "Drawing and recording scene",
            "for every video you make",
            "are sent to ElevenLabs",
            "id=\"comicWriter\"",
            "id=\"comicLines\"",
            "No voice (captions only)",
            "/api/pipeline",
        ]);
        assert!(
            !PAGE.contains("for comics"),
            "the voice is not only for comics"
        );
    }

    #[test]
    fn roles_switch_between_this_mac_and_off_and_a_wrong_place_is_refused() {
        let server = Server::new("roles");
        let (status, shown) = server.call("GET", "/api/roles", "");
        assert_eq!((status, shown["preset"].clone()), (200, json!("local")));
        let (status, after) = server.call("PUT", "/api/roles", r#"{"voice":"off","motion":"off"}"#);
        assert_eq!((status, after["preset"].clone()), (200, json!("mix")));
        let (_, pipeline) = server.call("GET", "/api/pipeline", "");
        assert_eq!(
            pipeline["voice"]["now"], "no voice",
            "the same choice, seen the old way"
        );
        let (status, _) = server.call("PUT", "/api/roles", r#"{"writer":"off"}"#);
        assert_eq!(status, 400);
    }

    #[test]
    fn the_pipeline_lists_nine_ways_and_a_voice_can_be_switched_off() {
        let server = Server::new("pipeline");
        let (status, shown) = server.call("GET", "/api/pipeline", "");
        assert_eq!(status, 200, "{shown}");
        let said = shown;
        assert_eq!(said["combos"].as_array().map(Vec::len), Some(9));
        let (status, _) = server.call("PUT", "/api/speech", r#"{"provider":"off"}"#);
        assert_eq!(status, 200);
        let (_, after) = server.call("GET", "/api/pipeline", "");
        assert_eq!(after["voice"]["now"], "no voice");
        assert_eq!(after["voice"]["ready"], true);
    }

    #[test]
    fn a_comic_needs_a_topic_or_scenes_of_ones_own() {
        let server = Server::new("ownscenes");
        let (status, why) = server.call("POST", "/api/comics", "{}");
        assert_eq!(status, 400, "{why}");
        assert!(why.to_string().contains("scenes"), "{why}");
    }

    #[test]
    fn the_video_screen_shows_no_empty_player_and_no_next_bar() {
        has(&[
            "id=\"comicPhone\" hidden",
            "\"explain2\", \"video\"].includes(screen)",
        ]);
    }

    #[test]
    fn the_steps_are_named_for_screen_readers_and_a_clean_report_is_not_overclaimed() {
        has(&[
            "Step ${step}: ${label}",
            "does not judge the story or the captions",
            "Camera or subject move",
            "Next: sound and video",
        ]);
        assert!(
            !PAGE.contains("Nothing to mend"),
            "a clean check must not read as a verdict on the film"
        );
    }

    #[test]
    fn the_motion_step_names_what_its_fields_hold() {
        has(&["Camera or subject move", "Next: sound and video"]);
        assert!(
            !PAGE.contains("\"Next: sound\""),
            "the step is called Video"
        );
    }

    #[test]
    fn redrawing_every_picture_asks_twice_and_small_targets_are_44px_tall() {
        has(&["Sure? Redraws ${drawn} pictures", "min-height:44px"]);
    }

    #[test]
    fn the_home_page_promises_a_film_from_one_sentence_and_says_the_agent_can_write_scenes() {
        has(&[
            "One sentence can become a short vertical film",
            "Let the agent write the scenes",
        ]);
        assert!(!PAGE.contains("<span>You write the scenes, one line each."));
        assert!(!PAGE.contains("finderSay"), "the finder is gone");
    }

    #[test]
    fn the_studio_has_a_side_menu_a_plan_before_making_and_a_switch_for_every_role() {
        has(&[
            "id=\"side\"",
            "id=\"navProjects\"",
            "data-screen=\"projects\"",
            "Show me the plan",
            "id=\"planLeaves\"",
            "data-roles",
            "/api/roles",
            "All on this Mac",
            "Nothing leaves this Mac.",
        ]);
    }

    #[test]
    fn a_project_opens_as_a_workspace_with_its_scenes_one_panel_and_checks() {
        has(&[
            "data-screen=\"project\"",
            "id=\"wsStages\"",
            "id=\"wsBoard\"",
            "id=\"wsPanel\"",
            "Checked before you share",
            "Open step by step",
            "go(\"project\")",
        ]);
    }

    #[test]
    fn the_page_never_tells_a_marketer_to_run_a_script() {
        assert!(
            !PAGE.contains("scripts/tts.sh"),
            "a terminal command is shown"
        );
        has(&[".btn.primary:disabled", "Memory is nearly full"]);
        assert!(
            !PAGE.contains("scrollIntoView({ block: \"center\""),
            "the finder jumps the page"
        );
    }

    #[test]
    fn the_page_can_animate_a_picture_with_a_steady_camera() {
        has(&["Make it move", "Locked-off tripod shot", "frames: 49"]);
    }

    #[test]
    fn the_product_ad_is_a_guided_flow() {
        has(&[
            "Add photos of your product",
            "These match the real product",
            "Where should your product stand?",
            "Draw 3 scenes",
            "What should the ad say?",
            "Make my video",
            "Download MP4",
            "/api/ads",
            "/photos",
            "/frame?shot=",
            "/render",
            // Motion is fixed text: nothing that could read as smoke can be typed in.
            "Clean clear air.",
            "No brand names",
        ]);
    }

    #[test]
    fn a_picture_can_be_turned_into_anime() {
        has(&[
            "Which picture should become anime?",
            "anime style illustration",
            "init_image",
            "init_job",
            "Use as ad scene",
        ]);
    }

    #[test]
    fn a_step_is_not_opened_before_the_ones_it_needs() {
        has(&["if (!reachable(\"ad\", step)) return adStep(step - 1);"]);
    }

    #[test]
    fn saves_reach_the_server_in_the_order_they_were_made() {
        has(&["saving = saving.catch(() => {}).then("]);
    }

    #[test]
    fn a_tall_cut_out_does_not_stretch_its_card() {
        has(&[".work-card img{position:absolute;inset:0;"]);
    }

    #[test]
    fn video_quality_and_download_size_can_be_chosen() {
        has(&[
            "Draft 480p",
            "HD 720p",
            "MP4 720p",
            "MP4 1080p (enlarged)",
            "/export?size=",
            "1080 × 1920",
        ]);
    }

    #[test]
    fn the_ad_can_be_given_a_voice_over() {
        has(&[
            "Voice-over",
            "Energetic",
            "Friendly",
            "Serious",
            "The language follows your words",
            "ad.voice",
        ]);
    }

    #[test]
    fn the_first_screen_asks_once_and_shows_small_pictures() {
        // A card is only built, and its picture only asked for, when it is shown.
        has(&["/thumb?", "items.slice(0, SHOWN)", "every.slice(0, RECENT)"]);
        assert!(!PAGE.contains("ads.slice(0, 12).map((a) => api("));
    }

    #[test]
    fn videos_are_asked_to_obey_the_real_world() {
        let server = Server::new("grounded");
        let prompt = |frames: u32, extra: &str| {
            let body = format!(
                r#"{{"prompt":"a bus","width":480,"height":832,"frames":{frames}{extra}}}"#
            );
            let (status, made) = server.call("POST", "/api/jobs", &body);
            assert_eq!(status, 201, "{made}");
            let (_, job) = server.call("GET", &format!("/api/jobs/{}", made["id"]), "");
            job["prompt"].as_str().unwrap().to_owned()
        };
        assert!(prompt(9, "").contains("Vehicles move only forward"));
        assert_eq!(prompt(9, r#","realism":false"#), "a bus");
        assert_eq!(prompt(1, ""), "a bus");
    }

    #[test]
    fn smoother_motion_and_realism_can_be_chosen() {
        has(&[
            "Smoother motion (48 fps)",
            "&smooth=1",
            "Keep it realistic",
            "realism",
        ]);
    }

    #[test]
    fn each_tool_shows_a_photograph_that_needs_no_token() {
        let server = Server::new("art");
        for name in ["ad", "story"] {
            has(&[&format!("src=\"/art/{name}.jpg\"")]);
            let asked = Incoming {
                method: "GET".into(),
                url: format!("/art/{name}.jpg"),
                host: format!("127.0.0.1:{}", server.guard.port),
                authorization: String::new(),
                body: Vec::new(),
            };
            let got = handle(server.studio.as_ref().unwrap(), &server.guard, &asked);
            assert_eq!(
                (got.status, got.content_type),
                (200, "image/jpeg"),
                "{name}"
            );
            assert!(got.body.starts_with(&[0xff, 0xd8]), "{name}");
        }
        assert!(!PAGE.contains("art-svg"));
    }

    #[test]
    fn clips_are_fetched_only_once_they_can_be_seen() {
        has(&[
            "new IntersectionObserver(",
            "watching.observe(video)",
            "video.dataset.src",
        ]);
        has(&["if (studioShown()) await refresh();"]);
        assert!(!PAGE.contains("video.src = `/api/jobs/${job.id}/image"));
    }

    #[test]
    fn a_picture_or_clip_is_sent_from_its_file() {
        let server = Server::new("from-file");
        let (_, made) = server.call("POST", "/api/jobs", r#"{"prompt":"a"}"#);
        let path = format!("/api/jobs/{}", made["id"]);
        let deadline = Instant::now() + Duration::from_secs(5);
        while server.call("GET", &path, "").1["state"] != "done" {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        let asked = Incoming {
            method: "GET".into(),
            url: format!("{path}/image?token={}", server.guard.token),
            host: format!("127.0.0.1:{}", server.guard.port),
            authorization: String::new(),
            body: Vec::new(),
        };
        let got = handle(server.studio.as_ref().unwrap(), &server.guard, &asked);
        assert_eq!((got.status, got.content_type), (200, "image/png"));
        assert!(got.body.is_empty(), "the file is not read into memory");
        assert!(got.file.unwrap().is_file());
    }

    #[test]
    fn a_build_is_picked_up_again_and_shared_between_tabs() {
        // An older video must not stop a new build from resuming after a reload.
        assert!(!PAGE.contains("ad.animation && !found.video && !found.render"));
        has(&["if (job && !over(job))", "Already being rendered"]);
    }

    #[test]
    fn the_page_offers_a_film_of_a_real_place_and_the_api_answers_for_it() {
        has(&[
            "data-open=\"place\"",
            "data-screen=\"place\"",
            "id=\"placeAsk\"",
            "/api/places",
            "id=\"placeLacks\"",
        ]);
        let server = Server::new("places");
        // A request too short to name a place is refused, an unknown film is not found.
        let (status, _) = server.call("POST", "/api/places", r#"{"request":"hi"}"#);
        assert_eq!(status, 409);
        assert_eq!(server.call("GET", "/api/places/41", "").0, 404);
        assert_eq!(server.call("GET", "/api/places/41/video", "").0, 404);
    }

    #[test]
    fn the_page_guides_an_explainer_from_words_to_download() {
        has(&[
            "data-gaya=\"3d\"",
            "data-screen=\"explain1\"",
            "data-screen=\"explain2\"",
            "/api/explainers",
            "data-template=\"weight\"",
            "data-template=\"number\"",
            "data-language=\"id\"",
            "data-language=\"other\"",
            "id=\"explainVoice\"",
            "id=\"explainHd\"",
        ]);
    }

    #[test]
    fn the_page_guides_a_story_video_from_scenes_to_download() {
        has(&[
            "data-gaya=\"painted\"",
            "id=\"storyWrite\"",
            "id=\"storyPicture\"",
            "/reference`",
            "function shortName(text, most)",
            "aria-current",
            "so your own lines are never replaced",
            "id=\"storyCard\"",
            "alone: false,",
            "id=\"filmCheck\"",
            "/check`",
            "/api/stories/direct",
            "data-screen=\"story1\"",
            "data-screen=\"story4\"",
            "/api/stories",
            "data-look=\"retro\"",
            "id=\"scenesText\"",
            "id=\"camera\"",
            "id=\"alone\"",
            "What moves",
            "id=\"tone\"",
            "id=\"storyMusic\"",
            "/art/story.jpg",
        ]);
    }

    #[test]
    fn the_page_loads_nothing_its_own_policy_blocks() {
        // The content policy is `default-src 'self'`: a `data:` picture never shows.
        assert!(!PAGE.contains("\"data:image"));
    }

    #[test]
    fn the_place_screen_opens_again_with_its_last_finished_film() {
        // Only a failed or stopped film is forgotten: the key is dropped where the failure
        // of the film this screen follows is handled, and nowhere else.
        let forgets = PAGE.matches("localStorage.removeItem(KEY)").count();
        assert_eq!(forgets, 1);
        assert!(PAGE.contains(
            "} catch (error) {\n      if (mine !== turn) return;\n      // A finished film stays \
             the one this screen opens with; a failed or stopped one does not.\n      \
             localStorage.removeItem(KEY);"
        ));
    }

    #[test]
    fn a_film_of_a_place_says_its_steps_can_be_stopped_and_is_kept_among_the_projects() {
        has(&[
            // The steps are shown as they are said, and the film can be stopped.
            "id=\"placeSteps\" role=\"log\"",
            "steps(now.steps || [])",
            "id=\"placeStop\"",
            "/api/places/${watching}/stop",
            // The films are among the projects, with the others.
            "api(\"GET\", \"/api/places\")",
            "() => placer.card(one)",
            // Who made the models is told beside the film, never in it.
            "id=\"placeMakers\"",
            // A whole report fits, here and in the first screen.
            "id=\"placeAsk\" maxlength=\"4000\"",
            "id=\"idea\" maxlength=\"4000\"",
        ]);
        let server = Server::new("placelist");
        let (status, listed) = server.call("GET", "/api/places", "");
        assert_eq!((status, &listed["films"]), (200, &serde_json::json!([])));
        // A film that is not being made cannot be stopped, and has no picture.
        assert_eq!(server.call("POST", "/api/places/41/stop", "").0, 409);
        assert_eq!(server.call("POST", "/api/places/x/stop", "").0, 404);
        assert_eq!(server.call("GET", "/api/places/41/thumb", "").0, 404);
        // A film kept from an earlier run is listed with what is known of it.
        let folder = server.dir.join("places/7");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("film.mp4"), "v").unwrap();
        std::fs::write(folder.join("request.txt"), "Malioboro at dusk").unwrap();
        std::fs::write(folder.join("steps.log"), "00:01  one\n00:02    two\n").unwrap();
        let (_, listed) = server.call("GET", "/api/places", "");
        assert_eq!(listed["films"][0]["id"], 7);
        assert_eq!(listed["films"][0]["state"], "done");
        assert_eq!(listed["films"][0]["about"]["title"], "Malioboro at dusk");
        assert_eq!(listed["films"][0]["thumb"], false);
        let (_, one) = server.call("GET", "/api/places/7", "");
        assert_eq!(
            one["steps"],
            serde_json::json!(["00:01  one", "00:02    two"])
        );
        assert_eq!(one["about"]["request"], "Malioboro at dusk");
    }

    #[test]
    fn the_first_screen_sends_a_report_or_a_real_place_to_the_film_of_the_place() {
        has(&[
            "data-kind=\"place\"",
            "if (NEWS_WORDS.test(text)) return \"place\";",
            "if (NAMED_PLACE.test(text)) return \"place\";",
            "await placer.ask(idea);",
            // The video screen says so too, where the same words are typed.
            "id=\"placeHint\"",
            "$(\"placeHint\").hidden = !realPlace($(\"comicTopic\").value);",
        ]);
        // The patterns are set before any screen uses them.
        let (patterns, placer) = (PAGE.find("const NEWS_WORDS"), PAGE.find("const placer"));
        assert!(patterns.is_some() && patterns < placer);
    }

    #[test]
    fn every_player_loads_its_film_from_the_studio_itself() {
        // A `blob:` film does not play under the content policy: the player stays black.
        assert!(!PAGE.contains("createObjectURL"));
        assert!(PAGE.contains("/api/places/${id}/video?${secret()}"));
        assert!(PAGE.contains("/api/comics/${made.id}/video?${secret()}"));
    }

    #[test]
    fn setup_lists_every_part_and_fetches_only_what_can_be_fetched() {
        let page = include_str!("../ui/index.html");
        for wanted in [
            "data-screen=\"setup\"",
            "id=\"activity\"",
            "/api/setup",
            "id=\"agentProvider\"",
            "id=\"agentChip\"",
            "/api/agent",
        ] {
            assert!(page.contains(wanted), "{wanted}");
        }
    }

    #[test]
    fn what_is_missing_is_said_on_every_screen_that_needs_it() {
        let page = include_str!("../ui/index.html");
        for wanted in [
            "id=\"needs\"",
            "Not installed yet:",
            "Needs setup:",
            "\"cutter\"",
        ] {
            assert!(page.contains(wanted), "{wanted}");
        }
    }

    #[test]
    fn the_agent_is_local_until_a_cloud_one_is_switched_on_and_no_key_is_kept() {
        let server = Server::new("agent");
        let (status, shown) = server.call("GET", "/api/agent", "");
        assert_eq!((status, shown["cloud"].clone()), (200, json!(false)));
        let (status, _) = server.call("PUT", "/api/agent", r#"{"provider":"skynet"}"#);
        assert_eq!(status, 400);
        let (status, _) = server.call(
            "PUT",
            "/api/agent",
            r#"{"provider":"openai","base_url":"http://evil.example"}"#,
        );
        assert_eq!(status, 400);
        let (status, shown) = server.call(
            "PUT",
            "/api/agent",
            r#"{"provider":"anthropic","key_env":"SANGGAR_NO_SUCH_KEY_VAR"}"#,
        );
        assert_eq!((status, shown["cloud"].clone()), (200, json!(true)));
        assert_eq!(shown["key_present"], json!(false));
        assert_eq!(shown["key_variable"], json!("SANGGAR_NO_SUCH_KEY_VAR"));
        let (_, back) = server.call("PUT", "/api/agent", r#"{"provider":"ollama"}"#);
        assert_eq!(back["cloud"], json!(false));
    }

    #[test]
    fn the_narrator_is_this_macs_voice_until_elevenlabs_is_switched_on_and_no_key_is_kept() {
        let server = Server::new("speech");
        let (status, shown) = server.call("GET", "/api/speech", "");
        assert_eq!((status, shown["cloud"].clone()), (200, json!(false)));
        assert_eq!(shown["key_variable"], json!("ELEVENLABS_API_KEY"));
        let (status, _) = server.call("PUT", "/api/speech", r#"{"provider":"skynet"}"#);
        assert_eq!(status, 400);
        let (status, _) = server.call(
            "PUT",
            "/api/speech",
            r#"{"provider":"elevenlabs","voice_id":"../etc"}"#,
        );
        assert_eq!(status, 400);
        let (status, shown) = server.call(
            "PUT",
            "/api/speech",
            r#"{"provider":"elevenlabs","key_env":"SANGGAR_NO_SUCH_VOICE_KEY"}"#,
        );
        assert_eq!((status, shown["cloud"].clone()), (200, json!(true)));
        assert_eq!(shown["key_present"], json!(false));
        let (_, back) = server.call("PUT", "/api/speech", r#"{"provider":"system"}"#);
        assert_eq!(back["cloud"], json!(false));
    }

    #[test]
    fn publishing_keeps_secrets_in_and_refuses_what_cannot_go() {
        let server = Server::new("publish");
        let (status, shown) = server.call("GET", "/api/publish", "");
        assert_eq!((status, shown["connected"].clone()), (200, json!(false)));
        // Signing in needs the person's own client first.
        assert_eq!(server.call("POST", "/api/publish/connect", "").0, 400);
        let (status, shown) = server.call(
            "PUT",
            "/api/publish/client",
            r#"{"client_id":"abc.apps","client_secret":"TOPSECRET"}"#,
        );
        assert_eq!((status, shown["client"].clone()), (200, json!(true)));
        assert!(!shown.to_string().contains("TOPSECRET"), "never sent back");
        // The file Google lets you download is accepted as it is; a Web client is not.
        let web = r#"{"web":{"client_id":"w.apps","client_secret":"x"}}"#;
        assert_eq!(server.call("PUT", "/api/publish/client", web).0, 400);
        let file = r#"{"installed":{"client_id":"file.apps","client_secret":"S","auth_uri":"https://accounts.google.com/o/oauth2/auth"}}"#;
        let (status, shown) = server.call("PUT", "/api/publish/client", file);
        assert_eq!((status, shown["client"].clone()), (200, json!(true)));
        // A film that does not exist cannot be queued.
        let post = r#"{"film":"explainers/1/film.mp4","title":"T","at":5}"#;
        assert_eq!(server.call("POST", "/api/publish/posts", post).0, 400);
        // A series is accepted and its parts are listed.
        let (status, shown) = server.call(
            "POST",
            "/api/publish/series",
            r#"{"title":"The Pit","premise":"A surveyor finds gold.","parts":["One","Two"],"every_hours":24,"first":100}"#,
        );
        assert_eq!(status, 200);
        assert_eq!(
            shown["series"][0]["parts"].as_array().map(Vec::len),
            Some(2)
        );
        // Writing a part needs the brief only; a missing part is refused.
        let (status, _) = server.call("POST", "/api/publish/series/1/write", r#"{"part":9}"#);
        assert_eq!(status, 404);
        // Attaching needs a film that exists.
        let (status, _) = server.call(
            "POST",
            "/api/publish/series/1/attach",
            r#"{"part":0,"explainer":1}"#,
        );
        assert_eq!(status, 400);
        assert_eq!(server.call("DELETE", "/api/publish/series/1", "").0, 200);
        assert_eq!(
            server.call("POST", "/api/publish/posts/9/approve", "").0,
            404
        );
        let (status, _) = server.call("POST", "/api/publish/series/9/make", r#"{"part":0}"#);
        assert_eq!(status, 404, "a series that is not there is not written");
        assert_eq!(server.call("GET", "/api/publish/nothing", "").0, 404);
        assert_eq!(server.call("GET", "/api/publish/research?q=", "").0, 400);
    }

    #[test]
    fn a_script_opened_from_publish_is_loaded_after_the_editor_is_reset() {
        let page = include_str!("../ui/index.html");
        let reset = page.find("explain.reset();\n    explain.id = explainer;");
        assert!(
            reset.is_some(),
            "reset first, or the id is lost and the sample shows"
        );
        assert!(page.contains("Back to Publish"));
    }

    #[test]
    fn the_page_lets_the_agent_write_the_next_line_from_the_lines_so_far() {
        let page = include_str!("../ui/index.html");
        assert!(page.contains("id=\"addAgentLine\"") && page.contains("/api/explainers/next"));
        assert!(
            page.contains("Add an empty line"),
            "typing by hand is still possible"
        );
    }

    #[test]
    fn a_sign_written_for_old_words_is_not_left_on_new_ones() {
        let page = include_str!("../ui/index.html");
        let follow = page.find("async follow(n)").expect("follow");
        let after = page.get(follow..).expect("rest");
        assert!(after.contains("this.handSigns.has(n)") && after.contains("d.signs[n] = \"\""));
    }

    #[test]
    fn the_page_carries_built_things_from_the_agent_to_the_film() {
        let page = include_str!("../ui/index.html");
        assert!(
            page.matches("d.recipes").count() >= 4,
            "draft, next line, follow and the list"
        );
        assert!(
            page.contains("(built)"),
            "a built thing can be told from a catalog one"
        );
    }

    #[test]
    fn the_page_offers_publishing_and_never_posts_unasked() {
        let server = Server::new("publish-page");
        let page = server.send(&get("/", "127.0.0.1:7000", ""));
        let html = String::from_utf8_lossy(&page.body).into_owned();
        for marker in [
            "data-screen=\"publish\"",
            "id=\"openPublish\"",
            "Sign in with Google",
            "Needs your approval",
        ] {
            assert!(html.contains(marker), "{marker}");
        }
        // Nothing is queued by merely opening the studio.
        let (_, shown) = server.call("GET", "/api/publish", "");
        assert_eq!(shown["posts"], json!([]));
    }

    #[test]
    fn the_page_links_each_google_step_so_setup_is_one_click_each() {
        let server = Server::new("google-links");
        let page = server.send(&get("/", "127.0.0.1:7000", ""));
        let html = String::from_utf8_lossy(&page.body).into_owned();
        for link in [
            "https://console.cloud.google.com/projectcreate",
            "https://console.cloud.google.com/apis/library/youtube.googleapis.com",
            "https://console.cloud.google.com/auth/overview",
            "https://console.cloud.google.com/auth/clients/create",
        ] {
            assert!(html.contains(link), "{link}");
        }
        assert!(
            html.contains("noopener noreferrer"),
            "outside links must not see the page"
        );
    }

    #[test]
    fn the_page_restarts_on_a_new_key_and_explains_an_old_one() {
        let server = Server::new("old-key");
        let page = server.send(&get("/", "127.0.0.1:7000", ""));
        let html = String::from_utf8_lossy(&page.body).into_owned();
        assert!(html.contains("hashchange"));
        assert!(
            html.contains("localStorage"),
            "the key is kept for the plain address"
        );
        assert!(html.contains("does not have the right key"));
        let wrong = server.send(&get("/api/jobs", "127.0.0.1:7000", "Bearer old"));
        assert_eq!(wrong.status, 401);
    }

    #[test]
    fn the_image_and_clip_page_offers_elevenlabs_video_with_labels_and_a_warning() {
        has(&[
            "id=\"cloudBox\"",
            "Compare with ElevenLabs video",
            "The prompt is sent to ElevenLabs",
            "This Mac · Wan ·",
            "/api/cloudclips/options",
        ]);
    }

    #[test]
    fn a_cloud_clip_says_what_it_needs_and_leaves_the_mac_only_when_asked() {
        let server = Server::new("cloudclips");
        let (status, options) = server.call("GET", "/api/cloudclips/options", "");
        assert_eq!(status, 200, "{options}");
        assert_eq!(options["models"].as_array().map(Vec::len), Some(2));
        assert!(
            options["default_label"]
                .as_str()
                .is_some_and(|l| l.starts_with("ElevenLabs ·"))
        );
        let (status, _) = server.call("POST", "/api/cloudclips", r#"{"prompt":"a","seconds":5}"#);
        assert_eq!(status, 400, "seconds must be 4, 6 or 8");
        let (status, why) = server.call(
            "POST",
            "/api/cloudclips",
            r#"{"prompt":"a woman on a bench"}"#,
        );
        assert_eq!(status, 409, "{why}");
        assert_eq!(server.call("GET", "/api/cloudclips/99", "").0, 404);
    }
}
