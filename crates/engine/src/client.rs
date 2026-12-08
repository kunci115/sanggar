//! [`Backend`] over the HTTP API of a supervised `sd-server`.

use std::time::Duration;

use serde_json::json;
use ureq::http::Response;
use ureq::{Agent, Body};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;

use crate::governor::plan;
use crate::profile::{WAN_ANIMATE_LORA, WAN_SPEED_LORA, z_image_turbo_sigmas};
use crate::protocol::{Report, parse_job_id, parse_report};
use crate::runner::{Backend, BackendError, Request};
use crate::supervisor::Supervisor;

/// A supervised engine listening on a loopback port.
#[derive(Debug)]
pub struct SdServer {
    base: String,
    agent: Agent,
    supervisor: Supervisor,
    total_ram: u64,
}

impl SdServer {
    /// `base` is the server's origin, such as `http://127.0.0.1:1234`; `total_ram` is in bytes.
    ///
    /// # Complexity
    /// O(n) in the length of `base`.
    pub fn new(base: &str, supervisor: Supervisor, total_ram: u64) -> Self {
        let config = Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .http_status_as_error(false)
            .proxy(None)
            .build();
        Self {
            base: format!("{base}/sdcpp/v1"),
            agent: config.into(),
            supervisor,
            total_ram,
        }
    }

    /// Process id of the engine.
    ///
    /// # Complexity
    /// O(1).
    pub fn pid(&mut self) -> Option<u32> {
        self.supervisor.pid()
    }
}

impl Backend for SdServer {
    /// Starts the process and waits for its capabilities to answer.
    ///
    /// # Complexity
    /// O(p) for p readiness probes.
    fn ensure_running(&mut self) -> Result<(), BackendError> {
        let url = format!("{}/capabilities", self.base);
        let agent = &self.agent;
        self.supervisor
            .ensure_running(|| agent.get(&url).call().is_ok_and(|r| r.status() == 200))
            .map_err(BackendError::Unavailable)
    }

    /// Kills the process and starts another.
    ///
    /// # Complexity
    /// O(p) for p readiness probes.
    fn restart(&mut self) -> Result<(), BackendError> {
        self.supervisor.stop();
        self.ensure_running()
    }

    /// Stops the engine process.
    ///
    /// # Complexity
    /// O(1).
    fn release(&mut self) {
        self.supervisor.stop();
    }

    /// Posts to `img_gen`.
    ///
    /// # Complexity
    /// O(n) in the length of the prompt.
    fn submit(&mut self, request: &Request, frugal: bool) -> Result<String, BackendError> {
        let body = submission(self.total_ram, request, frugal).map_err(BackendError::Rejected)?;
        let response = self
            .agent
            .post(format!("{}/{}", self.base, route(request)))
            .header("Content-Type", "application/json")
            .send(body.to_string());
        parse_job_id(&read(response)?).map_err(BackendError::Rejected)
    }

    /// Gets the job.
    ///
    /// # Complexity
    /// O(n) in the size of the answer.
    fn poll(&mut self, id: &str) -> Result<Report, BackendError> {
        let response = self.agent.get(format!("{}/jobs/{id}", self.base)).call();
        // A job the engine no longer knows was lost with a previous process.
        let body = read(response).map_err(|error| match error {
            BackendError::Rejected(reason) => BackendError::Unavailable(reason),
            other => other,
        })?;
        parse_report(&body).map_err(BackendError::Unavailable)
    }

    /// Posts to the job's cancel route.
    ///
    /// # Complexity
    /// O(1) requests.
    fn cancel(&mut self, id: &str) -> Result<(), BackendError> {
        let url = format!("{}/jobs/{id}/cancel", self.base);
        read(self.agent.post(url).send_empty()).map(|_| ())
    }
}

/// The engine's route for a request.
///
/// # Complexity
/// O(1).
fn route(request: &Request) -> &'static str {
    if request.frames > 1 {
        "vid_gen"
    } else {
        "img_gen"
    }
}

/// Frame rate the draft video model was trained at.
const FPS: u32 = 16;

/// Frame rate the model that starts from a picture was trained at.
const ANIMATION_FPS: u32 = 24;

