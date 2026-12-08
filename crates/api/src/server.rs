//! The socket in front of [`handle`](crate::routes::handle), and the client behind MCP.

use std::fs::File;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use sanggar_app::studio::Studio;
use serde_json::{Value, json};
use tiny_http::{Header, Request, Response, Server};
use ureq::Agent;

use crate::mcp::Remote;
use crate::routes::{Guard, Incoming, Outgoing, handle};

/// A server that is listening.
pub struct Listening {
    /// The port actually bound.
    pub port: u16,
    /// Secret for the API.
    pub token: String,
}

/// Largest request body accepted; large enough for an input image in base64.
const BODY_LIMIT: u64 = 32 * 1024 * 1024;

/// Requests served at once.
const THREADS: usize = 4;

/// Listens on loopback and writes `access` so that local clients can find the server.
///
/// # Complexity
/// O(1) to start; each request costs what [`handle`] costs.
pub fn listen(studio: Arc<Studio>, port: u16, access: &Path) -> Result<Listening, String> {
    let server = Server::http(("127.0.0.1", port)).map_err(|e| e.to_string())?;
    let port = server
        .server_addr()
        .to_ip()
        .ok_or("not listening on an IP address")?
        .port();
    let token = secret()?;
    write_private(access, &json!({ "port": port, "token": token }).to_string())?;
    let server = Arc::new(server);
    let guard = Arc::new(Guard {
        port,
        token: token.clone(),
    });
    for _ in 0..THREADS {
        let (server, guard, studio) = (server.clone(), guard.clone(), studio.clone());
        std::thread::spawn(move || {
            for request in server.incoming_requests() {
                answer(&studio, &guard, request);
            }
        });
    }
    Ok(Listening { port, token })
}

/// Reads one request, handles it and responds.
///
/// # Complexity
/// O(b) for a body of b bytes, plus [`handle`].
fn answer(studio: &Studio, guard: &Guard, mut request: Request) {
    let header = |name: &'static str| {
        request
            .headers()
            .iter()
            .find(|h| h.field.equiv(name))
            .map_or_else(String::new, |h| h.value.as_str().to_owned())
    };
    let mut incoming = Incoming {
        method: request.method().as_str().to_owned(),
        url: request.url().to_owned(),
        host: header("Host"),
        authorization: header("Authorization"),
        body: Vec::new(),
    };
    let read = request
        .as_reader()
        .take(BODY_LIMIT + 1)
        .read_to_end(&mut incoming.body);
    let outgoing = if read.is_err() || incoming.body.len() as u64 > BODY_LIMIT {
        Outgoing {
            status: 413,
            content_type: "application/json",
            body: br#"{"error":"request too large"}"#.to_vec(),
            file: None,
        }
    } else {
        handle(studio, guard, &incoming)
    };
    let mut response = Response::from_data(outgoing.body).with_status_code(outgoing.status);
    let headers = [
        ("Content-Type", outgoing.content_type),
        ("X-Content-Type-Options", "nosniff"),
        ("Referrer-Policy", "no-referrer"),
        (
            "Content-Security-Policy",
            "default-src 'self'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; frame-ancestors 'none'",
        ),
    ];
    for (name, value) in headers {
        if let Ok(header) = Header::from_bytes(name, value) {
            response.add_header(header);
        }
    }
    // The client may be gone; nothing is left to do then.
    let _ = request.respond(response);
}

/// The part of a file that a `Range` header asks for.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Span {
    /// All of it: nothing, or nothing understood, was asked.
    Whole,
    /// `length` bytes from `start`.
    Part {
        /// First byte.
        start: u64,
        /// How many.
        length: u64,
    },
    /// Beyond the end.
    Beyond,
}

/// Reads a `Range` header naming one range of bytes of a file of `length` bytes.
///
/// # Complexity
/// O(n) in the length of the header.
#[allow(dead_code)]
fn span(_range: &str, _length: u64) -> Span {
    Span::Whole
}

/// Whether answering may take so long that it must not occupy a serving thread.
///
/// # Complexity
/// O(n) in the length of the address.
#[allow(dead_code)]
fn slow(_url: &str) -> bool {
    false
}

/// 32 random bytes as hexadecimal.
///
/// # Complexity
/// O(1).
fn secret() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    File::open("/dev/urandom")
        .and_then(|mut source| source.read_exact(&mut bytes))
        .map_err(|e| e.to_string())?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Writes a file only its owner can read.
///
/// # Complexity
/// O(n) in the length of the text.
fn write_private(path: &Path, text: &str) -> Result<(), String> {
    let write = || -> std::io::Result<()> {
        // A file left by an earlier run keeps its mode, so start afresh.
        match std::fs::remove_file(path) {
            Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        File::options()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)?
            .write_all(text.as_bytes())
    };
    write().map_err(|e| e.to_string())
}

/// Reaches a running studio through its access file.
pub struct HttpRemote {
    base: String,
    token: String,
    agent: Agent,
}

