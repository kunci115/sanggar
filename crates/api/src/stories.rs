//! Routes of films told in scenes. Pictures and clips are queued as ordinary jobs, so they
//! are made even if the page is closed.

use std::collections::BTreeMap;
use std::path::PathBuf;

use sanggar_app::ads::{Error, Render};
use sanggar_app::elevenclip::Clip;
use sanggar_app::stories::{Moving, Online, Scene, Story};
use sanggar_app::studio::Studio;
use sanggar_core::job::{Init, Request, State};
use sanggar_core::queue::JobId;
use sanggar_core::realism::grounded;
use sanggar_core::story::{motion_prompt, picture_prompt};
use serde_json::{Value, json};

use crate::ads::{progress, told};
use crate::routes::{Outgoing, parameter, refusal, reply, sent};

/// How far a scene leaves the first picture when nothing is said, in percent.
const USUAL_CHANGE: u8 = 88;

/// The variable that holds the key of the online clip service.
const ONLINE_KEY: &str = "ELEVENLABS_API_KEY";

/// How far the first picture leaves a picture the person gave: enough to take on the look, not
/// so much that the subject and the layout are lost.
const REFERENCE_CHANGE: u8 = 72;

/// Answers a request under `/api/stories`.
///
/// # Complexity
/// O(s log s) in the size of the project, plus the response.
pub fn route(studio: &Studio, method: &str, rest: &[&str], query: &str, body: &[u8]) -> Outgoing {
    let outcome = match (method, rest) {
        ("GET", []) => list(studio),
        ("POST", []) => create(studio, body),
        ("POST", ["direct"]) => direct(studio, body),
        (_, [id, rest @ ..]) => match id.parse() {
            Ok(id) => one(studio, method, id, rest, query, body),
            Err(_) => Err(Error::Missing),
        },
        _ => return refusal(404, "no such route"),
    };
    outcome.unwrap_or_else(|error| told(error, "another film is being made"))
}

/// Has the agent draft the scenes of a film about the topic asked.
///
/// # Complexity
/// O(n) in the sizes involved; the model dominates.
fn direct(studio: &Studio, body: &[u8]) -> Result<Outgoing, Error> {
    let asked: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let topic = asked
        .get("topic")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::Invalid("`topic` must be a string".to_owned()))?;
    let draft = studio.stories().direct(topic)?;
    Ok(reply(200, &json!(draft)))
}

/// Answers a request about one film.
///
/// # Complexity
/// O(s log n) for s scenes among n jobs; a download takes as long as its encoding.
fn one(
    studio: &Studio,
    method: &str,
    id: u32,
    rest: &[&str],
    query: &str,
    body: &[u8],
) -> Result<Outgoing, Error> {
    let stories = studio.stories();
    let asked: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let redo = asked
        .get("redo")
        .and_then(Value::as_u64)
        .map(|n| n as usize);
    match (method, rest) {
        ("GET", []) => describe(studio, id),
        ("PUT", []) => {
            let story: Story = serde_json::from_slice(body)
                .map_err(|e| Error::Invalid(format!("not a film: {e}")))?;
            stories.save(id, &story)?;
            describe(studio, id)
        }
        ("POST", ["reference"]) => {
            stories.set_reference(id, body)?;
            Ok(reply(200, &json!({ "reference": !body.is_empty() })))
        }
        ("POST", ["anchor"]) => anchor(studio, id),
        ("POST", ["stills"]) => stills(studio, id, redo),
        ("POST", ["clips"]) => clips(studio, id, redo),
        ("POST", ["stop"]) => {
            let story = stories.get(id)?;
            for job in jobs_of(&story) {
                // One that has already ended cannot be stopped, which is fine.
                let _ = studio.cancel(JobId::new(job));
            }
            describe(studio, id)
        }
        ("POST", ["render"]) => {
            let story = stories.get(id)?;
            let made: Option<Vec<PathBuf>> = story
                .scenes
                .iter()
                .map(|scene| {
                    stories
                        .moved_file(id, scene)
                        .or_else(|| ready(studio, scene.clip))
                })
                .collect();
            match made.filter(|clips| !clips.is_empty()) {
                Some(clips) => {
                    stories.render(id, clips)?;
                    Ok(reply(202, &json!({})))
                }
                None => Ok(refusal(409, "every scene needs its clip first")),
            }
        }
        ("GET", ["check"]) => Ok(match stories.check(id) {
            Ok(report) => reply(200, &json!(report)),
            Err(why) => refusal(409, &why),
        }),
        ("GET", ["sheet"]) => Ok(match stories.sheet(id) {
            Ok(path) => sent("image/png", path),
            Err(why) => refusal(409, &why),
        }),
        ("GET", ["moved", number]) => {
            let story = stories.get(id)?;
            let scene = number
                .parse::<usize>()
                .ok()
                .and_then(|n| story.scenes.get(n))
                .ok_or(Error::Missing)?;
            let path = stories.moved_file(id, scene).ok_or(Error::Missing)?;
            Ok(sent("video/mp4", path))
        }
        ("GET", ["video"]) => Ok(sent("video/mp4", stories.video(id).ok_or(Error::Missing)?)),
        ("GET", ["export"]) => {
            let size = parameter(query, "size").and_then(|v| v.parse().ok());
            let smooth = parameter(query, "smooth") == Some("1");
            Ok(match studio.export_story(id, size.unwrap_or(0), smooth) {
                Ok(path) => sent("video/mp4", path),
                Err(error) => refusal(409, &format!("{error:?}")),
            })
        }
        _ => Ok(refusal(404, "no such route")),
    }
}

