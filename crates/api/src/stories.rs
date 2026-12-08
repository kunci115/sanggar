//! Routes of films told in scenes. Pictures and clips are queued as ordinary jobs, so they
//! are made even if the page is closed.

use sanggar_app::studio::Studio;

use crate::routes::{Outgoing, refusal};

/// Answers a request under `/api/stories`.
///
/// # Complexity
/// O(s log s) in the size of the project, plus the response.
pub fn route(_studio: &Studio, _method: &str, _rest: &[&str], _body: &[u8]) -> Outgoing {
    refusal(404, "no such route")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use sanggar_ad::raster::Picture;
    use sanggar_app::layout::Layout;
    use sanggar_app::tools::{Encoder, Tools};
    use sanggar_core::job::Request;
    use sanggar_core::queue::JobId;
    use sanggar_engine::protocol::Report;
    use sanggar_engine::runner::{Backend, BackendError};
    use sanggar_models::manifest::Manifest;
    use serde_json::{Value, json};

    use super::*;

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
            Ok(Report::Completed(vec![
                b"\x89PNG\r\n\x1a\n\0\0\0\0IHDR\0\0\0\0\0\0\0\0IEND\0\0\0\0".to_vec(),
            ]))
        }
        fn cancel(&mut self, _: &str) -> Result<(), BackendError> {
            Ok(())
        }
    }

    struct Fake;

    impl Tools for Fake {
        fn cut(&self, _: &Path, _: &Path) -> Result<(), String> {
            Err("not here".into())
        }
        fn clip(&self, _: &Path, _: (u32, u32)) -> Result<Vec<Picture>, String> {
            Err("not here".into())
        }
        fn encoder(
            &self,
            _: (u32, u32),
            _: u32,
            _: &Path,
            _: &Path,
        ) -> Result<Box<dyn Encoder>, String> {
            Err("not here".into())
        }
        fn resize(&self, _: &Path, _: u32, _: bool, _: &Path) -> Result<(), String> {
            Err("not here".into())
        }
        fn narrate(&self, _: &str, _: &str, _: &Path, out: &Path) -> Result<(), String> {
            std::fs::write(out, b"wav").map_err(|e| e.to_string())
        }
        fn join(&self, _: &[PathBuf], _: &Path, out: &Path) -> Result<(), String> {
            std::fs::write(out, b"film").map_err(|e| e.to_string())
        }
    }

    struct Bench(Option<Studio>, PathBuf);

    impl Drop for Bench {
        fn drop(&mut self) {
            self.0 = None;
            let _ = std::fs::remove_dir_all(&self.1);
        }
    }

    impl Bench {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("sanggar-api-story-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let manifest = Manifest {
                id: "m".into(),
                folder: None,
                name: "M".into(),
                files: Vec::new(),
            };
            let mut studio = Studio::start(
                Layout::new(&dir),
                manifest,
                Instantly,
                Duration::from_millis(2),
            )
            .unwrap();
            studio.use_ads(Arc::new(Fake), (36, 64), (18, 32));
            Self(Some(studio), dir)
        }

        fn raw(&self, method: &str, path: &str, body: &Value) -> Outgoing {
            let rest: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
            let body = body.to_string();
            route(self.0.as_ref().unwrap(), method, &rest, body.as_bytes())
        }

        fn call(&self, method: &str, path: &str, body: &Value) -> (u16, Value) {
            let out = self.raw(method, path, body);
            let value = serde_json::from_slice(&out.body).unwrap_or(Value::Null);
            (out.status, value)
        }

        /// Waits until every job the project names is done, and returns the project.
        fn settled(&self) -> Value {
            let start = Instant::now();
            loop {
                let found = self.call("GET", "1", &json!(null)).1;
                let jobs = found["jobs"].as_object().unwrap();
                if jobs.values().all(|j| j["state"] == "done") {
                    return found["story"].clone();
                }
                assert!(start.elapsed() < Duration::from_secs(10));
                std::thread::sleep(Duration::from_millis(5));
            }
        }

        fn prompt(&self, job: &Value) -> Request {
            let id = JobId::new(job.as_u64().unwrap());
            let found = self.0.as_ref().unwrap().job(id).unwrap();
            found.unwrap().request
        }

        fn started(&self) {
            assert_eq!(self.call("POST", "", &json!({"name": "ride"})).0, 201);
            let story = json!({"name": "ride", "look": "film", "tall": true, "always": "handlebars",
                "scenes": [{"text": "a bridge", "moves": "riding under it"}, {"text": "a bus", "change": 88}]});
            assert_eq!(self.call("PUT", "1", &story).0, 200);
        }
    }

    #[test]
    fn a_film_goes_from_words_to_video() {
        let bench = Bench::new("whole");
        bench.started();
        // Nothing can be drawn from an anchor that does not exist yet.
        assert_eq!(bench.call("POST", "1/stills", &json!({})).0, 409);
        assert_eq!(bench.call("POST", "1/anchor", &json!({})).0, 202);
        let story = bench.settled();
        let anchor = bench.prompt(&story["anchor"]);
        assert!(
            anchor.prompt.ends_with("handlebars. a bridge."),
            "{}",
            anchor.prompt
        );
        assert_eq!((anchor.width, anchor.height), (480, 832));

        assert_eq!(bench.call("POST", "1/stills", &json!({})).0, 202);
        let story = bench.settled();
        assert_eq!(story["scenes"][0]["still"], story["anchor"]);
        let second = bench.prompt(&story["scenes"][1]["still"]);
        assert_eq!(
            second.init.map(|i| i.strength),
            Some(88),
            "later scenes start from the anchor"
        );

        assert_eq!(bench.call("POST", "1/render", &json!({})).0, 409);
        assert_eq!(bench.call("POST", "1/clips", &json!({})).0, 202);
        let story = bench.settled();
        let clip = bench.prompt(&story["scenes"][0]["clip"]);
        assert_eq!(clip.frames, 49);
        assert!(clip.prompt.contains("riding under it"), "{}", clip.prompt);
        assert!(clip.prompt.contains("Buildings, roads"), "{}", clip.prompt);

        assert_eq!(bench.call("POST", "1/render", &json!({})).0, 202);
        let start = Instant::now();
        while bench.call("GET", "1", &json!(null)).1["render"]["state"] != "done" {
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(5));
        }
        let video = bench.raw("GET", "1/video", &json!(null));
        assert_eq!((video.status, video.content_type), (200, "video/mp4"));
        assert_eq!(
            bench.call("GET", "", &json!(null)).1["stories"][0]["video"],
            true
        );
    }

    #[test]
    fn asking_again_queues_only_what_is_missing_or_asked_to_be_redone() {
        let bench = Bench::new("again");
        bench.started();
        bench.call("POST", "1/anchor", &json!({}));
        bench.settled();
        bench.call("POST", "1/stills", &json!({}));
        let first = bench.settled();
        bench.call("POST", "1/stills", &json!({}));
        assert_eq!(bench.settled(), first);
        assert_eq!(bench.call("POST", "1/stills", &json!({"redo": 1})).0, 202);
        let redone = bench.settled();
        assert_ne!(redone["scenes"][1]["still"], first["scenes"][1]["still"]);
        assert_eq!(redone["scenes"][0], first["scenes"][0]);
        assert_eq!(bench.call("POST", "1/stills", &json!({"redo": 7})).0, 404);
    }

    #[test]
    fn unknown_things_are_missing_or_refused() {
        let bench = Bench::new("unknown");
        assert_eq!(bench.call("GET", "9", &json!(null)).0, 404);
        assert_eq!(bench.call("GET", "x", &json!(null)).0, 404);
        assert_eq!(bench.call("POST", "", &json!({})).0, 400);
        bench.started();
        assert_eq!(
            bench
                .call("PUT", "1", &json!({"name": "a", "look": "oil"}))
                .0,
            400
        );
        assert_eq!(bench.call("GET", "1/video", &json!(null)).0, 404);
        assert_eq!(bench.call("POST", "1/stop", &json!({})).0, 200);
    }
}
