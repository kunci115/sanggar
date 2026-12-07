//! Requests in, responses out; no sockets here.

use sanggar_app::studio::{Error, Studio};
use sanggar_app::system::free_memory;
use sanggar_core::job::Request;
use sanggar_core::queue::JobId;
use sanggar_store::queue::Job;
use sanggar_store::state::encode;
use serde_json::{Value, json};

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
        ("GET", ["api", "jobs"]) => {
            let limit = parameter(query, "limit").and_then(|v| v.parse().ok());
            list(studio, limit.unwrap_or(DEFAULT_LIMIT).min(500))
        }
        ("POST", ["api", "jobs"]) => submit(studio, &request.body),
        ("POST", ["api", "estimate"]) => match parse(&request.body) {
            Ok(asked) => reply(200, &json!({ "seconds": studio.estimate(&asked) })),
            Err(why) => refusal(400, &why),
        },
        (method, ["api", "jobs", id, rest @ ..]) => match id.parse() {
            Ok(id) => one(studio, method, JobId::new(id), rest),
            Err(_) => refusal(404, "no such job"),
        },
        _ => refusal(404, "no such route"),
    }
}

/// Calls that name a job.
///
/// # Complexity
/// O(log n), plus O(b) to send an image of b bytes.
fn one(studio: &Studio, method: &str, id: JobId, rest: &[&str]) -> Outgoing {
    match (method, rest) {
        ("GET", []) => match studio.job(id) {
            Ok(Some(job)) => reply(200, &describe(studio, &job)),
            Ok(None) => refusal(404, "no such job"),
            Err(error) => failure(&error),
        },
        ("GET", ["image"]) => match studio.image(id).map(std::fs::read) {
            Some(Ok(body)) => Outgoing {
                status: 200,
                content_type: "image/png",
                body,
            },
            _ => refusal(404, "no image"),
        },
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
/// O(n) in the size of the body.
fn parse(body: &[u8]) -> Result<Request, String> {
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
    // Without a seed, every request makes a new picture.
    let random = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| i64::from(since.subsec_nanos()));
    Ok(Request {
        prompt: prompt.to_owned(),
        width: size("width", 1024)?,
        height: size("height", 1024)?,
        steps: size("steps", 8)?,
        seed: value.get("seed").and_then(Value::as_i64).unwrap_or(random),
        init: None,
        loras: Vec::new(),
    })
}

/// Queues a job.
///
/// # Complexity
/// O(log n + p) for a prompt of length p.
fn submit(studio: &Studio, body: &[u8]) -> Outgoing {
    let asked = match parse(body) {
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
        &json!({ "download": download, "free_memory_percent": free_memory() }),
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
        "seconds": job.seconds,
        "image_path": studio.image(job.id).map(|p| p.display().to_string()),
    })
}

/// A JSON response.
///
/// # Complexity
/// O(n) in the size of the value.
fn reply(status: u16, value: &Value) -> Outgoing {
    Outgoing {
        status,
        content_type: "application/json",
        body: value.to_string().into_bytes(),
    }
}

/// An error response.
///
/// # Complexity
/// O(n) in the length of the message.
fn refusal(status: u16, why: &str) -> Outgoing {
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
fn parameter<'a>(query: &'a str, name: &str) -> Option<&'a str> {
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
        assert!(image.body.starts_with(b"\x89PNG"));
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
        std::fs::write(server.dir.join("loras/z.safetensors"), b"").unwrap();
        std::fs::write(server.dir.join("loras/notes.txt"), b"").unwrap();
        let (status, answer) = server.call("GET", "/api/loras", "");
        assert_eq!((status, &answer["loras"]), (200, &json!(["z.safetensors"])));
    }
}
