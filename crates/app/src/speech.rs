//! Who reads the narration: the voice of this Mac (the default) or ElevenLabs, if the person
//! switched it on.
//!
//! The choice lives in `speech.json` in the studio's folder. The key never does: the file only
//! names the environment variable that holds it. Text is sent to ElevenLabs only while the file
//! says so, and a failure is reported instead of quietly falling back, so the person always
//! knows which voice they heard.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// The voices that can be chosen.
pub const PROVIDERS: [&str; 2] = ["system", "elevenlabs"];

/// A stock ElevenLabs voice, used when none is named.
const USUAL_VOICE: &str = "21m00Tcm4TlvDq8ikWAM";

/// The ElevenLabs model that speaks Indonesian and many other languages.
const USUAL_MODEL: &str = "eleven_multilingual_v2";

/// The narrator's settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Speech {
    /// `system` (this Mac, the default) or `elevenlabs`.
    #[serde(default = "local")]
    pub provider: String,
    /// For `elevenlabs`: the voice; empty picks a stock one.
    #[serde(default)]
    pub voice_id: String,
    /// For `elevenlabs`: the model; empty picks the multilingual one.
    #[serde(default)]
    pub model: String,
    /// The environment variable that holds the key; empty means `ELEVENLABS_API_KEY`.
    #[serde(default)]
    pub key_env: String,
}

/// The default voice's name.
///
/// # Complexity
/// O(1).
fn local() -> String {
    "system".to_owned()
}

/// What to send to ElevenLabs, as plain data so it can be checked without the internet.
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    /// The address.
    pub url: String,
    /// The headers.
    pub headers: Vec<(String, String)>,
    /// The JSON body.
    pub body: Value,
}

impl Default for Speech {
    /// The voice of this Mac.
    ///
    /// # Complexity
    /// O(1).
    fn default() -> Self {
        Self {
            provider: local(),
            voice_id: String::new(),
            model: String::new(),
            key_env: String::new(),
        }
    }
}

impl Speech {
    /// The settings kept in `file`; this Mac's voice if there is none or it cannot be read.
    ///
    /// # Complexity
    /// O(1).
    #[must_use]
    pub fn load(file: &Path) -> Self {
        std::fs::read_to_string(file)
            .ok()
            .and_then(|text| serde_json::from_str::<Self>(&text).ok())
            .filter(|speech| speech.check().is_ok())
            .unwrap_or_default()
    }

    /// Keeps the settings in `file`.
    ///
    /// # Complexity
    /// O(1).
    pub fn save(&self, file: &Path) -> Result<(), String> {
        self.check()?;
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(file, text).map_err(|e| e.to_string())
    }

    /// Refuses a voice that is not known and names that cannot be a voice, a model or a
    /// variable.
    ///
    /// # Complexity
    /// O(n) in the lengths of the fields.
    pub fn check(&self) -> Result<(), String> {
        if !PROVIDERS.contains(&self.provider.as_str()) {
            return Err("the voice is system or elevenlabs".to_owned());
        }
        let plain = |text: &str, most: usize, extra: &str| {
            text.chars().count() <= most
                && text
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
        };
        if !plain(&self.voice_id, 40, "")
            || !plain(&self.model, 60, "-_.")
            || !plain(&self.key_env, 60, "_")
        {
            return Err("the voice, model or key variable has odd characters".to_owned());
        }
        Ok(())
    }

    /// Whether the narration is sent to ElevenLabs.
    ///
    /// # Complexity
    /// O(1).
    #[must_use]
    pub fn is_cloud(&self) -> bool {
        self.provider == "elevenlabs"
    }

    /// The name of the variable that holds the key.
    ///
    /// # Complexity
    /// O(1).
    #[must_use]
    pub fn key_name(&self) -> String {
        if self.key_env.is_empty() {
            "ELEVENLABS_API_KEY".to_owned()
        } else {
            self.key_env.clone()
        }
    }

