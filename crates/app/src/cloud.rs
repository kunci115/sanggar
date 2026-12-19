//! Which agent writes the films: the local one (Ollama, the default) or one on the internet
//! that the person switched on (Claude, or anything that speaks the OpenAI chat protocol).
//!
//! The choice lives in `agent.json` in the studio's folder. The key never does: the file only
//! names the environment variable that holds it. A cloud agent is used only while the file
//! says so; nothing is sent anywhere otherwise, and a failure is never retried on another
//! provider behind the person's back, because that would send their text where they did not
//! choose.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// The providers that can be switched on.
pub const PROVIDERS: [&str; 3] = ["ollama", "anthropic", "openai"];

/// The agent's settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Agent {
    /// `ollama` (local, the default), `anthropic` or `openai` (any OpenAI-compatible server).
    #[serde(default = "local")]
    pub provider: String,
    /// The model to ask; empty picks a sensible one.
    #[serde(default)]
    pub model: String,
    /// For `openai`: the server's base address, for example `https://api.openai.com/v1`.
    #[serde(default)]
    pub base_url: String,
    /// The environment variable that holds the key; empty means the provider's usual one.
    #[serde(default)]
    pub key_env: String,
}

/// The default provider's name.
///
/// # Complexity
/// O(1).
fn local() -> String {
    "ollama".to_owned()
}

impl Default for Agent {
    /// The local agent.
    ///
    /// # Complexity
    /// O(1).
    fn default() -> Self {
        Self {
            provider: local(),
            model: String::new(),
            base_url: String::new(),
            key_env: String::new(),
        }
    }
}