/// Every film with how far it is, and what is being made for it now.
///
/// # Complexity
/// O(n s log m) for n films of s scenes among m jobs.
fn list(studio: &Studio) -> Result<Outgoing, Error> {
    let stories = studio.stories();
    let found: Vec<Value> = stories
        .list()?
        .into_iter()
        .filter_map(|(id, name)| {
            let story = stories.get(id).ok()?;
            let Headway {
                drawn,
                moved,
                making,
            } = headway(studio, id, &story);
            Some(json!({
                "id": id,
                "name": name,
                "scenes": story.scenes.len(),
                "drawn": drawn,
                "moved": moved,
                "making": making,
                "picture": story.anchor,
                "video": stories.video(id).is_some(),
                "at": stories.touched(id),
            }))
        })
        .collect();
    Ok(reply(200, &json!({ "stories": found })))
}

/// How far a film has come.
struct Headway {
    /// Scenes whose picture is made, not merely asked for.
    drawn: usize,
    /// Scenes whose clip is made, in the queue or outside it.
    moved: usize,
    /// What is being made for it right now.
    making: Option<&'static str>,
}

/// Counts what is made of film `id` and says what is still being made.
///
/// # Complexity
/// O(s log m) for s scenes among m jobs.
fn headway(studio: &Studio, id: u32, story: &Story) -> Headway {
    let stories = studio.stories();
    let state = |job: Option<u64>| {
        job.and_then(|number| studio.job(JobId::new(number)).ok().flatten())
            .map(|job| job.state)
    };
    let live = |state: Option<State>| state.is_some_and(|state| !state.is_terminal());
    let mut found = Headway {
        drawn: 0,
        moved: 0,
        making: None,
    };
    let mut pictures = live(state(story.anchor));
    let mut clips = stories
        .moving(id)
        .values()
        .any(|how| *how == Moving::Working);
    for (number, scene) in story.scenes.iter().enumerate() {
        // The first scene is drawn from nothing: its picture is the one the others start from.
        let own = if number == 0 {
            scene.still.or(story.anchor)
        } else {
            scene.still
        };
        let (still, clip) = (state(own), state(scene.clip));
        found.drawn += usize::from(still == Some(State::Done));
        found.moved +=
            usize::from(clip == Some(State::Done) || stories.moved_file(id, scene).is_some());
        pictures |= live(still);
        clips |= live(clip);
    }
    let film = matches!(stories.rendering(id), Some(Render::Working(..)));
    found.making = making(film, clips, pictures);
    found
}