/// The JSON of a video: four steps with a speed adapter, decoded in tiles. A start
/// picture selects the second model.
///
/// # Complexity
/// O(n) in the length of the prompt and the size of the picture.
fn video(request: &Request) -> Result<serde_json::Value, String> {
    let (fps, adapter) = match request.init {
        Some(_) => (ANIMATION_FPS, WAN_ANIMATE_LORA),
        None => (FPS, WAN_SPEED_LORA),
    };
    let mut body = json!({
        "prompt": request.prompt,
        "width": request.width,
        "height": request.height,
        "seed": request.seed,
        "video_frames": request.frames,
        "fps": fps,
        "output_format": "webm",
        "sample_params": {
            "sample_steps": request.steps,
            "sample_method": "lcm",
            "flow_shift": 5.0,
            "guidance": { "txt_cfg": 1.0 },
        },
        "lora": [{ "path": adapter, "multiplier": 1.0 }],
        // Tiled in space to fit 16 GB, whole in time: seams in time flicker.
        "vae_tiling_params": {
            "enabled": true,
            "temporal_tiling": true,
            "extra_tiling_args": "temporal_tile_frames=21",
        },
    });
    if let (Some(init), Some(body)) = (&request.init, body.as_object_mut()) {
        body.insert("init_image".to_owned(), json!(encoded(&init.image)?));
    }
    Ok(body)
}

/// The JSON of a submission on a machine with `total_ram` bytes.
///
/// # Complexity
/// O(n) in the length of the prompt and the size of the input images.
fn submission(
    total_ram: u64,
    request: &Request,
    frugal: bool,
) -> Result<serde_json::Value, String> {
    if request.frames > 1 {
        return video(request);
    }
    let mut body = json!({
        "prompt": request.prompt,
        "width": request.width,
        "height": request.height,
        "seed": request.seed,
        "output_format": "png",
        "sample_params": {
            "sample_steps": request.steps,
            // Turbo checkpoints are distilled: no classifier-free guidance.
            "guidance": { "txt_cfg": 1.0 },
        },
    });
    // The shorter schedule was measured for new images only.
    if request.init.is_none()
        && let Some(sigmas) = z_image_turbo_sigmas(request.steps)
        && let Some(sample) = body.get_mut("sample_params")
        && let Some(sample) = sample.as_object_mut()
    {
        sample.insert("custom_sigmas".to_owned(), json!(sigmas));
    }
    let tiling = plan(total_ram, request.width, request.height, frugal).vae_tiling;
    if tiling && let Some(body) = body.as_object_mut() {
        body.insert("vae_tiling_params".to_owned(), json!({ "enabled": true }));
    }
    if let Some(body) = body.as_object_mut() {
        if let Some(init) = &request.init {
            body.insert("init_image".to_owned(), json!(encoded(&init.image)?));
            body.insert(
                "strength".to_owned(),
                json!(hundredths(init.strength.into())),
            );
            if let Some(mask) = &init.mask {
                body.insert("mask_image".to_owned(), json!(encoded(mask)?));
            }
        }
        let loras: Vec<_> = request
            .loras
            .iter()
            .map(|l| json!({ "path": l.name, "multiplier": hundredths(l.weight) }))
            .collect();
        if !loras.is_empty() {
            body.insert("lora".to_owned(), json!(loras));
        }
    }
    Ok(body)
}

/// A percentage as a fraction.
///
/// # Complexity
/// O(1).
fn hundredths(percent: i16) -> f64 {
    f64::from(percent) / 100.0
}

/// A file in base64, as the engine takes images.
///
/// # Complexity
/// O(n) in the size of the file.
fn encoded(path: &str) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    Ok(BASE64.encode(bytes))
}

/// Largest answer accepted: finished images arrive as base64 inside the job.
const MAX_BODY: u64 = 256 * 1024 * 1024;

