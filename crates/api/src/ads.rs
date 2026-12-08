//! The calls under `/api/ads`.

use sanggar_app::studio::Studio;

use crate::routes::{Outgoing, refusal};

/// Answers a call below `/api/ads`; `rest` is what follows it.
///
/// # Complexity
/// That of the ad operation it names, plus O(n) in the size of the response.
pub fn route(studio: &Studio, method: &str, rest: &[&str], query: &str, body: &[u8]) -> Outgoing {
    let _ = (studio, method, rest, query, body);
    refusal(404, "no such route")
}

#[cfg(test)]
mod tests {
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
    use sanggar_media::picture;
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

    struct Sink(PathBuf);

    impl Encoder for Sink {
        fn frame(&mut self, _: &[u8]) -> Result<(), String> {
            Ok(())
        }
        fn finish(self: Box<Self>) -> Result<(), String> {
            std::fs::write(&self.0, b"mp4").map_err(|e| e.to_string())
        }
    }

    fn small() -> Vec<u8> {
        picture::encode(9, 16, &[90, 90, 90, 255].repeat(9 * 16)).unwrap()
    }

    impl Tools for Fake {
        fn cut(&self, _: &Path, out: &Path) -> Result<(), String> {
            std::fs::write(out, small()).map_err(|e| e.to_string())
        }
        fn clip(&self, _: &Path, _: (u32, u32)) -> Result<Vec<Picture>, String> {
            Ok(Vec::new())
        }
        fn encoder(
            &self,
            _: (u32, u32),
            _: u32,
            _: &Path,
            out: &Path,
        ) -> Result<Box<dyn Encoder>, String> {
            Ok(Box::new(Sink(out.to_path_buf())))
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
            let dir =
                std::env::temp_dir().join(format!("sanggar-api-ads-{name}-{}", std::process::id()));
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

        fn raw(&self, method: &str, path: &str, body: &[u8]) -> Outgoing {
            let (path, query) = path.split_once('?').unwrap_or((path, ""));
            let rest: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
            route(self.0.as_ref().unwrap(), method, &rest, query, body)
        }

        fn call(&self, method: &str, path: &str, body: &Value) -> (u16, Value) {
            let answer = self.raw(method, path, body.to_string().as_bytes());
            (
                answer.status,
                serde_json::from_slice(&answer.body).unwrap_or(Value::Null),
            )
        }

        /// A finished picture job whose file is a real PNG.
        fn scene(&self) -> u64 {
            let studio = self.0.as_ref().unwrap();
            let request = Request {
                prompt: "garage".into(),
                width: 704,
                height: 1280,
                steps: 8,
                seed: 1,
                init: None,
                loras: Vec::new(),
                frames: 1,
            };
            let id = studio.submit(&request).unwrap();
            let start = Instant::now();
            while !studio.job(id).unwrap().unwrap().state.is_terminal() {
                assert!(start.elapsed() < Duration::from_secs(5));
                std::thread::sleep(Duration::from_millis(5));
            }
            std::fs::write(studio.image(id).unwrap(), small()).unwrap();
            JobId::get(id)
        }
    }

    #[test]
    fn an_ad_goes_from_photo_to_video() {
        let bench = Bench::new("whole");
        let (status, made) = bench.call("POST", "", &json!({"name": "oli"}));
        assert_eq!((status, &made["id"]), (201, &json!(1)));
        assert_eq!(
            bench.call("GET", "", &json!(null)).1["ads"][0]["name"],
            "oli"
        );

        let uploaded = bench.raw("POST", "1/photos", b"\x89PNG photo");
        assert_eq!(uploaded.status, 200);
        let shown = bench.raw("GET", "1/photos/1", b"");
        assert_eq!((shown.status, shown.content_type), (200, "image/png"));

        let mut ad = bench.call("GET", "1", &json!(null)).1["ad"].clone();
        ad["photos"][0]["checked"] = json!(true);
        ad["background"] = json!(bench.scene());
        assert_eq!(bench.call("PUT", "1", &ad).0, 200);

        let frame = bench.raw("GET", "1/frame?shot=1", b"");
        assert_eq!((frame.status, frame.content_type), (200, "image/png"));
        assert_eq!(bench.raw("GET", "1/video", b"").status, 404);

        let captions = json!({"captions": [null, null]});
        assert_eq!(bench.call("POST", "1/render", &captions).0, 202);
        let start = Instant::now();
        while bench.call("GET", "1", &json!(null)).1["render"]["state"] != "done" {
            assert!(start.elapsed() < Duration::from_secs(60));
            std::thread::sleep(Duration::from_millis(20));
        }
        let video = bench.raw("GET", "1/video", b"");
        assert_eq!(
            (video.status, video.content_type, video.body.as_slice()),
            (200, "video/mp4", &b"mp4"[..])
        );
    }

    #[test]
    fn mistakes_are_told_apart() {
        let bench = Bench::new("errors");
        assert_eq!(bench.call("GET", "7", &json!(null)).0, 404);
        assert_eq!(bench.call("POST", "", &json!({"name": " "})).0, 400);
        bench.call("POST", "", &json!({"name": "oli"}));
        assert_eq!(bench.raw("POST", "1/photos", b"text").status, 400);
        assert_eq!(bench.raw("PUT", "1", b"not json").status, 400);
        assert_eq!(bench.call("POST", "1/render", &json!({})).0, 400);
        assert_eq!(bench.raw("GET", "1/frame?shot=0", b"").status, 400);
        assert_eq!(bench.raw("DELETE", "1", b"").status, 404);
    }
}
