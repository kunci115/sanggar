//! Signing in to Google from an installed program: authorisation code with PKCE, answered on
//! a loopback address.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// Where the person is sent to agree.
pub const AUTH: &str = "https://accounts.google.com/o/oauth2/v2/auth";
/// Where codes and refresh tokens are exchanged.
pub const TOKEN: &str = "https://oauth2.googleapis.com/token";
/// The one permission asked for: uploading videos, nothing else.
pub const SCOPE: &str = "https://www.googleapis.com/auth/youtube.upload";

/// The OAuth client the person made in their own Google project ("Desktop app").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Client {
    /// Its id.
    pub client_id: String,
    /// Its secret; Google gives desktop clients one.
    #[serde(default)]
    pub client_secret: String,
}

/// A short-lived key and what renews it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Token {
    /// What is sent with each request.
    pub access: String,
    /// When it stops working, in seconds since 1970.
    pub expires: u64,
    /// What gets a new one; kept for good.
    pub refresh: String,
}

/// `text` percent-encoded for a URL or a form.
///
/// # Complexity
/// O(n) in the length of `text`.
pub fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The reverse of [`encode`]; `+` is a space. Bad escapes are kept as they are.
///
/// # Complexity
/// O(n) in the length of `text`.
pub fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let hex = bytes
            .get(at + 1..at + 3)
            .and_then(|pair| std::str::from_utf8(pair).ok())
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());
        match (byte, hex) {
            (b'%', Some(value)) => {
                out.push(value);
                at += 3;
            }
            (b'+', _) => {
                out.push(b' ');
                at += 1;
            }
            _ => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A verifier of 43 characters made from 32 random bytes.
///
/// # Complexity
/// O(1).
pub fn verifier(random: &[u8; 32]) -> String {
    URL_SAFE_NO_PAD.encode(random)
}

/// The challenge Google is shown for `verifier`.
///
/// # Complexity
/// O(n) in the length of `verifier`.
pub fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// The address to open in the browser.
///
/// # Complexity
/// O(n) in the lengths of the parts.
pub fn auth_url(client: &Client, redirect: &str, challenge: &str, state: &str) -> String {
    format!(
        "{AUTH}?client_id={}&redirect_uri={}&response_type=code&scope={}\
         &code_challenge={challenge}&code_challenge_method=S256&state={}",
        encode(&client.client_id),
        encode(redirect),
        encode(SCOPE),
        encode(state)
    )
}

/// The code in the browser's request to the loopback address, if the state matches.
/// `request` is the first line, such as `GET /?code=4%2Fx&state=s HTTP/1.1`.
///
/// # Complexity
/// O(n) in the length of the line.
pub fn code_in(request: &str, state: &str) -> Result<String, String> {
    let target = request.split_whitespace().nth(1).unwrap_or("");
    let query = target.split_once('?').map_or("", |(_, q)| q);
    let find = |name: &str| {
        query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .find(|(key, _)| *key == name)
            .map(|(_, value)| decode(value))
    };
    if let Some(error) = find("error") {
        return Err(format!("Google said: {error}"));
    }
    if find("state").as_deref() != Some(state) {
        return Err("the answer did not come from this sign-in".into());
    }
    find("code").ok_or_else(|| "no code came back".into())
}

/// The form that trades a code for tokens.
///
/// # Complexity
/// O(n) in the lengths of the parts.
pub fn exchange_form(client: &Client, code: &str, verifier: &str, redirect: &str) -> String {
    format!(
        "client_id={}&client_secret={}&code={}&code_verifier={}&grant_type=authorization_code&redirect_uri={}",
        encode(&client.client_id),
        encode(&client.client_secret),
        encode(code),
        encode(verifier),
        encode(redirect)
    )
}

/// The form that renews an access token.
///
/// # Complexity
/// O(n) in the lengths of the parts.
pub fn refresh_form(client: &Client, refresh: &str) -> String {
    format!(
        "client_id={}&client_secret={}&grant_type=refresh_token&refresh_token={}",
        encode(&client.client_id),
        encode(&client.client_secret),
        encode(refresh)
    )
}

/// The token in Google's answer. A refresh answer carries no new refresh token, so `kept`
/// is used then.
///
/// # Complexity
/// O(n) in the length of `answer`.
pub fn token_in(answer: &str, kept: Option<&str>, now: u64) -> Result<Token, String> {
    let value: Value = serde_json::from_str(answer).map_err(|e| format!("not JSON: {e}"))?;
    if let Some(error) = value.get("error").and_then(Value::as_str) {
        return Err(match error {
            "invalid_grant" => "the sign-in expired: connect again".into(),
            other => format!("Google said: {other}"),
        });
    }
    let access = value
        .get("access_token")
        .and_then(Value::as_str)
        .ok_or("no access token")?
        .to_owned();
    let refresh = value
        .get("refresh_token")
        .and_then(Value::as_str)
        .or(kept)
        .ok_or("no refresh token")?
        .to_owned();
    let seconds = value
        .get("expires_in")
        .and_then(Value::as_u64)
        .unwrap_or(3600);
    Ok(Token {
        access,
        expires: now + seconds.saturating_sub(60),
        refresh,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn client() -> Client {
        Client {
            client_id: "id.apps".into(),
            client_secret: "sec ret".into(),
        }
    }

    #[test]
    fn the_challenge_is_the_one_in_the_rfc() {
        // RFC 7636, appendix B.
        assert_eq!(
            challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        assert_eq!(verifier(&[7; 32]).len(), 43);
    }

    #[test]
    fn text_survives_encoding() {
        let odd = "a b/ü&=%+~";
        assert_eq!(decode(&encode(odd)), odd);
        assert_eq!(decode("4%2Fabc+d"), "4/abc d");
        assert_eq!(decode("100%"), "100%");
    }

    #[test]
    fn the_address_asks_for_uploads_only_with_pkce() {
        let url = auth_url(&client(), "http://127.0.0.1:5000", "CH", "ST");
        assert!(url.starts_with(AUTH));
        assert!(url.contains("code_challenge_method=S256"));
        assert!(url.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A5000"));
        assert!(url.contains("youtube.upload"));
        assert!(!url.contains("youtube.force-ssl"));
    }

    #[test]
    fn the_answer_is_accepted_only_with_our_state() {
        let line = "GET /?code=4%2F0AbC&state=ST&scope=x HTTP/1.1";
        assert_eq!(code_in(line, "ST"), Ok("4/0AbC".into()));
        assert!(code_in(line, "OTHER").is_err());
        assert!(code_in("GET /?error=access_denied&state=ST HTTP/1.1", "ST").is_err());
        assert!(code_in("GET /?state=ST HTTP/1.1", "ST").is_err());
        assert!(code_in("", "ST").is_err());
    }

    #[test]
    fn tokens_are_read_and_the_refresh_one_is_kept() {
        let first = r#"{"access_token":"a","expires_in":3600,"refresh_token":"r"}"#;
        let token = token_in(first, None, 1000).map_err(|e| e.to_string());
        assert_eq!(
            token,
            Ok(Token {
                access: "a".into(),
                expires: 4540,
                refresh: "r".into()
            })
        );
        let renewed = r#"{"access_token":"b","expires_in":3600}"#;
        assert_eq!(
            token_in(renewed, Some("r"), 0).map(|t| t.refresh),
            Ok("r".into())
        );
        assert!(token_in(renewed, None, 0).is_err());
        assert!(
            token_in(r#"{"error":"invalid_grant"}"#, None, 0)
                .err()
                .is_some_and(|e| e.contains("connect again"))
        );
    }

    #[test]
    fn forms_hide_nothing_in_the_clear() {
        let form = exchange_form(&client(), "4/c", "V", "http://127.0.0.1:1");
        assert!(form.contains("client_secret=sec%20ret"));
        assert!(form.contains("code=4%2Fc"));
        assert!(refresh_form(&client(), "r").contains("grant_type=refresh_token"));
    }
}