/// What is being made, the latest stage first: a film is joined from clips, which move
/// pictures.
///
/// # Complexity
/// O(1).
fn making(film: bool, clips: bool, pictures: bool) -> Option<&'static str> {
    [(film, "film"), (clips, "clips"), (pictures, "pictures")]
        .into_iter()
        .find_map(|(now, what)| now.then_some(what))
}

/// A new film.
///
/// # Complexity
/// O(n) films.
fn create(studio: &Studio, body: &[u8]) -> Result<Outgoing, Error> {
    let asked: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let name = asked
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::Invalid("`name` must be a string".to_owned()))?;
    let id = studio.stories().create(name)?;
    Ok(reply(201, &json!({ "id": id })))
}

/// A film, the state of its jobs and of its video.
///
/// # Complexity
/// O(s log n) for s scenes among n jobs.
fn describe(studio: &Studio, id: u32) -> Result<Outgoing, Error> {
    let stories = studio.stories();
    let story = stories.get(id)?;
    let jobs: BTreeMap<String, Value> = jobs_of(&story)
        .filter_map(|number| {
            let job = studio.job(JobId::new(number)).ok().flatten()?;
            let state = match job.state {
                State::Done => "done",
                State::Cancelled => "cancelled",
                State::Failed(_) => "failed",
                State::Queued => "queued",
                _ => "working",
            };
            let step = match job.state {
                State::Sampling { step, total } => json!([step, total]),
                _ => json!(null),
            };
            Some((number.to_string(), json!({ "state": state, "step": step })))
        })
        .collect();
    let tools = studio.tools();
    // Clips made outside the queue: held still, or made online.
    let failing = stories.moving(id);
    let moved: BTreeMap<String, Value> = story
        .scenes
        .iter()
        .enumerate()
        .filter_map(|(number, scene)| {
            let state = match failing.get(&number) {
                Some(Moving::Working) => json!({ "state": "working" }),
                Some(Moving::Failed(why)) => json!({ "state": "failed", "why": why }),
                None => stories
                    .moved_file(id, scene)
                    .map(|_| json!({ "state": "done", "file": scene.moved }))?,
            };
            Some((number.to_string(), state))
        })
        .collect();
    let motion = sanggar_app::roles::Kept::load(&studio.roles_file()).motion;
    Ok(reply(
        200,
        &json!({
            "id": id,
            "moved": moved,
            "motion": motion,
            "reference": stories.reference(id).is_some(),
            "story": serde_json::to_value(story).map_err(|e| Error::Storage(e.to_string()))?,
            "jobs": jobs,
            "render": progress(stories.rendering(id)),
            "video": stories.video(id).is_some(),
            "old": stories.film_is_old(id),
            "made": stories.film_made(id),
            "tools": { "ffmpeg": tools.ffmpeg_path().is_some(), "voice": tools.voice_command().is_some() },
        }),
    ))
}

/// The numbers of every job a film names.
///
/// # Complexity
/// O(s) scenes.
fn jobs_of(story: &Story) -> impl Iterator<Item = u64> + '_ {
    let scenes = story.scenes.iter().flat_map(|s| [s.still, s.clip]);
    std::iter::once(story.anchor).chain(scenes).flatten()
}

/// Whether the job recorded must be queued again: there is none, or it came to nothing.
///
/// # Complexity
/// O(log n) jobs.
fn wanted(studio: &Studio, job: Option<u64>) -> bool {
    job.and_then(|id| studio.job(JobId::new(id)).ok().flatten())
        .is_none_or(|job| matches!(job.state, State::Cancelled | State::Failed(_)))
}

/// The file a finished job made.
///
/// # Complexity
/// O(log n) jobs.
fn ready(studio: &Studio, job: Option<u64>) -> Option<PathBuf> {
    let id = JobId::new(job?);
    let done = studio.job(id).ok().flatten()?.state == State::Done;
    studio.image(id).filter(|_| done)
}