impl Agent {
    /// The settings kept in `file`; the local agent if there is none or it cannot be read.
    ///
    /// # Complexity
    /// O(1).
    #[must_use]
    pub fn load(file: &Path) -> Self {
        std::fs::read_to_string(file)
            .ok()
            .and_then(|text| serde_json::from_str::<Self>(&text).ok())
            .filter(|agent| agent.check().is_ok())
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

    /// Refuses a provider that is not known, an address that is not https (or a local one) and
    /// names that cannot be a model or a variable.
    ///
    /// # Complexity
    /// O(n) in the lengths of the fields.
    pub fn check(&self) -> Result<(), String> {
        if !PROVIDERS.contains(&self.provider.as_str()) {
            return Err("the provider is ollama, anthropic or openai".to_owned());
        }
        let plain = |text: &str, most: usize, extra: &str| {
            text.chars().count() <= most
                && text
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
        };
        if !plain(&self.model, 80, "-_.:/") || !plain(&self.key_env, 60, "_") {
            return Err("the model or the key variable has odd characters".to_owned());
        }
        if self.provider == "openai" && !self.base_url.is_empty() {
            let local = ["http://127.0.0.1", "http://localhost", "http://[::1]"]
                .iter()
                .any(|p| self.base_url.starts_with(p));
            if !(self.base_url.starts_with("https://") || local) || self.base_url.len() > 200 {
                return Err(
                    "the address must start with https:// (or be on this machine)".to_owned(),
                );
            }
        }
        Ok(())
    }

    /// Whether the agent runs on the internet.
    ///
    /// # Complexity
    /// O(1).
    #[must_use]
    pub fn is_cloud(&self) -> bool {
        self.provider != "ollama"
    }

    /// The name of the variable that holds the key.
    ///
    /// # Complexity
    /// O(1).
    #[must_use]
    pub fn key_name(&self) -> String {
        if !self.key_env.is_empty() {
            return self.key_env.clone();
        }
        match self.provider.as_str() {
            "anthropic" => "ANTHROPIC_API_KEY",
            _ => "OPENAI_API_KEY",
        }
        .to_owned()
    }

    /// Whether the key is there (never the key itself).
    ///
    /// # Complexity
    /// O(1).
    #[must_use]
    pub fn has_key(&self) -> bool {
        std::env::var(self.key_name()).is_ok_and(|key| !key.trim().is_empty())
    }

    /// The model asked.
    ///
    /// # Complexity
    /// O(1).
    #[must_use]
    pub fn model_name(&self) -> String {
        if !self.model.is_empty() {
            return self.model.clone();
        }
        match self.provider.as_str() {
            "anthropic" => "claude-sonnet-5-5",
            _ => "gpt-4o-mini",
        }
        .to_owned()
    }

    /// The address, headers and body of the request that asks the agent, as plain data so
    /// that it can be checked without the internet.
    ///
    /// # Complexity
    /// O(n) in the size of the texts.
    #[must_use]
    pub fn request(&self, key: &str, skill: &str, topic: &str, schema: &Value) -> Request {
        self.request_with(key, skill, topic, &[], schema)
    }

    /// Like [`Agent::request`], with PNG pictures for the agent to look at.
    ///
    /// # Complexity
    /// O(n) in the size of the texts and pictures.
    #[must_use]
    pub fn request_with(
        &self,
        key: &str,
        skill: &str,
        topic: &str,
        pictures: &[Vec<u8>],
        schema: &Value,
    ) -> Request {
        use base64::Engine as _;
        let seen = |anthropic: bool| -> Value {
            let mut parts: Vec<Value> = pictures
                .iter()
                .map(|png| {
                    let data = base64::engine::general_purpose::STANDARD.encode(png);
                    // A photograph found on the internet is a JPEG; saying PNG gets it refused.
                    let kind = if png.starts_with(&[0xFF, 0xD8]) { "image/jpeg" } else { "image/png" };
                    if anthropic {
                        json!({ "type": "image", "source": { "type": "base64", "media_type": kind, "data": data } })
                    } else {
                        json!({ "type": "image_url", "image_url": { "url": format!("data:{kind};base64,{data}") } })
                    }
                })
                .collect();
            parts.push(json!({ "type": "text", "text": topic }));
            if pictures.is_empty() {
                json!(topic)
            } else {
                Value::Array(parts)
            }
        };
        let system = format!(
            "{skill}\n\nAnswer with one JSON object only, no other words, that follows this JSON schema:\n{schema}"
        );
        if self.provider == "anthropic" {
            return Request {
                url: "https://api.anthropic.com/v1/messages".to_owned(),
                headers: vec![
                    ("x-api-key".to_owned(), key.to_owned()),
                    ("anthropic-version".to_owned(), "2026-10-21".to_owned()),
                ],
                // The newest models refuse sampling settings and always think first, so
                // there is no temperature and the budget covers thinking and the answer.
                body: json!({
                    "model": self.model_name(), "max_tokens": 16000,
                    "system": system,
                    "messages": [{ "role": "user", "content": seen(true) }],
                    "output_config": { "format": { "type": "json_schema", "schema": strict(schema) } },
                }),
            };
        }
        let base = if self.base_url.is_empty() {
            "https://api.openai.com/v1"
        } else {
            self.base_url.trim_end_matches('/')
        };
        Request {
            url: format!("{base}/chat/completions"),
            headers: vec![("Authorization".to_owned(), format!("Bearer {key}"))],
            body: json!({
                "model": self.model_name(), "temperature": 0.4,
                "response_format": { "type": "json_object" },
                "messages": [
                    { "role": "system", "content": system },
                    { "role": "user", "content": seen(false) },
                ],
            }),
        }
    }

    /// The JSON text inside the answer of the provider, without any code fence around it.
    ///
    /// # Complexity
    /// O(n) in the size of the answer.
    #[must_use]
    pub fn text_of(&self, answer: &Value) -> Option<String> {
        let text = if self.provider == "anthropic" {
            // The answer may start with thinking blocks: take the first block of text.
            answer
                .get("content")
                .and_then(Value::as_array)
                .and_then(|blocks| blocks.iter().find(|b| b["type"] == "text"))
                .and_then(|block| block.get("text"))
        } else {
            answer.pointer("/choices/0/message/content")
        }?
        .as_str()?;
        let (from, to) = (text.find('{')?, text.rfind('}')?);
        (from < to).then(|| text[from..=to].to_owned())
    }

    /// Asks the agent over the internet. Fails, naming the cause, if the key is missing.
    ///
    /// # Complexity
    /// O(n) in the sizes of request and answer; the provider dominates.
    pub fn ask(&self, skill: &str, topic: &str, schema: &Value) -> Result<String, String> {
        self.ask_with(skill, topic, &[], schema)
    }

    /// Like [`Agent::ask`], with PNG pictures for the agent to look at.
    ///
    /// # Complexity
    /// O(n) in the sizes of request, pictures and answer; the provider dominates.
    pub fn ask_with(
        &self,
        skill: &str,
        topic: &str,
        pictures: &[Vec<u8>],
        schema: &Value,
    ) -> Result<String, String> {
        let name = self.key_name();
        let key = std::env::var(&name)
            .ok()
            .filter(|k| !k.trim().is_empty())
            .ok_or_else(|| format!("the cloud agent needs its key in the {name} variable"))?;
        let request = self.request_with(key.trim(), skill, topic, pictures, schema);
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(std::time::Duration::from_secs(300)))
            .http_status_as_error(false)
            .build()
            .into();
        let mut call = agent
            .post(&request.url)
            .header("Content-Type", "application/json");
        for (name, value) in &request.headers {
            call = call.header(name, value);
        }
        let mut response = call
            .send(request.body.to_string())
            .map_err(|e| format!("the cloud agent could not answer: {e}"))?;
        let status = response.status().as_u16();
        let answer = response
            .body_mut()
            .read_to_string()
            .map_err(|e| format!("the cloud agent could not answer: {e}"))?;
        let answer: Value = serde_json::from_str(&answer).map_err(|e| e.to_string())?;
        if status >= 400 {
            let why = answer
                .pointer("/error/message")
                .and_then(Value::as_str)
                .unwrap_or("no reason given");
            return Err(format!("the cloud agent refused ({status}): {why}"));
        }
        self.text_of(&answer)
            .ok_or_else(|| "the cloud agent answered without JSON".to_owned())
    }
}

