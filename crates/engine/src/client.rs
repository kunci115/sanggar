//! [`Backend`] over the HTTP API of a supervised `sd-server`.

use crate::protocol::Report;
use crate::runner::{Backend, BackendError, Request};
use crate::supervisor::Supervisor;

/// A supervised engine listening on a loopback port.
#[derive(Debug)]
pub struct SdServer {}

impl SdServer {
    /// `base` is the server's origin, such as `http://127.0.0.1:1234`.
    ///
    /// # Complexity
    /// O(n) in the length of `base`.
    pub fn new(_base: &str, _supervisor: Supervisor) -> Self {
        Self {}
    }
}

impl Backend for SdServer {
    /// Starts the process and waits for its capabilities to answer.
    ///
    /// # Complexity
    /// O(p) for p readiness probes.
    fn ensure_running(&mut self) -> Result<(), BackendError> {
        Ok(())
    }

    /// Kills the process and starts another.
    ///
    /// # Complexity
    /// O(p) for p readiness probes.
    fn restart(&mut self) -> Result<(), BackendError> {
        Ok(())
    }

    /// Posts to `img_gen`.
    ///
    /// # Complexity
    /// O(n) in the length of the prompt.
    fn submit(&mut self, _request: &Request) -> Result<String, BackendError> {
        Ok(String::new())
    }

    /// Gets the job.
    ///
    /// # Complexity
    /// O(n) in the size of the answer.
    fn poll(&mut self, _id: &str) -> Result<Report, BackendError> {
        Ok(Report::Working(None))
    }

    /// Posts to the job's cancel route.
    ///
    /// # Complexity
    /// O(1) requests.
    fn cancel(&mut self, _id: &str) -> Result<(), BackendError> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread::JoinHandle;
    use std::time::Duration;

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
            startup_timeout: Duration::from_millis(100),
        };
        SdServer::new(base, Supervisor::new(launch))
    }

    fn request() -> Request {
        Request {
            prompt: "a \"quoted\" prompt".into(),
            width: 512,
            height: 256,
            steps: 8,
            seed: 7,
        }
    }

    #[test]
    fn submits_the_request_the_engine_expects() {
        let (mut server, asked) = serve_once("202 Accepted", r#"{"id":"job_9"}"#);
        assert_eq!(server.submit(&request()), Ok("job_9".to_owned()));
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
            server.submit(&request()),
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
}