/// Queues one job and returns its number.
///
/// # Complexity
/// O(log n + p) for a prompt of length p.
fn queue(
    studio: &Studio,
    prompt: String,
    (width, height): (u32, u32),
    frames: u32,
    init: Option<Init>,
) -> Result<u64, Error> {
    // Without a seed of its own, a picture drawn again would be the same picture.
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| i64::from(since.subsec_nanos()));
    let request = Request {
        prompt,
        width,
        height,
        steps: if frames > 1 { 4 } else { 8 },
        seed,
        init,
        loras: Vec::new(),
        frames,
    };
    let id = studio
        .submit(&request)
        .map_err(|e| Error::Invalid(format!("{e:?}")))?;
    Ok(id.get())
}

/// The size of a film's pictures: 480p, or about 720p.
///
/// # Complexity
/// O(1).
fn size(story: &Story, hd: bool) -> (u32, u32) {
    let (long, short) = if hd { (1248, 704) } else { (832, 480) };
    if story.tall {
        (short, long)
    } else {
        (long, short)
    }
}

/// Draws the picture every scene starts from; what was drawn from an older one is dropped.
///
/// # Complexity
/// O(s) in the size of the project.
fn anchor(studio: &Studio, id: u32) -> Result<Outgoing, Error> {
    let stories = studio.stories();
    let story = stories.get(id)?;
    let Some(first) = story.scenes.first() else {
        return Ok(refusal(409, "write a scene first"));
    };
    for job in jobs_of(&story) {
        let _ = studio.cancel(JobId::new(job));
    }
    let prompt = picture_prompt(&story.look, &story.always, &first.text, story.alone);
    // A picture the person gave is redrawn in the look, rather than starting from nothing.
    let init = stories.reference(id).map(|path| Init {
        image: path.display().to_string(),
        mask: None,
        strength: REFERENCE_CHANGE,
    });
    let job = queue(studio, prompt, size(&story, story.hd), 1, init)?;
    stories.record(id, |story| {
        story.anchor = Some(job);
        for scene in &mut story.scenes {
            scene.still = None;
            scene.clip = None;
        }
    })?;
    Ok(reply(202, &json!({})))
}

/// Draws the scenes that have no picture, or the one asked to be drawn again.
///
/// # Complexity
/// O(s) scenes.
fn stills(studio: &Studio, id: u32, redo: Option<usize>) -> Result<Outgoing, Error> {
    let stories = studio.stories();
    let story = stories.get(id)?;
    let Some(from) = ready(studio, story.anchor) else {
        return Ok(refusal(409, "the first picture is not ready yet"));
    };
    if redo.is_some_and(|number| number >= story.scenes.len()) {
        return Err(Error::Missing);
    }
    let mut made: Vec<(usize, u64)> = Vec::new();
    for (number, scene) in story.scenes.iter().enumerate() {
        let asked = match redo {
            Some(chosen) => chosen == number,
            None => wanted(studio, scene.still),
        };
        if !asked {
            continue;
        }
        // The first scene is the first picture itself, while its words are the ones it was
        // drawn from.
        let same = |anchor: &u64| {
            let drawn = studio.job(JobId::new(*anchor)).ok().flatten();
            let prompt = picture_prompt(&story.look, &story.always, &scene.text, story.alone);
            drawn.is_some_and(|job| job.request.prompt == prompt)
        };
        let job = match story
            .anchor
            .filter(|anchor| number == 0 && redo.is_none() && same(anchor))
        {
            Some(anchor) => anchor,
            None => queue(
                studio,
                picture_prompt(&story.look, &story.always, &scene.text, story.alone),
                size(&story, story.hd),
                1,
                Some(Init {
                    image: from.display().to_string(),
                    mask: None,
                    strength: match scene.change {
                        0 => USUAL_CHANGE,
                        asked => asked,
                    },
                }),
            )?,
        };
        made.push((number, job));
    }
    record(studio, id, made, |scene, job| {
        scene.still = Some(job);
        scene.clip = None;
    })
}