    /// Whether the key is there (never the key itself).
    ///
    /// # Complexity
    /// O(1).
    #[must_use]
    pub fn has_key(&self) -> bool {
        std::env::var(self.key_name()).is_ok_and(|key| !key.trim().is_empty())
    }

    /// The request that makes ElevenLabs read `text` aloud with `key`.
    ///
    /// # Complexity
    /// O(n) in the length of the text.
    #[must_use]
    pub fn request(&self, key: &str, text: &str) -> Call {
        let voice = if self.voice_id.is_empty() {
            USUAL_VOICE
        } else {
            &self.voice_id
        };
        let model = if self.model.is_empty() {
            USUAL_MODEL
        } else {
            &self.model
        };
        Call {
            url: format!(
                "https://api.elevenlabs.io/v1/text-to-speech/{voice}?output_format=mp3_44100_128"
            ),
            headers: vec![
                ("xi-api-key".to_owned(), key.to_owned()),
                ("Content-Type".to_owned(), "application/json".to_owned()),
                ("Accept".to_owned(), "audio/mpeg".to_owned()),
            ],
            body: json!({ "text": text, "model_id": model }),
        }
    }

    /// Has ElevenLabs read `text` into the MP3 file `out`.
    ///
    /// # Complexity
    /// O(n) in the text and the audio; the service dominates.
    pub fn speak(&self, text: &str, out: &Path) -> Result<(), String> {
        let name = self.key_name();
        let key = std::env::var(&name)
            .ok()
            .filter(|k| !k.trim().is_empty())
            .ok_or_else(|| format!("ElevenLabs needs its key in the {name} variable"))?;
        let call = self.request(key.trim(), text);
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(std::time::Duration::from_secs(120)))
            .http_status_as_error(false)
            .build()
            .into();
        let mut sent = agent.post(&call.url);
        for (name, value) in &call.headers {
            sent = sent.header(name, value);
        }
        let mut response = sent
            .send(call.body.to_string())
            .map_err(|e| format!("ElevenLabs could not answer: {e}"))?;
        let status = response.status().as_u16();
        let bytes = response
            .body_mut()
            .read_to_vec()
            .map_err(|e| format!("ElevenLabs could not answer: {e}"))?;
        if status >= 400 {
            let why = serde_json::from_slice::<Value>(&bytes)
                .ok()
                .and_then(|v| {
                    v.pointer("/detail/message")
                        .or_else(|| v.pointer("/detail"))
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                })
                .unwrap_or_else(|| "no reason given".to_owned());
            return Err(format!("ElevenLabs refused ({status}): {why}"));
        }
        std::fs::write(out, bytes).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_macs_voice_is_the_default_and_nothing_leaves_the_machine() {
        let speech = Speech::load(Path::new("/nonexistent/speech.json"));
        assert_eq!(speech.provider, "system");
        assert!(!speech.is_cloud());
    }

    #[test]
    fn the_request_names_the_voice_and_carries_the_key_only_in_a_header() {
        let speech = Speech {
            provider: "elevenlabs".into(),
            voice_id: "abc123".into(),
            ..Speech::default()
        };
        let call = speech.request("sekrit", "Halo dunia");
        assert!(call.url.contains("/text-to-speech/abc123?"));
        assert!(
            call.headers
                .iter()
                .any(|(n, v)| n == "xi-api-key" && v == "sekrit")
        );
        assert!(!call.url.contains("sekrit") && !call.body.to_string().contains("sekrit"));
        assert_eq!(call.body["model_id"], USUAL_MODEL);
        assert_eq!(call.body["text"], "Halo dunia");
    }

    #[test]
    fn an_unknown_voice_or_odd_names_are_refused() {
        let odd = |change: fn(&mut Speech)| {
            let mut speech = Speech::default();
            change(&mut speech);
            speech.check().is_err()
        };
        assert!(odd(|s| s.provider = "skynet".into()));
        assert!(odd(|s| s.voice_id = "../etc".into()));
        assert!(odd(|s| s.key_env = "A B".into()));
        assert!(Speech::default().check().is_ok());
    }
}
