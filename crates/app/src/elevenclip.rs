//! ElevenLabs' Image & Video API as a cloud reference: the same prompt can be made there and
//! on this Mac, and the two clips compared. The parameters it exposes (seed, negative prompt,
//! a first frame, prompt enhancement, reference images) show what is worth copying locally.
//! Wan is not offered through that API, so the comparison is against Veo or Seedance, not Wan.

use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::speech::Call;

/// The service, without a path.
const HOST: &str = "https://api.elevenlabs.io";

/// How long to wait for one clip before giving up.
const PATIENCE: Duration = Duration::from_secs(20 * 60);

/// How often to ask whether the clip is ready; the service asks for no more than every 10 s.
const EVERY: Duration = Duration::from_secs(10);

/// What a clip is asked to be.
#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    /// The model: `veo-3.1-fast-generate-001`, `veo-3.1-generate-001`, `bytedance-seedance-v2`...
    pub model: String,
    /// Seconds: 4, 6 or 8 for Veo; 4 to 15 for Seedance.
    pub seconds: u32,
    /// `9:16` for a vertical film.
    pub aspect: String,
    /// `720p`, `1080p`...
    pub resolution: String,
    /// Whether the service also makes sound.
    pub audio: bool,
    /// A seed, for a clip that can be made again; Veo and Seedance v2 accept one.
    pub seed: Option<u32>,
    /// What to keep out of the picture; Veo only.
    pub avoid: String,
    /// Whether the service may rewrite the prompt first (Veo does by default).
    pub enhance: bool,
}

impl Default for Clip {
    /// The cheapest vertical clip: Veo 3.1 Fast, 4 s, 720p, silent.
    ///
    /// # Complexity
    /// O(1).
    fn default() -> Self {
        Self {
            model: "veo-3.1-fast-generate-001".to_owned(),
            seconds: 4,
            aspect: "9:16".to_owned(),
            resolution: "720p".to_owned(),
            audio: false,
            seed: None,
            avoid: String::new(),
            enhance: true,
        }
    }
}

/// Where a clip stands.
#[derive(Debug, Clone, PartialEq)]
pub enum State {
    /// Waiting or being made.
    Working,
    /// Ready, at a signed address that expires within about an hour.
    Ready(String),
    /// Refused or failed, with the reason.
    Failed(String),
}

impl Clip {
    /// The request that starts the clip for `prompt`, with `first` as its first frame (mime
    /// type and base64 bytes) when the clip should continue from a picture.
    ///
    /// # Complexity
    /// O(n) in the prompt and the picture.
    #[must_use]
    pub fn request(&self, key: &str, prompt: &str, first: Option<(&str, &str)>) -> Call {
        let veo = self.model.starts_with("veo");
        let mut body = serde_json::Map::new();
        let mut put = |key: &str, value: Value| {
            body.insert(key.to_owned(), value);
        };
        put("model_id", json!(self.model));
        put("prompt", json!(prompt));
        put("aspect_ratio", json!(self.aspect));
        put("duration_secs", json!(self.seconds));
        put("resolution", json!(self.resolution));
        put("generate_audio", json!(self.audio));
        if let Some(seed) = self.seed {
            put("seed", json!(seed));
        }
        if veo {
            put("enhance_prompt", json!(self.enhance));
            if !self.avoid.is_empty() {
                put("negative_prompt", json!(self.avoid));
            }
        }
        if let Some((mime, data)) = first {
            put(
                "start_frame",
                json!({"type": "inline_base64", "content_base64": data, "mime_type": mime}),
            );
        }
        Call {
            url: format!("{HOST}/v1/flows/video"),
            headers: vec![
                ("xi-api-key".to_owned(), key.to_owned()),
                ("Content-Type".to_owned(), "application/json".to_owned()),
            ],
            body: Value::Object(body),
        }
    }

