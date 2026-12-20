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
pub const PROVIDERS: [&str; 3] = ["system", "elevenlabs", "off"];

/// A stock ElevenLabs voice, used when none is named.
const USUAL_VOICE: &str = "21m00Tcm4TlvDq8ikWAM";

/// The ElevenLabs model that speaks many languages and acts on emotion tags such as `[sad]`.
const USUAL_MODEL: &str = "eleven_v3";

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
    /// How steady the voice is, 0 to 100: low is more expressive, high is more even.
    #[serde(default = "loose")]
    pub stability: u8,
}

/// How steady an expressive narrator is by default.
///
/// # Complexity
/// O(1).
fn loose() -> u8 {
    30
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
            stability: loose(),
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
            return Err("the voice is system, elevenlabs or off".to_owned());
        }
        let plain = |text: &str, most: usize, extra: &str| {
            text.chars().count() <= most
                && text
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
        };
        if self.stability > 100 {
            return Err("the stability is 0 to 100".to_owned());
        }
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

    /// Whether the person wants no voice at all: captions and music only.
    ///
    /// # Complexity
    /// O(1).
    #[must_use]
    pub fn is_off(&self) -> bool {
        self.provider == "off"
    }

    /// Words that change whenever who reads the narration does: empty for the voice of this
    /// machine, so a sound made by one narrator is never given to a film that asks for another.
    ///
    /// # Complexity
    /// O(1).
    #[must_use]
    pub fn tag(&self) -> String {
        if self.is_off() {
            "no voice".to_owned()
        } else if self.is_cloud() {
            format!("elevenlabs {} {}", self.voice_id, self.model)
        } else {
            String::new()
        }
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

    /// Whether the model acts on emotion tags written in the text, as `eleven_v3` does.
    ///
    /// # Complexity
    /// O(1).
    #[must_use]
    pub fn acts(&self) -> bool {
        self.is_cloud() && (self.model.is_empty() || self.model.starts_with("eleven_v3"))
    }

    /// `text` with the emotion tag in front, if the model acts on tags and there is one.
    ///
    /// # Complexity
    /// O(n) in the length of the text.
    #[must_use]
    pub fn with_feeling(&self, tag: &str, text: &str) -> String {
        if self.acts() && !tag.is_empty() {
            format!("{tag} {text}")
        } else {
            text.to_owned()
        }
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
            body: json!({
                "text": text,
                "model_id": model,
                "voice_settings": {
                    "stability": f64::from(self.stability) / 100.0,
                    "similarity_boost": 0.75,
                },
            }),
        }
    }

    /// The voices of the person's ElevenLabs account, as (id, name, description).
    ///
    /// # Complexity
    /// O(v) for v voices; the service dominates.
    pub fn voices(&self) -> Result<Vec<(String, String, String)>, String> {
        let name = self.key_name();
        let key = std::env::var(&name)
            .ok()
            .filter(|k| !k.trim().is_empty())
            .ok_or_else(|| format!("ElevenLabs needs its key in the {name} variable"))?;
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(std::time::Duration::from_secs(30)))
            .http_status_as_error(false)
            .build()
            .into();
        let mut response = agent
            .get("https://api.elevenlabs.io/v1/voices")
            .header("xi-api-key", key.trim())
            .call()
            .map_err(|e| format!("ElevenLabs could not answer: {e}"))?;
        let status = response.status().as_u16();
        let body = response
            .body_mut()
            .read_to_string()
            .map_err(|e| format!("ElevenLabs could not answer: {e}"))?;
        if status >= 400 {
            return Err(format!("ElevenLabs refused ({status})"));
        }
        let body: Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
        Ok(listed(&body))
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

impl Speech {
    /// Reads `text` aloud like `speak`, and also returns when each word of it is said, as
    /// (word, start, end) in seconds, taken from the service's own timing of every letter.
    /// A feeling tag such as `[sad]` is not a word and is left out.
    ///
    /// # Complexity
    /// O(n) in the text and the audio; the service dominates.
    pub fn speak_timed(&self, text: &str, out: &Path) -> Result<Vec<(String, f64, f64)>, String> {
        use base64::Engine as _;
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
        let url = call
            .url
            .replace("?output_format", "/with-timestamps?output_format");
        let mut sent = agent.post(&url);
        for (name, value) in &call.headers {
            if name != "Accept" {
                sent = sent.header(name, value);
            }
        }
        let mut response = sent
            .send(call.body.to_string())
            .map_err(|e| format!("ElevenLabs could not answer: {e}"))?;
        if response.status().as_u16() >= 400 {
            return Err(format!("ElevenLabs refused ({})", response.status()));
        }
        let answer: Value = serde_json::from_str(
            &response
                .body_mut()
                .read_to_string()
                .map_err(|e| format!("ElevenLabs could not answer: {e}"))?,
        )
        .map_err(|e| e.to_string())?;
        let audio = answer
            .get("audio_base64")
            .and_then(Value::as_str)
            .ok_or("ElevenLabs sent no audio")?;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(audio)
            .map_err(|e| e.to_string())?;
        std::fs::write(out, bytes).map_err(|e| e.to_string())?;
        Ok(words_timed(answer.get("alignment").unwrap_or(&Value::Null)))
    }
}

