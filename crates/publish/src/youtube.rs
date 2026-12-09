//! The upload: a resumable-upload session, then the bytes.

use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};

use crate::oauth::{self, Client, Token};
use crate::plan::{Visibility, described};

/// Where videos are sent.
pub const UPLOAD: &str = "https://www.googleapis.com/upload/youtube/v3/videos";

/// What is said about a video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Meta {
    /// The title.
    pub title: String,
    /// The description; `#Shorts` is added.
    pub description: String,
    /// The tags.
    pub tags: Vec<String>,
    /// Public now, or later.
    pub visibility: Visibility,
}

/// The JSON that opens an upload session.
///
/// # Complexity
/// O(c) in the characters of the words.
pub fn session_body(meta: &Meta) -> Value {
    let status = match &meta.visibility {
        Visibility::Now => json!({
            "privacyStatus": "public",
            "selfDeclaredMadeForKids": false,
            "embeddable": true,
        }),
        // YouTube only schedules what starts out private.
        Visibility::At(when) => json!({
            "privacyStatus": "private",
            "publishAt": when,
            "selfDeclaredMadeForKids": false,
            "embeddable": true,
        }),
    };
    json!({
        "snippet": {
            "title": meta.title.trim(),
            "description": described(&meta.description),
            "tags": meta.tags,
            "categoryId": "22",
        },
        "status": status,
    })
}

/// Talks to YouTube and to Google's sign-in. The addresses can be changed to test it.
#[derive(Debug, Clone)]
pub struct Youtube {
    upload: String,
    token: String,
}

impl Default for Youtube {
    /// The real YouTube and Google.
    ///
    /// # Complexity
    /// O(1).
    fn default() -> Self {
        Self {
            upload: UPLOAD.to_owned(),
            token: oauth::TOKEN.to_owned(),
        }
    }
}

impl Youtube {
    /// A client for other addresses, such as a test server.
    ///
    /// # Complexity
    /// O(1).
    pub fn at(upload: &str, token: &str) -> Self {
        Self {
            upload: upload.to_owned(),
            token: token.to_owned(),
        }
    }