    /// Makes the clip and saves it to `out`: starts it, asks every 10 s until it is ready and
    /// downloads it. Costs credits at the service; a failed clip is not charged.
    ///
    /// # Complexity
    /// O(t) in the waiting time; the service dominates.
    pub fn make(
        &self,
        key: &str,
        prompt: &str,
        first: Option<(&str, &str)>,
        out: &Path,
    ) -> Result<(), String> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(120)))
            .http_status_as_error(false)
            .build()
            .into();
        let call = self.request(key, prompt, first);
        let mut post = agent.post(&call.url);
        for (name, value) in &call.headers {
            post = post.header(name, value);
        }
        let mut sent = post
            .send(call.body.to_string())
            .map_err(|e| format!("ElevenLabs could not answer: {e}"))?;
        let status = sent.status().as_u16();
        let said: Value = serde_json::from_str(
            &sent
                .body_mut()
                .read_to_string()
                .map_err(|e| e.to_string())?,
        )
        .unwrap_or(Value::Null);
        if status >= 400 {
            return Err(format!("ElevenLabs refused ({status}): {}", reason(&said)));
        }
        let id = said
            .get("id")
            .and_then(Value::as_str)
            .ok_or("ElevenLabs gave no id")?
            .to_owned();
        let started = Instant::now();
        loop {
            std::thread::sleep(EVERY);
            let mut got = agent
                .get(&format!("{HOST}/v1/flows/video/{id}"))
                .header("xi-api-key", key)
                .call()
                .map_err(|e| format!("ElevenLabs could not answer: {e}"))?;
            let answer: Value =
                serde_json::from_str(&got.body_mut().read_to_string().map_err(|e| e.to_string())?)
                    .unwrap_or(Value::Null);
            match state(&answer) {
                State::Ready(url) => {
                    let mut file = agent.get(&url).call().map_err(|e| e.to_string())?;
                    let bytes = file.body_mut().read_to_vec().map_err(|e| e.to_string())?;
                    return std::fs::write(out, bytes).map_err(|e| e.to_string());
                }
                State::Failed(why) => return Err(why),
                State::Working if started.elapsed() > PATIENCE => {
                    return Err("the clip took too long".to_owned());
                }
                State::Working => {}
            }
        }
    }
}

/// Where the clip in the service's `answer` stands.
///
/// # Complexity
/// O(1).
#[must_use]
pub fn state(answer: &Value) -> State {
    let text = |key: &str| answer.get(key).and_then(Value::as_str).unwrap_or("");
    match text("status") {
        "completed" if !text("content_url").is_empty() => {
            State::Ready(text("content_url").to_owned())
        }
        "failed" => State::Failed(format!(
            "{}: {}",
            text("failure_reason"),
            text("error_message")
        )),
        _ => State::Working,
    }
}

/// Why the service refused, in its own words.
///
/// # Complexity
/// O(1).
fn reason(answer: &Value) -> String {
    answer
        .pointer("/detail/message")
        .or_else(|| answer.pointer("/detail/status"))
        .or_else(|| answer.get("detail"))
        .map_or_else(|| "no reason given".to_owned(), ToString::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vertical_veo_clip_carries_the_parameters_the_service_documents() {
        let clip = Clip {
            seed: Some(7),
            avoid: "blurry eyes".to_owned(),
            ..Clip::default()
        };
        let call = clip.request("k", "a woman on a bench", Some(("image/png", "AAAA")));
        assert_eq!(call.url, "https://api.elevenlabs.io/v1/flows/video");
        let body = &call.body;
        assert_eq!(body["model_id"], "veo-3.1-fast-generate-001");
        assert_eq!(body["aspect_ratio"], "9:16");
        assert_eq!(body["duration_secs"], 4);
        assert_eq!(body["generate_audio"], false);
        assert_eq!(body["seed"], 7);
        assert_eq!(body["negative_prompt"], "blurry eyes");
        assert_eq!(body["enhance_prompt"], true);
        assert_eq!(body["start_frame"]["type"], "inline_base64");
        assert!(
            call.headers
                .iter()
                .any(|(n, v)| n == "xi-api-key" && v == "k")
        );
    }

    #[test]
    fn other_models_do_not_get_veo_only_fields() {
        let clip = Clip {
            model: "bytedance-seedance-v2-mini".to_owned(),
            avoid: "x".to_owned(),
            ..Clip::default()
        };
        let body = clip.request("k", "p", None).body;
        assert!(body.get("negative_prompt").is_none());
        assert!(body.get("enhance_prompt").is_none());
        assert!(body.get("start_frame").is_none());
    }

    #[test]
    fn a_clip_is_working_until_it_has_an_address_and_failure_says_why() {
        assert_eq!(state(&json!({"status":"pending"})), State::Working);
        assert_eq!(state(&json!({"status":"generating"})), State::Working);
        assert_eq!(
            state(&json!({"status":"completed","content_url":"https://x/y.mp4"})),
            State::Ready("https://x/y.mp4".to_owned())
        );
        assert_eq!(state(&json!({"status":"completed"})), State::Working);
        let failed =
            state(&json!({"status":"failed","failure_reason":"moderated","error_message":"no"}));
        assert_eq!(failed, State::Failed("moderated: no".to_owned()));
    }
}