/// Sets in motion the scenes that have no clip, or the one asked to be made again.
///
/// # Complexity
/// O(s) scenes.
fn clips(studio: &Studio, id: u32, redo: Option<usize>) -> Result<Outgoing, Error> {
    let stories = studio.stories();
    let story = stories.get(id)?;
    let pictures: Option<Vec<PathBuf>> = story
        .scenes
        .iter()
        .map(|scene| ready(studio, scene.still))
        .collect();
    let Some(pictures) = pictures.filter(|found| !found.is_empty()) else {
        return Ok(refusal(409, "every scene needs its picture first"));
    };
    if redo.is_some_and(|number| number >= story.scenes.len()) {
        return Err(Error::Missing);
    }
    // Who makes pictures move is the person's choice: this Mac, an online service, or nobody.
    let motion = sanggar_app::roles::Kept::load(&studio.roles_file()).motion;
    let busy = stories.moving(id);
    let asked: Vec<(usize, &Scene, PathBuf)> = story
        .scenes
        .iter()
        .zip(pictures)
        .enumerate()
        .filter(|(number, (scene, _))| match redo {
            Some(chosen) => chosen == *number,
            None => {
                stories.moved_file(id, scene).is_none()
                    && busy.get(number) != Some(&Moving::Working)
                    && wanted(studio, scene.clip)
            }
        })
        .map(|(number, (scene, picture))| (number, scene, picture))
        .collect();
    let prompt_of = |scene: &Scene| {
        grounded(&motion_prompt(
            &story.look,
            &scene.text,
            &scene.moves,
            &story.camera,
            story.alone,
        ))
    };
    match motion.as_str() {
        "off" => {
            for (number, _, picture) in &asked {
                stories.hold(id, *number, picture)?;
            }
            Ok(reply(202, &json!({ "motion": "off" })))
        }
        "cloud" => {
            let Some(key) = std::env::var(ONLINE_KEY)
                .ok()
                .filter(|k| !k.trim().is_empty())
            else {
                return Ok(refusal(
                    409,
                    &format!("online motion needs its key in the {ONLINE_KEY} variable"),
                ));
            };
            let scenes = asked
                .iter()
                .map(|(number, scene, picture)| Online {
                    number: *number,
                    picture: picture.clone(),
                    prompt: prompt_of(scene),
                })
                .collect();
            let clip = Clip {
                aspect: if story.tall { "9:16" } else { "16:9" }.to_owned(),
                ..Clip::default()
            };
            stories.move_online(id, scenes, key.trim().to_owned(), clip);
            Ok(reply(202, &json!({ "motion": "cloud" })))
        }
        _ => {
            let mut made: Vec<(usize, u64)> = Vec::new();
            for (number, scene, picture) in asked {
                let init = Init {
                    image: picture.display().to_string(),
                    mask: None,
                    strength: 50,
                };
                let job = queue(
                    studio,
                    prompt_of(scene),
                    size(&story, story.hd),
                    49,
                    Some(init),
                )?;
                made.push((number, job));
            }
            record(studio, id, made, |scene, job| {
                scene.clip = Some(job);
                scene.moved = None;
            })
        }
    }
}