    /// An HTTP agent that hands back error statuses instead of failing on them.
    ///
    /// # Complexity
    /// O(1).
    fn agent(patience: Duration) -> ureq::Agent {
        ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(patience))
            .build()
            .into()
    }

    /// Trades a form for a token.
    ///
    /// # Complexity
    /// O(f) in the form; one request.
    fn token_for(&self, form: &str, kept: Option<&str>, now: u64) -> Result<Token, String> {
        let mut answer = Self::agent(Duration::from_secs(30))
            .post(&self.token)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .send(form)
            .map_err(|e| format!("could not reach Google: {e}"))?;
        let text = answer
            .body_mut()
            .read_to_string()
            .map_err(|e| format!("could not read Google's answer: {e}"))?;
        oauth::token_in(&text, kept, now)
    }

    /// The tokens for the code the browser brought back.
    ///
    /// # Complexity
    /// O(1); one request.
    pub fn sign_in(
        &self,
        client: &Client,
        code: &str,
        verifier: &str,
        redirect: &str,
        now: u64,
    ) -> Result<Token, String> {
        self.token_for(
            &oauth::exchange_form(client, code, verifier, redirect),
            None,
            now,
        )
    }

    /// `token` if it still works, otherwise a renewed one.
    ///
    /// # Complexity
    /// O(1); at most one request.
    pub fn fresh(&self, client: &Client, token: &Token, now: u64) -> Result<Token, String> {
        if token.expires > now {
            return Ok(token.clone());
        }
        self.token_for(
            &oauth::refresh_form(client, &token.refresh),
            Some(&token.refresh),
            now,
        )
    }

    /// Sends `film`; the video's id.
    ///
    /// # Complexity
    /// O(s) in the size of the file, streamed, not held in memory.
    pub fn upload(&self, access: &str, film: &Path, meta: &Meta) -> Result<String, String> {
        let size = std::fs::metadata(film)
            .map_err(|e| format!("the film cannot be read: {e}"))?
            .len();
        if size == 0 {
            return Err("the film is empty".into());
        }
        let agent = Self::agent(Duration::from_secs(3600));
        let body = session_body(meta);
        let start = agent
            .post(&format!(
                "{}?uploadType=resumable&part=snippet%2Cstatus",
                self.upload
            ))
            .header("Authorization", &format!("Bearer {access}"))
            .header("X-Upload-Content-Length", &size.to_string())
            .header("X-Upload-Content-Type", "video/mp4")
            .header("Content-Type", "application/json; charset=UTF-8")
            .send(body.to_string())
            .map_err(|e| format!("could not reach YouTube: {e}"))?;
        if start.status().as_u16() != 200 {
            return Err(refused(start));
        }
        let session = start
            .headers()
            .get("location")
            .and_then(|v| v.to_str().ok())
            .ok_or("YouTube gave no upload address")?
            .to_owned();
        let file =
            std::fs::File::open(film).map_err(|e| format!("the film cannot be read: {e}"))?;
        let done = agent
            .put(&session)
            .header("Content-Type", "video/mp4")
            .header("Content-Length", &size.to_string())
            .send(ureq::SendBody::from_owned_reader(file))
            .map_err(|e| format!("the upload broke off: {e}"))?;
        if !matches!(done.status().as_u16(), 200 | 201) {
            return Err(refused(done));
        }
        let mut done = done;
        let text = done
            .body_mut()
            .read_to_string()
            .map_err(|e| format!("could not read YouTube's answer: {e}"))?;
        serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|v| v.get("id").and_then(Value::as_str).map(str::to_owned))
            .ok_or_else(|| "YouTube accepted the film but gave no id".into())
    }
}

