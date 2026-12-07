//! Requests in, responses out; no sockets here.

use sanggar_app::studio::Studio;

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

/// Answers one request.
///
/// # Complexity
/// That of the studio operation it names, plus O(n) in the size of the response.
pub fn handle(_studio: &Studio, _guard: &Guard, _request: &Incoming) -> Outgoing {
    Outgoing {
        status: 501,
        content_type: "text/plain",
        body: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use sanggar_app::layout::Layout;
    use sanggar_engine::protocol::Report;
    use sanggar_engine::runner::{Backend, BackendError};
    use sanggar_models::manifest::Manifest;
    use serde_json::{Value, json};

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
}