/// Writes the new job numbers into the project.
///
/// # Complexity
/// O(s) scenes.
fn record(
    studio: &Studio,
    id: u32,
    made: Vec<(usize, u64)>,
    set: impl Fn(&mut Scene, u64),
) -> Result<Outgoing, Error> {
    studio.stories().record(id, |story| {
        for (number, job) in made {
            if let Some(scene) = story.scenes.get_mut(number) {
                set(scene, job);
            }
        }
    })?;
    Ok(reply(202, &json!({})))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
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

    /// Keeps every job working until the gate is opened, then finishes it at once.
    struct Held(Arc<AtomicBool>);

    impl Backend for Held {
        fn ensure_running(&mut self) -> Result<(), BackendError> {
            Instantly.ensure_running()
        }
        fn restart(&mut self) -> Result<(), BackendError> {
            Ok(())
        }
        fn submit(&mut self, request: &Request, hd: bool) -> Result<String, BackendError> {
            Instantly.submit(request, hd)
        }
        fn poll(&mut self, id: &str) -> Result<Report, BackendError> {
            if self.0.load(Ordering::SeqCst) {
                Instantly.poll(id)
            } else {
                Ok(Report::Working(None))
            }
        }
        fn cancel(&mut self, _: &str) -> Result<(), BackendError> {
            Ok(())
        }
    }

    struct Fake;

    impl Tools for Fake {
        fn fit_clip(&self, _: &Path, _: bool, out: &Path) -> Result<(), String> {
            std::fs::write(out, b"clip").map_err(|e| e.to_string())
        }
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
            Self::with(name, Instantly)
        }

        fn with(name: &str, backend: impl Backend + Send + 'static) -> Self {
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
                backend,
                Duration::from_millis(2),
            )
            .unwrap();
            studio.use_ads(Arc::new(Fake), (36, 64), (18, 32));
            Self(Some(studio), dir)
        }

        fn raw(&self, method: &str, path: &str, body: &Value) -> Outgoing {
            let rest: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
            let body = body.to_string();
            route(self.0.as_ref().unwrap(), method, &rest, "", body.as_bytes())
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
    fn the_list_says_when_each_film_was_last_worked_on() {
        let bench = Bench::new("touched");
        bench.started();
        let at = |bench: &Bench| bench.call("GET", "", &json!(null)).1["stories"][0]["at"].clone();
        let words = at(&bench).as_u64().unwrap();
        assert!(
            words > 1_000_000_000,
            "the words of a new film were written just now"
        );

        // A film made later than the words is when it was last worked on.
        let later = std::time::UNIX_EPOCH + std::time::Duration::from_secs(words + 5_000);
        let film = bench.1.join("stories/1/film.mp4");
        std::fs::File::create(&film)
            .unwrap()
            .set_modified(later)
            .unwrap();
        assert_eq!(at(&bench), json!(words + 5_000));
    }

    #[test]
    fn a_film_is_old_once_the_project_changed_after_it_was_made() {
        let bench = Bench::new("old");
        bench.started();
        let old = |bench: &Bench| bench.call("GET", "1", &json!(null)).1["old"].clone();
        assert_eq!(
            old(&bench),
            json!(false),
            "no film yet, so nothing is out of date"
        );

        let at = |seconds: u64| std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
        let (words, film) = (
            bench.1.join("stories/1/story.json"),
            bench.1.join("stories/1/film.mp4"),
        );
        let kept = |path: &std::path::Path, seconds: u64| {
            let file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .unwrap();
            file.set_modified(at(seconds)).unwrap();
        };
        kept(&words, 1_000_000_000);
        kept(&film, 1_000_000_100);
        assert_eq!(old(&bench), json!(false), "made after the last change");

        // A scene redone afterwards: the words of the project are newer than the film.
        kept(&words, 1_000_000_200);
        assert_eq!(old(&bench), json!(true));
        assert_eq!(
            bench.call("GET", "", &json!(null)).1["stories"][0]["video"],
            json!(true)
        );
    }

    #[test]
    fn the_stage_in_the_making_is_the_latest_one() {
        assert_eq!(making(true, true, true), Some("film"));
        assert_eq!(making(false, true, true), Some("clips"));
        assert_eq!(making(false, false, true), Some("pictures"));
        assert_eq!(making(false, false, false), None);
    }

    #[test]
    fn the_list_counts_only_what_is_made_and_says_what_is_being_made() {
        let gate = Arc::new(AtomicBool::new(false));
        let bench = Bench::with("headway", Held(gate.clone()));
        bench.started();
        let film = || bench.call("GET", "", &json!(null)).1["stories"][0].clone();
        let seen = |film: &Value| {
            (
                film["drawn"].as_u64().unwrap(),
                film["moved"].as_u64().unwrap(),
                film["making"].clone(),
            )
        };
        assert_eq!(seen(&film()), (0, 0, json!(null)), "nothing asked for yet");

        // Asked for is not made: a person watching the list must not be told it is done.
        assert_eq!(bench.call("POST", "1/anchor", &json!({})).0, 202);
        assert_eq!(seen(&film()), (0, 0, json!("pictures")));
        gate.store(true, Ordering::SeqCst);
        bench.settled();
        assert_eq!(seen(&film()), (1, 0, json!(null)));

        gate.store(false, Ordering::SeqCst);
        assert_eq!(bench.call("POST", "1/stills", &json!({})).0, 202);
        assert_eq!(seen(&film()), (1, 0, json!("pictures")));
        gate.store(true, Ordering::SeqCst);
        bench.settled();
        assert_eq!(seen(&film()), (2, 0, json!(null)));

        gate.store(false, Ordering::SeqCst);
        assert_eq!(bench.call("POST", "1/clips", &json!({})).0, 202);
        assert_eq!(seen(&film()), (2, 0, json!("clips")));
        gate.store(true, Ordering::SeqCst);
        bench.settled();
        assert_eq!(seen(&film()), (2, 2, json!(null)));
    }

    #[test]
    fn scenes_leave_the_first_picture_far_enough_to_follow_their_own_words() {
        // At 80 a later scene came out as a copy of the first; at 90 it followed its text and
        // kept the same characters.
        assert!((85..=92).contains(&USUAL_CHANGE), "{USUAL_CHANGE}");
    }

    #[test]
    fn a_given_picture_keeps_more_of_itself_than_a_later_scene_keeps_of_the_first() {
        assert!((..USUAL_CHANGE).contains(&REFERENCE_CHANGE));
        assert!((60..=80).contains(&REFERENCE_CHANGE), "{REFERENCE_CHANGE}");
    }

    #[test]
    fn a_starting_picture_must_be_a_picture() {
        let bench = Bench::new("reference");
        bench.started();
        assert_eq!(bench.call("POST", "1/reference", &json!("text")).0, 400);
    }

    #[test]
    fn a_film_that_is_not_made_cannot_be_checked_or_sheeted() {
        let bench = Bench::new("unchecked");
        bench.started();
        assert_eq!(bench.call("GET", "1/check", &json!(null)).0, 409);
        assert_eq!(bench.call("GET", "1/sheet", &json!(null)).0, 409);
    }

    #[test]
    fn with_motion_off_scenes_are_held_still_and_the_film_is_still_made() {
        let bench = Bench::new("still");
        bench.started();
        assert_eq!(bench.call("POST", "1/anchor", &json!({})).0, 202);
        bench.settled();
        assert_eq!(bench.call("POST", "1/stills", &json!({})).0, 202);
        bench.settled();
        let roles = bench.0.as_ref().unwrap().roles_file();
        std::fs::write(roles, r#"{"motion":"off"}"#).unwrap();
        let (status, said) = bench.call("POST", "1/clips", &json!({}));
        assert_eq!((status, said["motion"].clone()), (202, json!("off")));
        let found = bench.call("GET", "1", &json!(null)).1;
        assert_eq!(found["motion"], "off");
        assert_eq!(
            found["story"]["scenes"][0]["clip"],
            json!(null),
            "no job moved it"
        );
        assert_eq!(found["moved"]["0"]["state"], "done");
        assert_eq!(found["moved"]["1"]["state"], "done");
        let clip = bench.raw("GET", "1/moved/1", &json!(null));
        assert_eq!((clip.status, clip.content_type), (200, "video/mp4"));
        assert_eq!(
            bench.call("POST", "1/render", &json!({})).0,
            202,
            "stills are enough"
        );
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
    fn a_rewritten_first_scene_is_not_given_the_old_picture() {
        let bench = Bench::new("rewrite");
        bench.started();
        bench.call("POST", "1/anchor", &json!({}));
        let story = bench.settled();
        let mut asked = story.clone();
        asked["scenes"][0]["text"] = json!("a harbour");
        assert_eq!(bench.call("PUT", "1", &asked).0, 200);
        bench.call("POST", "1/stills", &json!({}));
        let made = bench.settled();
        assert_ne!(made["scenes"][0]["still"], made["anchor"]);
        assert!(
            bench
                .prompt(&made["scenes"][0]["still"])
                .prompt
                .contains("a harbour")
        );
    }

    #[test]
    fn unknown_things_are_missing_or_refused() {
        let bench = Bench::new("unknown");
        assert_eq!(bench.call("GET", "9", &json!(null)).0, 404);
        assert_eq!(bench.call("GET", "x", &json!(null)).0, 404);
        assert_eq!(bench.call("POST", "", &json!({})).0, 400);
        assert_eq!(bench.call("POST", "direct", &json!({})).0, 400, "no topic");
        assert_eq!(
            bench.call("POST", "direct", &json!({"topic": "x"})).0,
            400,
            "too short"
        );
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