/// A sentence for an answer that was not a success, with Google's own reason if it gave one.
///
/// # Complexity
/// O(n) in the length of the answer.
fn refused(mut answer: ureq::http::Response<ureq::Body>) -> String {
    let status = answer.status().as_u16();
    let text = answer.body_mut().read_to_string().unwrap_or_default();
    let reason = serde_json::from_str::<Value>(&text)
        .ok()
        .and_then(|v| {
            v.pointer("/error/errors/0/reason")
                .or_else(|| v.pointer("/error/message"))
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_default();
    match (status, reason.as_str()) {
        (_, "uploadLimitExceeded" | "quotaExceeded" | "rateLimitExceeded") => {
            format!("YouTube's upload limit is used up for now ({reason})")
        }
        (401, _) => "YouTube refused the sign-in: connect again".into(),
        (_, "") => format!("YouTube answered {status}"),
        _ => format!("YouTube answered {status}: {reason}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use std::thread;

    fn meta(visibility: Visibility) -> Meta {
        Meta {
            title: " Gold ".into(),
            description: "About ore".into(),
            tags: vec!["gold".into()],
            visibility,
        }
    }

    #[test]
    fn a_scheduled_video_starts_private_with_its_time() {
        let now = session_body(&meta(Visibility::Now));
        assert_eq!(now["status"]["privacyStatus"], "public");
        assert!(now["status"].get("publishAt").is_none());
        assert_eq!(now["status"]["selfDeclaredMadeForKids"], false);
        let later = session_body(&meta(Visibility::At("2027-01-01T00:00:00Z".into())));
        assert_eq!(later["status"]["privacyStatus"], "private");
        assert_eq!(later["status"]["publishAt"], "2027-01-01T00:00:00Z");
        assert_eq!(later["snippet"]["title"], "Gold");
        assert!(
            later["snippet"]["description"]
                .as_str()
                .is_some_and(|d| d.ends_with("#Shorts"))
        );
    }

    /// A stand-in for YouTube that records what it was sent.
    fn fake(session_status: u16, put_status: u16) -> (String, Arc<Mutex<Vec<String>>>) {
        let server = tiny_http::Server::http("127.0.0.1:0").expect("bind");
        let port = server.server_addr().to_ip().map_or(0, |a| a.port());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        thread::spawn(move || {
            for mut request in server.incoming_requests() {
                let mut body = Vec::new();
                let _ = request.as_reader().read_to_end(&mut body);
                let auth = request
                    .headers()
                    .iter()
                    .find(|h| h.field.equiv("Authorization"))
                    .map(|h| h.value.to_string())
                    .unwrap_or_default();
                if let Ok(mut log) = log.lock() {
                    log.push(format!(
                        "{} {} {} {}",
                        request.method(),
                        request.url(),
                        auth,
                        body.len()
                    ));
                }
                let reply = if request.url().starts_with("/session") {
                    let location = format!("http://127.0.0.1:{port}/put/abc");
                    tiny_http::Response::from_string("")
                        .with_status_code(session_status)
                        .with_header(
                            tiny_http::Header::from_bytes(&b"Location"[..], location.as_bytes())
                                .expect("header"),
                        )
                } else {
                    tiny_http::Response::from_string(r#"{"id":"vid123"}"#)
                        .with_status_code(put_status)
                };
                let _ = request.respond(reply);
            }
        });
        (format!("http://127.0.0.1:{port}"), seen)
    }

    /// A film file of its own, so tests running together never rewrite each other's.
    fn film() -> std::path::PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!(
            "sanggar-yt-{}-{}.mp4",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::write(&path, vec![7u8; 5000]).expect("write");
        path
    }

    #[test]
    fn the_film_goes_up_in_a_session_and_its_id_comes_back() {
        let (base, seen) = fake(200, 201);
        let youtube = Youtube::at(&format!("{base}/session"), &format!("{base}/token"));
        let id = youtube.upload("TOKEN", &film(), &meta(Visibility::Now));
        assert_eq!(id, Ok("vid123".into()));
        let log = seen.lock().expect("log").clone();
        assert_eq!(log.len(), 2, "{log:?}");
        assert!(log.first().is_some_and(|l| {
            l.starts_with("POST /session?uploadType=resumable&part=snippet%2Cstatus Bearer TOKEN")
        }));
        assert!(log.get(1).is_some_and(|l| l.starts_with("PUT /put/abc")));
        assert!(
            log.get(1).is_some_and(|l| l.ends_with(" 5000")),
            "all bytes were sent: {log:?}"
        );
    }

    #[test]
    fn a_refused_session_says_why_in_plain_words() {
        let (base, _) = fake(401, 201);
        let youtube = Youtube::at(&format!("{base}/session"), &format!("{base}/token"));
        let error = youtube.upload("BAD", &film(), &meta(Visibility::Now));
        assert!(error.err().is_some_and(|e| e.contains("connect again")));
        let (base, _) = fake(200, 500);
        let youtube = Youtube::at(&format!("{base}/session"), &format!("{base}/token"));
        let error = youtube.upload("T", &film(), &meta(Visibility::Now));
        assert!(error.err().is_some_and(|e| e.contains("500")));
        let error = youtube.upload("T", Path::new("/nonexistent.mp4"), &meta(Visibility::Now));
        assert!(error.is_err());
    }

    #[test]
    fn a_live_token_is_kept_and_an_old_one_is_renewed() {
        let (base, _) = fake(200, 201);
        let youtube = Youtube::at(&format!("{base}/session"), &format!("{base}/session-token"));
        let client = Client {
            client_id: "i".into(),
            client_secret: String::new(),
        };
        let live = Token {
            access: "a".into(),
            expires: 500,
            refresh: "r".into(),
        };
        assert_eq!(youtube.fresh(&client, &live, 100), Ok(live.clone()));
        // The stand-in answers with an upload id, not a token: the renewal must fail cleanly.
        assert!(youtube.fresh(&client, &live, 900).is_err());
    }
}
