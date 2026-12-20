//! The calls under `/api/ads`.

use std::path::PathBuf;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use sanggar_app::ads::{Ad, Error, Material, Render};
use sanggar_app::studio::Studio;
use sanggar_core::queue::JobId;
use serde_json::{Value, json};

use crate::routes::{Outgoing, parameter, refusal, reply, sent};

/// What a list shows about one project; `None` if it cannot be read.
///
/// # Complexity
/// O(s) in the size of the project.
fn summary(studio: &Studio, id: u32, name: &str) -> Option<Value> {
    let ads = studio.ads();
    let ad = ads.get(id).ok()?;
    let checked = !ad.photos.is_empty() && ad.photos.iter().all(|p| p.checked);
    let step = match (checked, ad.background) {
        (false, _) => 1,
        (true, None) => 2,
        (true, Some(_)) => 3,
    };
    Some(json!({
        "id": id,
        "name": name,
        "step": step,
        "photo": ad.photos.first().map(|p| p.id),
        "working": matches!(ads.rendering(id), Some(Render::Working(..))),
        "video": ads.video(id).is_some(),
        "at": ads.touched(id),
    }))
}

/// Answers a call below `/api/ads`; `rest` is what follows it.
///
/// # Complexity
/// That of the ad operation it names, plus O(n) in the size of the response.
pub fn route(studio: &Studio, method: &str, rest: &[&str], query: &str, body: &[u8]) -> Outgoing {
    let outcome = match (method, rest) {
        ("GET", []) => studio.ads().list().map(|ads| {
            let ads: Vec<Value> = ads
                .into_iter()
                .filter_map(|(id, name)| summary(studio, id, &name))
                .collect();
            reply(200, &json!({ "ads": ads }))
        }),
        ("POST", []) => create(studio, body),
        (_, [id, rest @ ..]) => match id.parse() {
            Ok(id) => one(studio, method, id, rest, query, body),
            Err(_) => Err(Error::Missing),
        },
        _ => return refusal(404, "no such route"),
    };
    outcome.unwrap_or_else(|error| told(error, "another ad is being made"))
}

/// An error as a response; `busy` says what is in the way.
///
/// # Complexity
/// O(n) in the length of the reason.
pub(crate) fn told(error: Error, busy: &str) -> Outgoing {
    match error {
        Error::Missing => refusal(404, "not found"),
        Error::Invalid(why) => refusal(400, &why),
        Error::Busy => refusal(409, busy),
        Error::Tool(why) => refusal(503, &why),
        Error::Storage(why) => refusal(500, &why),
    }
}

/// How a render stands, for a page.
///
/// # Complexity
/// O(n) in the length of a failure's reason.
pub(crate) fn progress(render: Option<Render>) -> Value {
    match render {
        None => json!(null),
        Some(Render::Working(done, total)) => {
            json!({ "state": "working", "done": done, "total": total })
        }
        Some(Render::Done) => json!({ "state": "done" }),
        Some(Render::Failed(why)) => json!({ "state": "failed", "error": why }),
    }
}

/// Calls that name one ad.
///
/// # Complexity
/// O(p) at most, for the p pixels of a picture it composes or encodes.
fn one(
    studio: &Studio,
    method: &str,
    id: u32,
    rest: &[&str],
    query: &str,
    body: &[u8],
) -> Result<Outgoing, Error> {
    let ads = studio.ads();
    match (method, rest) {
        ("GET", []) => describe(studio, id),
        ("PUT", []) => {
            let ad: Ad = serde_json::from_slice(body)
                .map_err(|e| Error::Invalid(format!("not an ad: {e}")))?;
            ads.save(id, &ad)?;
            describe(studio, id)
        }
        ("POST", ["photos"]) => {
            ads.add_photo(id, body)?;
            describe(studio, id)
        }
        ("GET", ["photos", photo]) => {
            let photo = photo.parse().map_err(|_| Error::Missing)?;
            Ok(file("image/png", ads.photo(id, photo)?))
        }
        ("GET", ["frame"]) => {
            let scene = scene_of(studio, &ads.get(id)?)?;
            let shot = parameter(query, "shot").and_then(|v| v.parse().ok());
            Ok(file(
                "image/png",
                ads.preview(id, &scene, shot.unwrap_or(1))?,
            ))
        }
        ("GET", ["thumb"]) => {
            let scene = scene_of(studio, &ads.get(id)?)?;
            Ok(file("image/png", ads.thumbnail(id, &scene)?))
        }
        ("POST", ["render"]) => render(studio, id, body),
        ("GET", ["video"]) => Ok(sent("video/mp4", ads.video(id).ok_or(Error::Missing)?)),
        _ => Ok(refusal(404, "no such route")),
    }
}

/// Starts a project from `{"name": ...}`.
///
/// # Complexity
/// O(n) projects.
fn create(studio: &Studio, body: &[u8]) -> Result<Outgoing, Error> {
    let value: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let name = value.get("name").and_then(Value::as_str).unwrap_or("");
    let id = studio.ads().create(name)?;
    Ok(reply(201, &json!({ "id": id })))
}