/// The (word, start, end) of every word in an ElevenLabs letter timing, without feeling tags
/// like `[sad]`. Nothing if the timing is missing or does not line up.
///
/// # Complexity
/// O(c) for c characters.
#[must_use]
pub fn words_timed(alignment: &Value) -> Vec<(String, f64, f64)> {
    let list = |key: &str| -> Vec<Value> {
        alignment
            .get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let (chars, starts, ends) = (
        list("characters"),
        list("character_start_times_seconds"),
        list("character_end_times_seconds"),
    );
    let mut words: Vec<(String, f64, f64)> = Vec::new();
    let mut open = false;
    for ((c, s), e) in chars.iter().zip(&starts).zip(&ends) {
        let (Some(c), Some(s), Some(e)) = (c.as_str(), s.as_f64(), e.as_f64()) else {
            return Vec::new();
        };
        if c.trim().is_empty() {
            open = false;
        } else if open {
            if let Some(last) = words.last_mut() {
                last.0.push_str(c);
                last.2 = e;
            }
        } else {
            words.push((c.to_owned(), s, e));
            open = true;
        }
    }
    words.retain(|(w, _, _)| !(w.starts_with('[') && w.ends_with(']')));
    words
}

/// The (id, name, description) of every voice in ElevenLabs' answer.
///
/// # Complexity
/// O(v) for v voices.
fn listed(answer: &Value) -> Vec<(String, String, String)> {
    let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or("").to_owned();
    answer
        .get("voices")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| {
            let id = text(v, "voice_id");
            let labels = v.get("labels").and_then(Value::as_object);
            let about: Vec<String> = ["gender", "age", "accent", "description", "use_case"]
                .iter()
                .filter_map(|k| labels?.get(*k)?.as_str().map(str::to_owned))
                .collect();
            (!id.is_empty()).then(|| (id, text(v, "name"), about.join(", ")))
        })
        .collect()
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
    fn a_change_of_narrator_changes_the_tag_and_the_voice_of_this_machine_has_none() {
        let mut speech = Speech::default();
        assert_eq!(speech.tag(), "", "the voice of this machine");
        speech.provider = "elevenlabs".into();
        speech.voice_id = "abc".into();
        let online = speech.tag();
        assert!(
            online.contains("elevenlabs") && online.contains("abc"),
            "{online}"
        );
        speech.voice_id = "xyz".into();
        assert_ne!(speech.tag(), online, "another voice is another narrator");
        speech.provider = "off".into();
        assert!(!speech.tag().is_empty() && speech.tag() != online);
    }

    #[test]
    fn tags_go_in_front_only_for_a_model_that_acts_on_them() {
        let v3 = Speech {
            provider: "elevenlabs".into(),
            ..Speech::default()
        };
        assert_eq!(v3.with_feeling("[sad]", "Halo"), "[sad] Halo");
        assert_eq!(v3.with_feeling("", "Halo"), "Halo");
        let v2 = Speech {
            model: "eleven_multilingual_v2".into(),
            ..v3.clone()
        };
        assert_eq!(v2.with_feeling("[sad]", "Halo"), "Halo");
        assert_eq!(Speech::default().with_feeling("[sad]", "Halo"), "Halo");
        let body = v3.request("k", "x").body;
        assert_eq!(body["model_id"], "eleven_v3");
        assert_eq!(body["voice_settings"]["stability"], 0.3);
    }

    #[test]
    fn the_voices_of_an_account_are_listed_with_what_is_known_of_them() {
        let answer = json!({ "voices": [
            { "voice_id": "a1", "name": "Ayu", "labels": { "gender": "female", "accent": "indonesian" } },
            { "name": "no id" },
        ]});
        assert_eq!(
            listed(&answer),
            vec![(
                "a1".to_owned(),
                "Ayu".to_owned(),
                "female, indonesian".to_owned()
            )]
        );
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
        assert!(odd(|s| s.stability = 101));
        assert!(Speech::default().check().is_ok());
    }

    #[test]
    fn word_times_come_from_the_letters_and_leave_out_the_feeling_tag() {
        let said = "[sad] Laut tenang.";
        let chars: Vec<String> = said.chars().map(|c| c.to_string()).collect();
        let starts: Vec<f64> = (0..chars.len()).map(|i| i as f64 * 0.1).collect();
        let ends: Vec<f64> = starts.iter().map(|s| s + 0.1).collect();
        let timed = words_timed(&json!({
            "characters": chars,
            "character_start_times_seconds": starts,
            "character_end_times_seconds": ends,
        }));
        let words: Vec<&str> = timed.iter().map(|(w, _, _)| w.as_str()).collect();
        assert_eq!(words, ["Laut", "tenang."]);
        assert!((timed.first().map_or(0.0, |w| w.1) - 0.6).abs() < 1e-9);
        assert!((timed.last().map_or(0.0, |w| w.2) - 1.8).abs() < 1e-9);
        assert!(words_timed(&json!(null)).is_empty());
    }
}
