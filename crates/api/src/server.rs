//! The socket in front of [`handle`](crate::routes::handle), and the client behind MCP.

use std::path::Path;
use std::sync::Arc;

use sanggar_app::studio::Studio;
use serde_json::Value;

use crate::mcp::Remote;

/// A server that is listening.
pub struct Listening {
    /// The port actually bound.
    pub port: u16,
    /// Secret for the API.
    pub token: String,
}

/// Listens on loopback and writes `access` so that local clients can find the server.
///
/// # Complexity
/// O(1) to start; each request costs what [`handle`](crate::routes::handle) costs.
pub fn listen(_studio: Arc<Studio>, _port: u16, _access: &Path) -> Result<Listening, String> {
    Err("not implemented".to_owned())
}

/// Reaches a running studio through its access file.
pub struct HttpRemote {}

impl HttpRemote {
    /// Reads the access file written by [`listen`].
    ///
    /// # Complexity
    /// O(n) in the size of the file.
    pub fn from_access(_access: &Path) -> Result<Self, String> {
        Err("not implemented".to_owned())
    }
}

impl Remote for HttpRemote {
    /// Performs one HTTP call.
    ///
    /// # Complexity
    /// O(n) in the sizes of request and answer.
    fn call(&mut self, _method: &str, _path: &str, _body: &Value) -> Result<(u16, Value), String> {
        Err("not implemented".to_owned())
    }

    /// Waits a second between polls.
    ///
    /// # Complexity
    /// O(1).
    fn pause(&mut self) {}
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::time::Duration;

    use sanggar_app::layout::Layout;
    use sanggar_engine::protocol::Report;
    use sanggar_engine::runner::{Backend, BackendError, Request};
    use sanggar_models::manifest::Manifest;
    use serde_json::json;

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