/// The schema in the form the provider's guaranteed-JSON mode takes: every object closed to
/// other fields, and the size limits it does not know left out (the agent is still told them
/// in words).
///
/// # Complexity
/// O(n) in the size of the schema.
#[must_use]
pub fn strict(schema: &Value) -> Value {
    match schema {
        Value::Object(fields) => {
            let mut kept: serde_json::Map<String, Value> = fields
                .iter()
                .filter(|(key, _)| {
                    !matches!(
                        key.as_str(),
                        "minimum" | "maximum" | "minLength" | "maxLength" | "minItems" | "maxItems"
                    )
                })
                .map(|(key, value)| (key.clone(), strict(value)))
                .collect();
            if kept.get("type").is_some_and(|t| t == "object") {
                kept.insert("additionalProperties".to_owned(), Value::Bool(false));
            }
            Value::Object(kept)
        }
        Value::Array(items) => Value::Array(items.iter().map(strict).collect()),
        other => other.clone(),
    }
}

/// A request to a provider, as data.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    /// Where it goes.
    pub url: String,
    /// The headers besides the content type.
    pub headers: Vec<(String, String)>,
    /// The JSON body.
    pub body: Value,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(provider: &str) -> Agent {
        Agent {
            provider: provider.to_owned(),
            ..Agent::default()
        }
    }

    #[test]
    fn the_agent_is_local_unless_a_file_says_otherwise() {
        let nowhere = Path::new("/nonexistent/agent.json");
        assert!(!Agent::load(nowhere).is_cloud());
        let file = std::env::temp_dir().join(format!("sanggar-agent-{}.json", std::process::id()));
        std::fs::write(&file, "not json").unwrap();
        assert_eq!(Agent::load(&file), Agent::default());
        agent("anthropic").save(&file).unwrap();
        assert!(Agent::load(&file).is_cloud());
        std::fs::write(&file, r#"{"provider":"skynet"}"#).unwrap();
        assert!(!Agent::load(&file).is_cloud());
        let _ = std::fs::remove_file(file);
    }

    #[test]
    fn a_settings_file_never_holds_a_key_and_odd_values_are_refused() {
        let mut one = agent("openai");
        one.base_url = "http://evil.example/v1".into();
        assert!(one.check().is_err());
        one.base_url = "https://openrouter.ai/api/v1".into();
        assert!(one.check().is_ok());
        one.base_url = "http://127.0.0.1:1234/v1".into();
        assert!(one.check().is_ok());
        one.key_env = "sk-live key".into();
        assert!(one.check().is_err());
        assert!(
            !serde_json::to_string(&agent("anthropic"))
                .unwrap()
                .contains("sk-")
        );
    }

    #[test]
    fn claude_is_asked_with_its_header_and_the_schema_in_the_system_text() {
        let ask =
            agent("anthropic").request("K", "be brief", "a topic", &json!({"type": "object"}));
        assert_eq!(ask.url, "https://api.anthropic.com/v1/messages");
        assert!(ask.headers.contains(&("x-api-key".into(), "K".into())));
        assert_eq!(ask.body["messages"][0]["content"], "a topic");
        let system = ask.body["system"].as_str().unwrap();
        assert!(system.starts_with("be brief") && system.contains("\"type\":\"object\""));
        assert_eq!(ask.body["model"], "claude-sonnet-5-5");
        assert!(
            ask.body.get("temperature").is_none(),
            "the newest models refuse it"
        );
        assert_eq!(ask.body["output_config"]["format"]["type"], "json_schema");
    }

    #[test]
    fn the_schema_is_closed_and_loses_the_limits_the_provider_does_not_know() {
        let open = json!({ "type": "object", "properties": {
            "n": { "type": "integer", "minimum": 1, "maximum": 5 },
            "list": { "type": "array", "minItems": 4, "items": { "type": "object", "properties": {} } },
            "kind": { "enum": ["a", "b"] } } });
        let shut = strict(&open);
        assert_eq!(shut["additionalProperties"], false);
        assert_eq!(
            shut["properties"]["list"]["items"]["additionalProperties"],
            false
        );
        assert!(shut["properties"]["n"].get("minimum").is_none());
        assert!(shut["properties"]["list"].get("minItems").is_none());
        assert_eq!(shut["properties"]["kind"]["enum"][1], "b");
    }

    #[test]
    fn thinking_blocks_before_the_text_are_skipped() {
        let answer = json!({"content": [
            {"type": "thinking", "thinking": "{not this}"},
            {"type": "text", "text": "{\"scenes\": []}"}]});
        assert_eq!(
            agent("anthropic").text_of(&answer).as_deref(),
            Some("{\"scenes\": []}")
        );
    }

    #[test]
    fn an_openai_compatible_server_is_asked_at_its_own_address() {
        let mut one = agent("openai");
        one.base_url = "http://localhost:1234/v1/".into();
        let ask = one.request("K", "s", "t", &json!({}));
        assert_eq!(ask.url, "http://localhost:1234/v1/chat/completions");
        assert!(
            ask.headers
                .contains(&("Authorization".into(), "Bearer K".into()))
        );
        assert_eq!(ask.body["response_format"]["type"], "json_object");
    }

    #[test]
    fn the_json_is_picked_out_of_whatever_the_provider_wrapped_it_in() {
        let wrapped =
            json!({"content": [{"type": "text", "text": "```json\n{\"scenes\": []}\n```"}]});
        assert_eq!(
            agent("anthropic").text_of(&wrapped).as_deref(),
            Some("{\"scenes\": []}")
        );
        let plain = json!({"choices": [{"message": {"content": "{\"a\":1}"}}]});
        assert_eq!(
            agent("openai").text_of(&plain).as_deref(),
            Some("{\"a\":1}")
        );
        assert!(agent("openai").text_of(&json!({})).is_none());
    }

    #[test]
    fn without_its_key_a_cloud_agent_says_which_variable_is_missing() {
        let mut one = agent("openai");
        one.key_env = "SANGGAR_TEST_NO_SUCH_KEY".into();
        let why = one.ask("s", "t", &json!({})).unwrap_err();
        assert!(why.contains("SANGGAR_TEST_NO_SUCH_KEY"), "{why}");
        assert!(!one.has_key());
    }

    #[test]
    fn a_photograph_is_sent_as_a_jpeg_and_a_render_as_a_png() {
        let claude = Agent {
            provider: "anthropic".into(),
            ..Agent::default()
        };
        let both = [vec![0xFF, 0xD8, 0xFF, 0xE0], b"\x89PNG".to_vec()];
        let asked = claude.request_with("k", "skill", "look", &both, &json!({}));
        let parts = &asked.body["messages"][0]["content"];
        assert_eq!(parts[0]["source"]["media_type"], "image/jpeg");
        assert_eq!(parts[1]["source"]["media_type"], "image/png");
    }

    #[test]
    fn pictures_travel_with_the_question_in_the_form_each_provider_takes() {
        let claude = Agent {
            provider: "anthropic".into(),
            ..Agent::default()
        };
        let asked = claude.request_with("k", "skill", "look", &[b"png".to_vec()], &json!({}));
        let parts = &asked.body["messages"][0]["content"];
        assert_eq!(parts[0]["type"], "image");
        assert_eq!(parts[0]["source"]["media_type"], "image/png");
        assert_eq!(parts[1]["text"], "look");
        let plain = claude.request("k", "skill", "look", &json!({}));
        assert_eq!(
            plain.body["messages"][0]["content"], "look",
            "no pictures, plain text"
        );
        let other = Agent {
            provider: "openai".into(),
            ..Agent::default()
        };
        let asked = other.request_with("k", "skill", "look", &[b"png".to_vec()], &json!({}));
        let url = asked.body["messages"][1]["content"][0]["image_url"]["url"]
            .as_str()
            .unwrap();
        assert!(url.starts_with("data:image/png;base64,"));
    }
}