impl HttpRemote {
    /// Reads the access file written by [`listen`].
    ///
    /// # Complexity
    /// O(n) in the size of the file.
    pub fn from_access(access: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(access)
            .map_err(|_| "the studio is not running; start it with `sanggar serve`".to_owned())?;
        let value: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let port = value.get("port").and_then(Value::as_u64);
        let token = value.get("token").and_then(Value::as_str);
        let (Some(port), Some(token)) = (port, token) else {
            return Err("the access file is damaged".to_owned());
        };
        let agent = Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(30)))
            .build()
            .into();
        Ok(Self {
            base: format!("http://127.0.0.1:{port}"),
            token: token.to_owned(),
            agent,
        })
    }
}

impl Remote for HttpRemote {
    /// Performs one HTTP call.
    ///
    /// # Complexity
    /// O(n) in the sizes of request and answer.
    fn call(&mut self, method: &str, path: &str, body: &Value) -> Result<(u16, Value), String> {
        let url = format!("{}{path}", self.base);
        let bearer = format!("Bearer {}", self.token);
        let sent = if method == "POST" {
            self.agent
                .post(url)
                .header("Authorization", bearer)
                .send(body.to_string())
        } else {
            self.agent.get(url).header("Authorization", bearer).call()
        };
        let mut response = sent.map_err(|e| e.to_string())?;
        let status = response.status().as_u16();
        let text = response
            .body_mut()
            .read_to_string()
            .map_err(|e| e.to_string())?;
        let value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        Ok((status, value))
    }

    /// Waits a second between polls.
    ///
    /// # Complexity
    /// O(1).
    fn pause(&mut self) {
        std::thread::sleep(Duration::from_secs(1));
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::time::Duration;

    use sanggar_app::layout::Layout;
    use sanggar_engine::protocol::Report;
    use sanggar_engine::runner::{Backend, BackendError, Request};
    use sanggar_models::manifest::Manifest;

    use super::{Arc, HttpRemote, Span, Studio, Value, json, listen, slow, span};

    #[test]
    fn one_range_of_bytes_is_understood() {
        let part = |start, length| Span::Part { start, length };
        assert_eq!(span("bytes=0-99", 1000), part(0, 100));
        assert_eq!(span("bytes=900-", 1000), part(900, 100));
        assert_eq!(span("bytes=900-5000", 1000), part(900, 100));
        assert_eq!(span("bytes=-100", 1000), part(900, 100));
        assert_eq!(span("bytes=-5000", 1000), part(0, 1000));
        assert_eq!(span("bytes=1000-", 1000), Span::Beyond);
        assert_eq!(span("bytes=0-", 0), Span::Beyond);
        for odd in [
            "",
            "bytes=",
            "bytes=5-2",
            "bytes=a-b",
            "bytes=0-1,4-5",
            "lines=1-2",
        ] {
            assert_eq!(span(odd, 1000), Span::Whole, "{odd}");
        }
    }

    #[test]
    fn exports_are_answered_off_the_serving_threads() {
        assert!(slow("/api/jobs/3/export?size=720"));
        assert!(!slow("/api/jobs/3/image?token=export"));
        assert!(!slow("/api/status"));
    }
    use crate::mcp::Remote;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\0IHDR\0\0\0\0\0\0\0\0IEND\0\0\0\0";

    struct Instantly;

    impl Backend for Instantly {
        fn ensure_running(&mut self) -> Result<(), BackendError> {
            Ok(())
        }
        fn restart(&mut self) -> Result<(), BackendError> {
            Ok(())
        }
        fn submit(&mut self, _: &Request, _: bool) -> Result<String, BackendError> {
            Ok("job".into())
        }
        fn poll(&mut self, _: &str) -> Result<Report, BackendError> {
            Ok(Report::Completed(vec![PNG.to_vec()]))
        }
        fn cancel(&mut self, _: &str) -> Result<(), BackendError> {
            Ok(())
        }
    }

    /// An assistant asks for an image and gets one, through real sockets.
    #[test]
    fn an_mcp_call_makes_an_image_through_the_socket() {
        let dir = std::env::temp_dir().join(format!("sanggar-socket-{}", std::process::id()));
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
        let access = dir.join("api.json");
        let listening = listen(Arc::new(studio), 0, &access).unwrap();
        assert!(listening.port > 0 && listening.token.len() >= 32);
        let mode = std::fs::metadata(&access).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0, "the token must be private");

        let mut remote = HttpRemote::from_access(&access).unwrap();
        let message = json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
            "params":{"name":"generate_image","arguments":{"prompt":"kopi"}}});
        let answer = crate::mcp::respond(&message.to_string(), &mut remote).unwrap();
        assert_eq!(answer["result"]["isError"], false, "{answer}");

        let huge = json!({ "prompt": "a".repeat(40 * 1024 * 1024) });
        let (status, _) = remote
            .call("POST", "/api/jobs", &huge)
            .unwrap_or((413, Value::Null));
        assert_eq!(status, 413);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