/// A project with how its video stands and what this machine can do.
///
/// # Complexity
/// O(s) in the size of the project.
fn describe(studio: &Studio, id: u32) -> Result<Outgoing, Error> {
    let ad = studio.ads().get(id)?;
    let render = progress(studio.ads().rendering(id));
    let tools = studio.tools();
    Ok(reply(
        200,
        &json!({
            "id": id,
            "ad": serde_json::to_value(ad).map_err(|e| Error::Storage(e.to_string()))?,
            "render": render,
            "video": studio.ads().video(id).is_some(),
            "tools": {
                "vision": tools.vision_path().is_some(),
                "ffmpeg": tools.ffmpeg_path().is_some(),
                "voice": tools.voice_command().is_some(),
            },
        }),
    ))
}

/// The picture of the chosen scene.
///
/// # Complexity
/// O(log n) jobs.
fn scene_of(studio: &Studio, ad: &Ad) -> Result<PathBuf, Error> {
    ad.background
        .and_then(|job| studio.image(JobId::new(job)))
        .filter(|path| path.extension().is_some_and(|e| e == "png"))
        .ok_or_else(|| Error::Invalid("choose a finished background first".into()))
}

/// Makes the video; `{"captions": [base64 PNG or null, ...]}`.
///
/// # Complexity
/// O(b) in the size of the captions, plus the checks of a render.
fn render(studio: &Studio, id: u32, body: &[u8]) -> Result<Outgoing, Error> {
    let ad = studio.ads().get(id)?;
    let value: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let captions = value
        .get("captions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|caption| match caption.as_str() {
            None => Ok(None),
            Some(text) => BASE64
                .decode(text)
                .map(Some)
                .map_err(|_| Error::Invalid("a caption is not base64".into())),
        })
        .collect::<Result<Vec<_>, _>>()?;
    let clip = ad
        .animation
        .and_then(|job| studio.image(JobId::new(job)))
        .filter(|path| path.extension().is_some_and(|e| e == "webm"));
    let material = Material {
        scene: scene_of(studio, &ad)?,
        clip,
        captions,
    };
    studio.ads().render(id, material)?;
    Ok(reply(202, &json!({})))
}

/// A file as a response.
///
/// # Complexity
/// O(1).
fn file(content_type: &'static str, body: Vec<u8>) -> Outgoing {
    Outgoing {
        status: 200,
        content_type,
        body,
        file: None,
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use sanggar_ad::raster::Picture;
    use sanggar_app::layout::Layout;
    use sanggar_app::tools::{Encoder, Tools};
    use sanggar_core::job::Request;
    use sanggar_engine::protocol::Report;
    use sanggar_engine::runner::{Backend, BackendError};
    use sanggar_media::picture;
    use sanggar_models::manifest::Manifest;

    use super::*;
    use crate::routes::{Guard, Incoming, handle};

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
        fn narrate(&self, _: &str, _: &str, _: &Path, out: &Path) -> Result<(), String> {
            std::fs::write(out, b"wav").map_err(|e| e.to_string())
        }
        fn join(&self, _: &[std::path::PathBuf], _: &Path, out: &Path) -> Result<(), String> {
            std::fs::write(out, b"mp4").map_err(|e| e.to_string())
        }
        fn resize(&self, _: &Path, _: u32, _: bool, out: &Path) -> Result<(), String> {
            std::fs::write(out, b"mp4").map_err(|e| e.to_string())
        }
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
            self.job(1)
        }

        /// A finished job of that many frames, its file written over with a real PNG.
        fn job(&self, frames: u32) -> u64 {
            let studio = self.0.as_ref().unwrap();
            let request = Request {
                prompt: "garage".into(),
                // A video made from words alone has a smaller limit than a picture.
                width: if frames > 1 { 480 } else { 704 },
                height: if frames > 1 { 832 } else { 1280 },
                steps: 8,
                seed: 1,
                init: None,
                loras: Vec::new(),
                frames,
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
    fn a_clip_is_downloaded_as_mp4_in_the_size_asked_for() {
        let bench = Bench::new("export");
        let studio = bench.0.as_ref().unwrap();
        let guard = Guard {
            port: 1,
            token: "t".into(),
        };
        let get = |url: String| {
            handle(
                studio,
                &guard,
                &Incoming {
                    method: "GET".into(),
                    url,
                    host: "127.0.0.1:1".into(),
                    authorization: "Bearer t".into(),
                    body: Vec::new(),
                },
            )
        };
        let still = bench.scene();
        let clip = bench.job(9);
        let made = get(format!("/api/jobs/{clip}/export?size=1080"));
        assert_eq!((made.status, made.content_type), (200, "video/mp4"));
        assert_eq!(get(format!("/api/jobs/{clip}/export?size=99")).status, 400);
        assert_eq!(get(format!("/api/jobs/{clip}/export")).status, 400);
        assert_eq!(
            get(format!("/api/jobs/{still}/export?size=720")).status,
            409
        );
    }

    #[test]
    fn the_list_says_where_each_ad_stands() {
        let bench = Bench::new("summary");
        bench.call("POST", "", &json!({"name": "oli"}));
        let mut ad = bench.call("GET", "", &json!(null)).1["ads"][0].clone();
        // When it was last worked on is the time of its own file: just now.
        let at = ad.as_object_mut().unwrap().remove("at").unwrap();
        assert!(at.as_u64().unwrap() > 1_000_000_000);
        assert_eq!(
            ad,
            json!({"id": 1, "name": "oli", "step": 1, "photo": null,
                   "working": false, "video": false})
        );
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
        assert_eq!((video.status, video.content_type), (200, "video/mp4"));
        assert_eq!(std::fs::read(video.file.unwrap()).unwrap(), b"mp4");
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