/// The body of a successful answer; 4xx means refused, anything else unavailable.
///
/// # Complexity
/// O(n) in the size of the body.
fn read(response: Result<Response<Body>, ureq::Error>) -> Result<String, BackendError> {
    let unavailable = |e: ureq::Error| BackendError::Unavailable(e.to_string());
    let mut response = response.map_err(unavailable)?;
    let status = response.status();
    let body = response
        .body_mut()
        .with_config()
        .limit(MAX_BODY)
        .read_to_string()
        .map_err(unavailable)?;
    if status.is_success() {
        Ok(body)
    } else if status.is_client_error() && status.as_u16() != 429 {
        Err(BackendError::Rejected(format!("{status}: {body}")))
    } else {
        Err(BackendError::Unavailable(format!("{status}: {body}")))
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread::JoinHandle;

    use super::*;
    use crate::supervisor::Launch;

    /// Answers one request with `response` and returns what was asked.
    fn serve_once(status: &'static str, body: &'static str) -> (SdServer, JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut received = Vec::new();
            let mut chunk = [0; 4096];
            loop {
                let read = stream.read(&mut chunk).unwrap();
                received.extend_from_slice(&chunk[..read]);
                if read == 0 || complete(&received) {
                    break;
                }
            }
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).unwrap();
            String::from_utf8(received).unwrap()
        });
        (server(&base), handle)
    }

    fn complete(received: &[u8]) -> bool {
        let text = String::from_utf8_lossy(received);
        let Some((head, body)) = text.split_once("\r\n\r\n") else {
            return false;
        };
        let length = head
            .lines()
            .filter_map(|line| {
                line.to_ascii_lowercase()
                    .strip_prefix("content-length:")
                    .map(str::to_owned)
            })
            .find_map(|value| value.trim().parse::<usize>().ok())
            .unwrap_or(0);
        body.len() >= length
    }

    fn server(base: &str) -> SdServer {
        let launch = Launch {
            program: "/usr/bin/false".into(),
            args: Vec::new(),
            log: None,
            pid_file: None,
            startup_timeout: Duration::from_millis(100),
        };
        SdServer::new(base, Supervisor::new(launch), u64::MAX)
    }

    fn request() -> Request {
        Request {
            prompt: "a \"quoted\" prompt".into(),
            width: 512,
            height: 256,
            steps: 8,
            seed: 7,
            init: None,
            loras: Vec::new(),
            frames: 1,
        }
    }

    #[test]
    fn submits_the_request_the_engine_expects() {
        let (mut server, asked) = serve_once("202 Accepted", r#"{"id":"job_9"}"#);
        assert_eq!(server.submit(&request(), false), Ok("job_9".to_owned()));
        let asked = asked.join().unwrap();
        assert!(asked.starts_with("POST /sdcpp/v1/img_gen "), "{asked}");
        let body: serde_json::Value =
            serde_json::from_str(asked.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(body["prompt"], "a \"quoted\" prompt");
        assert_eq!(
            (&body["width"], &body["height"], &body["seed"]),
            (&512.into(), &256.into(), &7.into())
        );
        assert_eq!(body["sample_params"]["sample_steps"], 8);
        assert_eq!(body["sample_params"]["guidance"]["txt_cfg"], 1.0);
    }

    #[test]
    fn a_bad_request_is_rejected() {
        let (mut server, _asked) = serve_once("400 Bad Request", r#"{"error":"nope"}"#);
        assert!(matches!(
            server.submit(&request(), false),
            Err(BackendError::Rejected(_))
        ));
    }

    #[test]
    fn a_forgotten_job_means_the_engine_is_unavailable() {
        let (mut server, _asked) = serve_once("404 Not Found", r#"{"error":"job not found"}"#);
        assert!(matches!(
            server.poll("job_1"),
            Err(BackendError::Unavailable(_))
        ));
    }

    #[test]
    fn polls_the_job_route() {
        let (mut server, asked) = serve_once("200 OK", r#"{"status":"cancelled"}"#);
        assert_eq!(server.poll("job_1"), Ok(Report::Cancelled));
        assert!(
            asked
                .join()
                .unwrap()
                .starts_with("GET /sdcpp/v1/jobs/job_1 ")
        );
    }

    #[test]
    fn nothing_listening_is_unavailable() {
        let mut server = server("http://127.0.0.1:1");
        assert!(matches!(
            server.poll("job_1"),
            Err(BackendError::Unavailable(_))
        ));
    }

    /// The body of a submission of `request` on a machine with `ram` bytes.
    fn body(ram: u64, request: &Request, frugal: bool) -> serde_json::Value {
        let body = submission(ram, request, frugal).unwrap();
        serde_json::from_str(&body.to_string()).unwrap()
    }

    #[test]
    fn sends_the_shorter_schedule_for_eight_steps_only() {
        let mut asked = request();
        let sent = body(u64::MAX, &asked, false);
        assert_eq!(
            sent["sample_params"]["custom_sigmas"]
                .as_array()
                .map(Vec::len),
            Some(8)
        );
        asked.steps = 4;
        assert!(body(u64::MAX, &asked, false)["sample_params"]["custom_sigmas"].is_null());
    }

    #[test]
    fn asks_for_tiling_only_when_the_plan_does() {
        assert!(body(u64::MAX, &request(), false)["vae_tiling_params"].is_null());
        assert_eq!(
            body(u64::MAX, &request(), true)["vae_tiling_params"]["enabled"],
            true
        );
        assert_eq!(
            body(1, &request(), false)["vae_tiling_params"]["enabled"],
            true
        );
    }

    #[test]
    fn sends_the_input_images_and_adapters() {
        let dir = std::env::temp_dir().join(format!("sanggar-inputs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("i.png"), b"abc").unwrap();
        std::fs::write(dir.join("m.png"), b"xyz").unwrap();
        let mut asked = request();
        asked.init = Some(sanggar_core::job::Init {
            image: dir.join("i.png").display().to_string(),
            mask: Some(dir.join("m.png").display().to_string()),
            strength: 30,
        });
        asked.loras = vec![sanggar_core::job::Lora {
            name: "s.safetensors".into(),
            weight: 80,
        }];
        let sent = body(u64::MAX, &asked, false);
        assert_eq!(sent["init_image"], "YWJj");
        assert_eq!(sent["mask_image"], "eHl6");
        assert_eq!(sent["strength"], 0.3);
        assert_eq!(sent["lora"][0]["path"], "s.safetensors");
        assert_eq!(sent["lora"][0]["multiplier"], 0.8);
        // The shorter schedule was measured for new images only.
        assert!(sent["sample_params"]["custom_sigmas"].is_null());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn asks_for_a_draft_video_with_the_speed_adapter() {
        let mut asked = request();
        asked.frames = 49;
        asked.steps = 4;
        let sent = body(u64::MAX, &asked, false);
        assert_eq!(sent["video_frames"], 49);
        assert_eq!(sent["fps"], 16);
        assert_eq!(sent["output_format"], "webm");
        // Euler paints the distilled model's clips over; LCM re-noises as it was trained.
        assert_eq!(sent["sample_params"]["sample_method"], "lcm");
        assert_eq!(sent["sample_params"]["flow_shift"], 5.0);
        assert_eq!(sent["lora"][0]["path"], crate::profile::WAN_SPEED_LORA);
        assert_eq!(sent["vae_tiling_params"]["temporal_tiling"], true);
        // A cut in time restarts the decoder's memory and the colours jump at every seam,
        // so one temporal tile holds the longest clip: 81 frames are 21 latent ones.
        assert_eq!(
            sent["vae_tiling_params"]["extra_tiling_args"],
            "temporal_tile_frames=21"
        );
        assert_eq!(route(&asked), "vid_gen");
        assert_eq!(route(&request()), "img_gen");
    }

    #[test]
    fn animates_a_picture_with_the_second_video_model() {
        let dir = std::env::temp_dir().join(format!("sanggar-animate-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.png"), b"abc").unwrap();
        let mut asked = request();
        asked.frames = 49;
        asked.steps = 4;
        asked.init = Some(sanggar_core::job::Init {
            image: dir.join("a.png").display().to_string(),
            mask: None,
            strength: 50,
        });
        let sent = body(u64::MAX, &asked, false);
        assert_eq!(sent["init_image"], "YWJj");
        assert_eq!(sent["fps"], 24);
        assert_eq!(sent["lora"][0]["path"], crate::profile::WAN_ANIMATE_LORA);
        assert_eq!(sent["sample_params"]["sample_method"], "lcm");
        assert_eq!(
            sent["vae_tiling_params"]["extra_tiling_args"],
            "temporal_tile_frames=21"
        );
        assert!(sent["strength"].is_null());
        assert_eq!(route(&asked), "vid_gen");
        let _ = std::fs::remove_dir_all(dir);
    }
}
