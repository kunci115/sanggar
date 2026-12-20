//! Explainer videos: projects kept as files, drawn from code on their own thread.

use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use sanggar_ad::music::{RATE, beat};
use sanggar_core::explain::{EARLY, Piece, SCENES, estimate_times, frame, length, needs};
use sanggar_media::file::write_atomically;
use sanggar_media::wav;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

mod modular;

use crate::ads::{Error, Render, SPEAKERS, STYLES, manner};
use crate::director::{
    APPRAISE_TASK, ASSEMBLY_REVIEW_TASK, Draft, PART_PICTURE_TASK, PARTS_TASK, PLAN_TASK,
    REVIEW_TASK, SCULPT_REVIEW_TASK, SCULPT_TASK, Shot, Verdict, appraisal_in, appraisal_schema,
    code_in, instructions, instructions_open, plan_schema, read, read_open, schema, schema_open,
    sculpt_schema,
};
use crate::entities::{Entity, Policy, Wanted, tokens};
use crate::paint::{Ruler, over, over_png, pixels, png};
use crate::recipes;
use crate::recipes::{Library, NEW_PER_DRAFT, Recipes, is_built, name_for};
use crate::tools::{Encoder, Tools, VOICE_DELAY, read_marks, read_times};

/// A name part that no other call in this process, or another process, shares: for the files
/// a build leaves in the temporary folder while it works.
///
/// # Complexity
/// O(1).
fn unique() -> String {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    format!(
        "{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    )
}

/// Frames in a second of film.
const FPS: u32 = 30;

/// A project.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Explainer {
    /// Name shown in the list.
    pub name: String,
    /// `weight` or `number`.
    #[serde(default)]
    pub template: String,
    /// The language chosen on the page, kept so it can be shown again.
    #[serde(default)]
    pub language: String,
    /// What is said, one line for each beat.
    #[serde(default)]
    pub lines: Vec<String>,
    /// The words inside the picture.
    #[serde(default)]
    pub labels: Vec<String>,
    /// Whether the lines are spoken.
    #[serde(default)]
    pub voice: bool,
    /// How they are spoken; empty means friendly.
    #[serde(default)]
    pub tone: String,
    /// `woman` or `man`; empty leaves it to the tone.
    #[serde(default)]
    pub speaker: String,
    /// For `stage`, a few words over each line's scene.
    #[serde(default)]
    pub signs: Vec<String>,
    /// For `stage` lines whose label is `compose`, what is seen; by line.
    #[serde(default)]
    pub shots: Vec<Shot>,
    /// Things built from shapes that the shots use, by name; kept with the film so it can be
    /// drawn again whatever happens to the library.
    #[serde(default)]
    pub recipes: Recipes,
    /// Whether a beat plays under it.
    #[serde(default)]
    pub music: bool,
    /// 1080 wide rather than 720.
    #[serde(default)]
    pub hd: bool,
    /// Words set as an animated card after the last scene; empty for none.
    #[serde(default)]
    pub card: String,
    /// For `stage`, what the picture engine paints behind every scene (a place described in
    /// words); empty keeps the built place.
    #[serde(default)]
    pub backdrop: String,
}

/// The most characters an end card carries.
pub const MOST_CARD: usize = 80;

/// How many times a capable agent reviews its own draft.
const REVIEWS: usize = 2;

/// How many pictures a video turn is cut into for a scan.
const SCAN_FRAMES: usize = 60;

/// The most drawings of one object when the agent looks at what was made from each.
const MOST_REDRAWS: usize = 3;

/// The most characters a backdrop description carries.
pub const MOST_BACKDROP: usize = 200;

/// The most bytes of a picture to be made into a shape.
pub const MOST_PICTURE: usize = 8 * 1024 * 1024;

/// The explainers under one folder.
pub struct Explainers {
    root: PathBuf,
    tools: Arc<dyn Tools>,
    size: (u32, u32),
    writing: Mutex<()>,
    /// Held while a still is rendered, so only one 3D program runs for stills at a time.
    posing: Mutex<()>,
    /// Held while the agent writes, so only one model is loaded for it.
    thinking: Mutex<()>,
    /// What the agent has done so far on the draft being written, for the person waiting.
    steps: Mutex<Steps>,
    /// Draws a picture of what the words say and gives its file; absent where no picture
    /// engine is wired in.
    drawer: Option<Drawer>,
    board: Arc<Mutex<BTreeMap<u32, Render>>>,
}

/// The steps of the draft being written (or of the last one): when it began, whether it is
/// still going, and each step with the second it began at.
#[derive(Debug, Default)]
struct Steps {
    began: Option<std::time::Instant>,
    working: bool,
    done: Vec<(u64, String)>,
}

/// Draws a picture from words, waiting for the picture engine, and gives the file.
pub type Drawer = Arc<dyn Fn(&str) -> Result<PathBuf, String> + Send + Sync>;

impl Explainers {
    /// The same explainers, with pictures to be had from `drawer`.
    ///
    /// # Complexity
    /// O(1).
    #[must_use]
    pub fn drawing_with(mut self, drawer: Drawer) -> Self {
        self.drawer = Some(drawer);
        self
    }

    /// Explainers kept under `root`, drawn `size` large.
    ///
    /// # Complexity
    /// O(1).
    pub fn new(root: &Path, tools: Arc<dyn Tools>, size: (u32, u32)) -> Self {
        Self {
            root: root.to_path_buf(),
            tools,
            size,
            writing: Mutex::new(()),
            posing: Mutex::new(()),
            thinking: Mutex::new(()),
            steps: Mutex::default(),
            drawer: None,
            board: Arc::default(),
        }
    }

    /// A new empty project; its number.
    ///
    /// # Complexity
    /// O(n) projects.
    pub fn create(&self, name: &str) -> Result<u32, Error> {
        let new = Explainer {
            name: name.to_owned(),
            template: "weight".to_owned(),
            voice: true,
            ..Explainer::default()
        };
        check(&new)?;
        let _held = lock(&self.writing);
        let id = self.numbers()?.into_iter().next_back().unwrap_or(0) + 1;
        std::fs::create_dir_all(self.folder(id)).map_err(storage)?;
        self.write(id, &new)?;
        Ok(id)
    }

    /// Every project's number and name, newest first.
    ///
    /// # Complexity
    /// O(n log n) projects.
    pub fn list(&self) -> Result<Vec<(u32, String)>, Error> {
        Ok(self
            .numbers()?
            .into_iter()
            .rev()
            .filter_map(|id| self.get(id).ok().map(|one| (id, one.name)))
            .collect())
    }

    /// One project.
    ///
    /// # Complexity
    /// O(s) in its size.
    pub fn get(&self, id: u32) -> Result<Explainer, Error> {
        let path = self.folder(id).join("explainer.json");
        let bytes = std::fs::read(path).map_err(|_| Error::Missing)?;
        serde_json::from_slice(&bytes).map_err(|e| Error::Storage(e.to_string()))
    }

    /// Takes the words and choices of `asked`.
    ///
    /// # Complexity
    /// O(s) in its size.
    pub fn save(&self, id: u32, asked: &Explainer) -> Result<(), Error> {
        check(asked)?;
        let _held = lock(&self.writing);
        let old = self.get(id)?;
        // The name and the language chip are not in the film; everything else is.
        let seen = Explainer {
            name: asked.name.clone(),
            language: asked.language.clone(),
            ..old
        };
        if seen != *asked {
            if matches!(self.rendering(id), Some(Render::Working(..))) {
                return Err(Error::Busy);
            }
            match std::fs::remove_file(self.folder(id).join("film.mp4")) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                    return Err(storage(error));
                }
                _ => {}
            }
            lock(&self.board).remove(&id);
        }
        self.write(id, asked)
    }

    /// Has the agent write and picture a video about `topic`. Nothing is saved: the person
    /// reads and changes it first.
    ///
    /// # Complexity
    /// O(s + n) in the sizes of the skills and the answer; the model dominates.
    pub fn direct(&self, topic: &str) -> Result<Draft, Error> {
        if !(3..=500).contains(&topic.trim().chars().count()) {
            return Err(Error::Invalid(
                "say what the video is about, in 3 to 500 characters".to_owned(),
            ));
        }
        self.write_for(topic)
    }

    /// Has the agent write the next part of a story from a brief that carries what came
    /// before (see `sanggar_publish::series::brief`). Longer than a topic may be.
    ///
    /// # Complexity
    /// O(s + n) in the sizes of the skills and the answer; the model dominates.
    pub fn continue_story(&self, brief: &str) -> Result<Draft, Error> {
        if !(3..=3000).contains(&brief.trim().chars().count()) {
            return Err(Error::Invalid(
                "the brief for the agent must be 3 to 3000 characters".to_owned(),
            ));
        }
        self.write_for(brief)
    }

    /// Has the agent write the next `count` lines of a video, given the lines so far, so the
    /// person need not type them. The scenes follow on from the last line.
    ///
    /// # Complexity
    /// O(l + s + n) for l lines so far; the model dominates.
    pub fn next_lines(&self, lines: &[String], count: usize, topic: &str) -> Result<Draft, Error> {
        if !(1..=3).contains(&count) {
            return Err(Error::Invalid("ask for 1 to 3 lines".to_owned()));
        }
        let brief = continuation(lines, count, topic)
            .ok_or_else(|| Error::Invalid("write at least one line first".to_owned()))?;
        Ok(self.write_for(&brief)?.first(count))
    }

    /// Notes a step of the draft being written, with the second it began at.
    ///
    /// # Complexity
    /// O(1).
    fn step(&self, what: &str) {
        let mut steps = lock(&self.steps);
        let at = steps.began.map_or(0, |t| t.elapsed().as_secs());
        steps.done.push((at, what.to_owned()));
    }

    /// What the agent has done so far on the draft being written: `working`, the seconds
    /// since it began, and the steps in order, each with the second it began at. The last
    /// step is the one going on. After the draft the steps of that draft stay readable.
    ///
    /// # Complexity
    /// O(k) steps, ten at most.
    pub fn writing_steps(&self) -> Value {
        let steps = lock(&self.steps);
        let list: Vec<Value> = steps
            .done
            .iter()
            .map(|(at, what)| json!({"at": at, "what": what}))
            .collect();
        json!({
            "working": steps.working,
            "seconds": steps.began.map_or(0, |t| t.elapsed().as_secs()),
            "steps": list,
        })
    }

    /// The agent's answer in the open form. A capable agent takes the long way: it plans the
    /// film, writes the scenes to the plan, then reviews its own draft twice against a
    /// checklist; each step that fails only costs the step, never the film. A small local
    /// model is asked once.
    ///
    /// # Complexity
    /// O(1) calls to the model, five at most, each O(n) in the size of the texts.
    fn think(
        &self,
        skills: &Path,
        topic: &str,
        policy: &Policy,
        built: &dyn Fn(&Entity) -> Option<String>,
    ) -> Result<String, Error> {
        let writer = instructions_open(skills);
        if !self.tools.deep() {
            self.step("Writing the scenes (one pass: a small model on this Mac)");
            return self
                .tools
                .write(&writer, topic, &schema_open())
                .map_err(Error::Tool);
        }
        self.step("Planning the film: what to say, in which order");
        let plan = self
            .tools
            .write(PLAN_TASK, topic, &plan_schema())
            .ok()
            .filter(|p| serde_json::from_str::<Value>(p).is_ok());
        let brief = plan.as_ref().map_or_else(
            || topic.to_owned(),
            |plan| format!("{topic}\n\nFollow this plan (it is yours, from before):\n{plan}"),
        );
        self.step("Writing the lines, the signs and the scenes");
        let mut draft = self
            .tools
            .write(&writer, &brief, &schema_open())
            .map_err(Error::Tool)?;
        let editor = format!("{writer}\n\n{REVIEW_TASK}");
        for round in 0..REVIEWS {
            self.step(&format!(
                "Checking the draft against the request ({} of {REVIEWS})",
                round + 1
            ));
            let sent = format!(
                "Request: {topic}\n\nPlan: {}\n\nDraft: {draft}",
                plan.as_deref().unwrap_or("(none)")
            );
            match self.tools.write(&editor, &sent, &schema_open()) {
                // A rewrite that cannot be read is dropped; the draft before it stands.
                Ok(better) if read_open(&better, policy, built).is_ok() => draft = better,
                _ => break,
            }
        }
        Ok(draft)
    }

    /// The agent's draft for `topic`, after the checks of the caller.
    ///
    /// # Complexity
    /// O(s + n) in the sizes of the skills and the answer; the model dominates.
    fn write_for(&self, topic: &str) -> Result<Draft, Error> {
        let topic = topic.trim();
        // The model and the 3D program would not fit in memory together.
        if lock(&self.board)
            .values()
            .any(|r| matches!(r, Render::Working(..)))
        {
            return Err(Error::Busy);
        }
        let home = self.root.parent().unwrap_or(&self.root);
        let skills = home.join("skills");
        // The names that are never drawn as themselves; written once so it can be edited.
        let policy_file = home.join("policy.md");
        if !policy_file.exists() {
            let _ = std::fs::write(&policy_file, Policy::standard_text());
        }
        let policy = Policy::load(&policy_file);
        let library = Library::new(home.join("assets"));
        let built = |e: &Entity| {
            name_for(&e.english, &e.name)
                .filter(|n| library.get(n).is_some())
                .or_else(|| {
                    library
                        .mentioned(&format!("{} {}", e.english, e.name))
                        .into_iter()
                        .next()
                })
        };
        let _held = lock(&self.thinking);
        *lock(&self.steps) = Steps {
            began: Some(std::time::Instant::now()),
            working: true,
            done: Vec::new(),
        };
        let draft = self.draft_of(&skills, topic, &policy, &library, &built);
        self.step(if draft.is_ok() {
            "Done: read it through"
        } else {
            "Stopped: the agent could not write it"
        });
        lock(&self.steps).working = false;
        draft
    }

    /// The draft itself, step by step (see [`Self::write_for`], which keeps the steps).
    ///
    /// # Complexity
    /// O(s + n) in the sizes of the skills and the answer; the model dominates.
    fn draft_of(
        &self,
        skills: &Path,
        topic: &str,
        policy: &Policy,
        library: &Library,
        built: &dyn Fn(&Entity) -> Option<String>,
    ) -> Result<Draft, Error> {
        let open = self.think(skills, topic, policy, built)?;
        // A model that cannot follow the open form is asked again with the closed list.
        if let Ok(mut draft) = read_open(&open, policy, built) {
            // Every real thing is shaped from a picture when it can be, so nobody has to ask
            // for it; what nothing stands for is otherwise built from shapes. A few at a
            // time, what the film is about first.
            let meshing = self.drawer.is_some() && self.tools.can_shape();
            let stood: &[Wanted] = if meshing { &draft.stood_in } else { &[] };
            let asked = draft
                .wanted
                .iter()
                .map(|w| (w, false))
                .chain(stood.iter().map(|w| (w, true)));
            let mut made = 0;
            for (want, mesh_only) in asked.take(NEW_PER_DRAFT) {
                self.step(&format!("Building a thing the film needs: {}", want.name));
                made += usize::from(self.build(library, want, mesh_only));
            }
            if made > 0
                && let Ok(better) = read_open(&open, policy, built)
            {
                draft = better;
            }
            draft.recipes = shots_recipes(&draft.shots, library);
            return Ok(draft);
        }
        self.step("Writing again in the simple form");
        let answer = self
            .tools
            .write(&instructions(skills), topic, &schema())
            .map_err(Error::Tool)?;
        read(&answer).map_err(Error::Tool)
    }

    /// The built things `line` mentions by name, with their recipes, from what earlier films
    /// kept. No agent is asked.
    ///
    /// # Complexity
    /// O(f p) for f kept things of p parts.
    pub fn built_in(&self, line: &str) -> Recipes {
        let home = self.root.parent().unwrap_or(&self.root);
        let library = Library::new(home.join("assets"));
        library
            .mentioned(line)
            .into_iter()
            .filter_map(|name| Some((name.clone(), library.get(&name)?)))
            .collect()
    }

    /// Has a picture drawn of `want` and made into a 3D mesh, kept as `name`. Whether it was.
    /// Without the picture engine or the shape program nothing is tried.
    ///
    /// # Complexity
    /// O(1) in the picture; the models dominate.
    fn shape(&self, library: &Library, name: &str, want: &Wanted) -> bool {
        let Some(draw) = &self.drawer else {
            return false;
        };
        let words = tokens(&format!("{} {}", want.english, want.name));
        // A capable agent that can see judges the mesh before it is kept, and may ask for the
        // picture to be drawn again; a small local one cannot, so the first mesh stands.
        let tries = if self.tools.deep() { MOST_REDRAWS } else { 1 };
        let mut fix = String::new();
        let mut notes = Vec::new();
        for turn in 1..=tries {
            let prompt = format!(
                "{}, {}, {fix} single object, product photo, centered, plain pure white background, soft studio light",
                want.english, want.about
            );
            let Ok(picture) = draw(&prompt) else {
                return false;
            };
            let mesh =
                std::env::temp_dir().join(format!("sanggar-shape-{}-{name}-{turn}.ply", unique()));
            if self.tools.shape(&picture, &mesh).is_err() {
                continue;
            }
            let judged = self.appraise(want, &picture, &mesh);
            notes.push(format!("try {turn}: {judged:?}"));
            let kept = match &judged {
                // Not good enough and there is a try left: draw again, with the agent's fix.
                Some((Verdict::Drop | Verdict::Redraw, _, more)) if turn < tries => {
                    if matches!(judged, Some((Verdict::Redraw, ..))) && !more.is_empty() {
                        fix = format!("{more},");
                    }
                    false
                }
                // Not good enough on the last try: nothing is kept; the thing is built from
                // shapes instead, which is better than a broken mesh.
                Some((Verdict::Drop | Verdict::Redraw, ..)) => {
                    let _ = std::fs::remove_file(&mesh);
                    self.note_review(name, &notes);
                    return false;
                }
                // Kept, or not judged (no agent that can see): it stands.
                _ => library
                    .put_mesh(name, words.clone(), want.size_cm, &mesh)
                    .is_ok(),
            };
            let _ = std::fs::remove_file(&mesh);
            if kept {
                self.note_review(name, &notes);
                return true;
            }
        }
        self.note_review(name, &notes);
        false
    }

    /// Has a capable agent write a Blender script for `want`, runs it, shows the agent four
    /// views of the result and lets it fix the script, up to three times; keeps the object
    /// when the agent is content. Only for things people make (objects and buildings), and
    /// only when a cloud agent that can see is on. Whether an object was kept.
    ///
    /// # Complexity
    /// O(1) in the object; the model and Blender dominate.
    fn sculpt(&self, library: &Library, name: &str, want: &Wanted) -> bool {
        if !self.tools.deep() || !matches!(want.kind.as_str(), "object" | "building") {
            return false;
        }
        let about = format!(
            "Object: {} ({}), about {} cm in its longest side. How it looks: {}",
            want.name, want.english, want.size_cm, want.about
        );
        let mut feedback = String::new();
        let mut notes = Vec::new();
        for turn in 1..=MOST_REDRAWS {
            let ask = format!("{about}{feedback}");
            let Some(code) = self
                .tools
                .write(SCULPT_TASK, &ask, &sculpt_schema())
                .ok()
                .and_then(|answer| code_in(&answer))
            else {
                notes.push(format!("try {turn}: no script"));
                break;
            };
            let mesh =
                std::env::temp_dir().join(format!("sanggar-sculpt-{}-{name}-{turn}.ply", unique()));
            if let Err(why) = self.tools.sculpt(&code, &mesh) {
                notes.push(format!("try {turn}: failed: {why}"));
                feedback = format!(
                    "\n\nYour previous script:\n{code}\n\nIt failed with: {why}\nReturn the corrected script."
                );
                continue;
            }
            let folder =
                std::env::temp_dir().join(format!("sanggar-views-{}-{name}-{turn}", unique()));
            let seen = self.tools.views(&mesh, &folder);
            let judged = seen.ok().and_then(|views| {
                let answer =
                    self.tools
                        .look(SCULPT_REVIEW_TASK, &about, &views, &appraisal_schema());
                answer.ok().and_then(|a| appraisal_in(&a))
            });
            let _ = std::fs::remove_dir_all(folder);
            notes.push(format!("try {turn}: {judged:?}"));
            // An agent that could not look leaves the script as it is: it did build something.
            let content = matches!(judged, Some((Verdict::Keep, ..)) | None);
            if content {
                let words = tokens(&format!("{} {}", want.english, want.name));
                let kept = library.put_mesh(name, words, want.size_cm, &mesh).is_ok();
                let _ = std::fs::remove_file(&mesh);
                self.note_review(name, &notes);
                return kept;
            }
            let _ = std::fs::remove_file(&mesh);
            match judged {
                Some((Verdict::Drop, ..)) | None => break,
                Some((_, flaw, fix)) => {
                    feedback = format!(
                        "\n\nYour previous script:\n{code}\n\nThe inspector saw: {flaw} Fix: {fix}\nReturn the whole corrected script."
                    );
                }
            }
        }
        self.note_review(name, &notes);
        false
    }

    /// The agent's verdict on the mesh made from `picture`, if an agent that can see is on.
    ///
    /// # Complexity
    /// O(1) in the mesh; the model dominates.
    fn appraise(
        &self,
        want: &Wanted,
        picture: &Path,
        mesh: &Path,
    ) -> Option<(Verdict, String, String)> {
        if !self.tools.deep() {
            return None;
        }
        let folder = std::env::temp_dir().join(format!(
            "sanggar-views-{}-{}",
            unique(),
            mesh.file_stem()?.to_string_lossy()
        ));
        let mut seen = vec![picture.to_path_buf()];
        seen.extend(self.tools.views(mesh, &folder).ok()?);
        let about = format!(
            "The object: {} ({}). {}",
            want.name, want.english, want.about
        );
        let answer = self
            .tools
            .look(APPRAISE_TASK, &about, &seen, &appraisal_schema());
        let _ = std::fs::remove_dir_all(folder);
        appraisal_in(&answer.ok()?)
    }

    /// Keeps what the agent said about an object, for the person to read.
    ///
    /// # Complexity
    /// O(n) in the notes.
    fn note_review(&self, name: &str, notes: &[String]) {
        let folder = self.root.parent().unwrap_or(&self.root).join("reviews");
        if !notes.is_empty() && std::fs::create_dir_all(&folder).is_ok() {
            let _ = std::fs::write(folder.join(format!("{name}.txt")), notes.join("\n"));
        }
    }

    /// Makes the picture a person gives into a 3D mesh, kept as the built thing `name`, which
    /// films then use whenever a line or a shot says one of `words`. The picture should show
    /// one object on a plain background.
    ///
    /// # Complexity
    /// O(b) in the size of the picture; the shape program dominates.
    pub fn keep_shape(
        &self,
        name: &str,
        words: Vec<String>,
        size_cm: u32,
        picture: &[u8],
    ) -> Result<(), String> {
        if !is_built(name) {
            return Err("the name is c_ and 1 to 21 of a to z, 0 to 9 or _".to_owned());
        }
        if !(5..=3000).contains(&size_cm) {
            return Err("the size is 5 to 3000 cm".to_owned());
        }
        if picture.is_empty() || picture.len() > MOST_PICTURE {
            return Err("the picture is a PNG or JPEG of at most 8 MiB".to_owned());
        }
        let home = self.root.parent().unwrap_or(&self.root);
        let work = std::env::temp_dir().join(format!("sanggar-keep-{}-{name}", unique()));
        let png = work.with_extension("png");
        let ply = work.with_extension("ply");
        let made = std::fs::write(&png, picture)
            .map_err(|e| e.to_string())
            .and_then(|()| self.tools.shape(&png, &ply))
            .and_then(|()| Library::new(home.join("assets")).put_mesh(name, words, size_cm, &ply));
        let _ = std::fs::remove_file(png);
        let _ = std::fs::remove_file(ply);
        made
    }

    /// Makes the photographs in `folder`, taken all around one object, into a 3D mesh kept as
    /// the built thing `name`. The folder holds 20 to 400 PNG, JPEG or HEIC photographs of at
    /// most 40 MB each that overlap and show the object from every side.
    ///
    /// # Complexity
    /// O(p) in the photographs; the photogrammetry dominates.
    pub fn keep_scan(
        &self,
        name: &str,
        words: Vec<String>,
        size_cm: u32,
        folder: &Path,
    ) -> Result<(), String> {
        if !is_built(name) {
            return Err("the name is c_ and 1 to 21 of a to z, 0 to 9 or _".to_owned());
        }
        if !(5..=3000).contains(&size_cm) {
            return Err("the size is 5 to 3000 cm".to_owned());
        }
        let photos: Vec<PathBuf> = std::fs::read_dir(folder)
            .map_err(|_| "the folder cannot be read".to_owned())?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                    ["png", "jpg", "jpeg", "heic"].contains(&e.to_lowercase().as_str())
                }) && path
                    .metadata()
                    .is_ok_and(|m| m.is_file() && m.len() <= 40 << 20)
            })
            .collect();
        if !(20..=400).contains(&photos.len()) {
            return Err(format!(
                "the folder holds {} usable photographs; it needs 20 to 400",
                photos.len()
            ));
        }
        let work = std::env::temp_dir().join(format!("sanggar-scan-{}-{name}", unique()));
        let _ = std::fs::remove_dir_all(&work);
        std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
        let mut copied = Ok(());
        for (i, photo) in photos.iter().enumerate() {
            let ext = photo.extension().and_then(|e| e.to_str()).unwrap_or("jpg");
            if let Err(e) = std::fs::copy(photo, work.join(format!("p{i:04}.{ext}"))) {
                copied = Err(e.to_string());
                break;
            }
        }
        let made = copied.and_then(|()| self.scan_folder(name, words, size_cm, &work));
        let _ = std::fs::remove_dir_all(work);
        made
    }

    /// Makes the photographs in `work` into a 3D shape and keeps it as `name`.
    ///
    /// # Complexity
    /// O(p) in the photographs; the photogrammetry dominates.
    fn scan_folder(
        &self,
        name: &str,
        words: Vec<String>,
        size_cm: u32,
        work: &Path,
    ) -> Result<(), String> {
        let ply = work.join("model.ply");
        let home = self.root.parent().unwrap_or(&self.root);
        self.tools.scan(work, &ply)?;
        Library::new(home.join("assets")).put_mesh(name, words, size_cm, &ply)
    }

    /// Makes a 3D shape kept as `name` from one picture of an object on a plain background.
    ///
    /// # Complexity
    /// O(b + w·h + n log n) in the picture's bytes, pixels and the model's faces; the model
    /// dominates.
    pub fn keep_photo(
        &self,
        name: &str,
        words: Vec<String>,
        size_cm: u32,
        picture: &[u8],
    ) -> Result<(), String> {
        if !is_built(name) {
            return Err("the name is c_ and 1 to 21 of a to z, 0 to 9 or _".to_owned());
        }
        if !(5..=3000).contains(&size_cm) {
            return Err("the size is 5 to 3000 cm".to_owned());
        }
        if picture.is_empty() {
            return Err("send the picture as the body".to_owned());
        }
        let work = std::env::temp_dir().join(format!("sanggar-photo-{}-{name}", unique()));
        let _ = std::fs::remove_dir_all(&work);
        std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
        let file = work.join("picture.png");
        let ply = work.join("model.ply");
        let home = self.root.parent().unwrap_or(&self.root);
        let made = std::fs::write(&file, picture)
            .map_err(|e| e.to_string())
            .and_then(|()| self.tools.photo(&file, &ply))
            .and_then(|()| Library::new(home.join("assets")).put_mesh(name, words, size_cm, &ply));
        let _ = std::fs::remove_dir_all(work);
        made
    }

    /// Cuts a video that goes once around an object into pictures, and makes them into a 3D shape
    /// kept as `name` (see `keep_scan`).
    ///
    /// # Complexity
    /// O(f) in the frames of the video; the photogrammetry dominates.
    pub fn keep_scan_video(
        &self,
        name: &str,
        words: Vec<String>,
        size_cm: u32,
        video: &[u8],
    ) -> Result<(), String> {
        if !is_built(name) {
            return Err("the name is c_ and 1 to 21 of a to z, 0 to 9 or _".to_owned());
        }
        if !(5..=3000).contains(&size_cm) {
            return Err("the size is 5 to 3000 cm".to_owned());
        }
        if video.is_empty() {
            return Err("send the video as the body".to_owned());
        }
        let work = std::env::temp_dir().join(format!("sanggar-scanvideo-{}-{name}", unique()));
        let _ = std::fs::remove_dir_all(&work);
        std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
        let file = work.join("orbit.video");
        let photos = work.join("photos");
        let made = std::fs::write(&file, video)
            .map_err(|e| e.to_string())
            .and_then(|()| self.tools.frames(&file, &photos, SCAN_FRAMES))
            .and_then(|n| {
                if n < 20 {
                    Err(format!(
                        "only {n} usable pictures came from the video; it needs a slow, \
                         complete turn around the object, at least 10 seconds long"
                    ))
                } else {
                    self.scan_folder(name, words, size_cm, &photos)
                }
            });
        let _ = std::fs::remove_dir_all(work);
        made
    }

    /// Has `want` shaped from a picture, or (unless `mesh_only`) built from shapes by the agent,
    /// and keeps it. Whether it did.
    ///
    /// # Complexity
    /// O(n) in the size of the answer; the model dominates.
    fn build(&self, library: &Library, want: &Wanted, mesh_only: bool) -> bool {
        if !matches!(
            want.kind.as_str(),
            "object" | "creature" | "plant" | "building"
        ) {
            return false;
        }
        let Some(name) = name_for(&want.english, &want.name) else {
            return false;
        };
        if library.get(&name).is_some() {
            return true;
        }
        // A capable agent builds what people make from a script it can see and fix; the rest,
        // and what it could not build, is shaped from a picture.
        if self.modular(library, &name, want) || self.sculpt(library, &name, want) {
            return true;
        }
        // The catalog already stands in for what was shaped from a picture; a primitive recipe
        // would only be worse than it.
        if self.shape(library, &name, want) {
            return true;
        }
        if mesh_only {
            return false;
        }
        let about = format!(
            "Model: {} ({}). How it looks: {}",
            want.name, want.english, want.about
        );
        self.tools
            .write(&recipes::instructions(), &about, &recipes::schema())
            .ok()
            .and_then(|answer| recipes::read(&answer, &want.name, &want.english).ok())
            .is_some_and(|recipe| library.put(&name, &recipe).is_ok())
    }

    /// A PNG of how the film looks while line `line` is shown.
    ///
    /// # Complexity
    /// O(s + p) for a frame of p pixels.
    pub fn preview(&self, id: u32, line: usize) -> Result<Vec<u8>, Error> {
        let one = self.get(id)?;
        let times = estimate_times(&one.lines);
        let &(start, end) = times.get(line).ok_or(Error::Missing)?;
        let mut ruler = Ruler::default();
        let svg = frame(
            piece(&one, &[]),
            &times,
            start + (end - start) * 0.7,
            &mut |text, size| ruler.width(text, size),
        );
        // A third of the film's size is plenty to judge the look.
        let small = (self.size.0.div_ceil(2), self.size.1.div_ceil(2));
        if one.template != "stage" {
            return png(&svg, small).map_err(Error::Storage);
        }
        let under = self.still(&scene_of(&one, line)?, small)?;
        over_png(&svg, &under, small).map_err(Error::Storage)
    }

    /// A picture of a 3D scene without words, rendered the first time it is asked for.
    ///
    /// # Complexity
    /// O(p) for p pixels; O(s) once kept, for a scene described in s bytes.
    fn still(&self, scene: &Value, size: (u32, u32)) -> Result<PathBuf, Error> {
        let mut name = DefaultHasher::new();
        scene.to_string().hash(&mut name);
        let kept = self.root.join("stills").join(format!(
            "{:016x}-{}x{}-{STILLS}.png",
            name.finish(),
            size.0,
            size.1
        ));
        let _held = lock(&self.posing);
        if kept.is_file() {
            return Ok(kept);
        }
        let folder = self.root.join("stills").join("work");
        std::fs::create_dir_all(&folder).map_err(storage)?;
        let job = job(&[timed(scene.clone(), 0.0, 3.0)], &[FPS * 2], size);
        let made = self.tools.stage(&job, &folder, &mut |picture| {
            std::fs::rename(picture, &kept).map_err(|e| e.to_string())
        });
        let _ = std::fs::remove_dir_all(&folder);
        made.map_err(Error::Storage)?;
        if kept.is_file() {
            Ok(kept)
        } else {
            Err(Error::Storage("the 3D program made no picture".to_owned()))
        }
    }

    /// Starts making the film on another thread.
    ///
    /// # Complexity
    /// O(s) to check; the film itself is O(f p).
    pub fn render(&self, id: u32) -> Result<(), Error> {
        let one = self.get(id)?;
        complete(&one)?;
        {
            let mut board = lock(&self.board);
            if board.values().any(|r| matches!(r, Render::Working(..))) {
                return Err(Error::Busy);
            }
            board.insert(id, Render::Working(0, 1));
        }
        let (board, tools, folder) = (self.board.clone(), self.tools.clone(), self.folder(id));
        let drawer = self.drawer.clone();
        let size = if one.hd {
            (self.size.0 * 3 / 2, self.size.1 * 3 / 2)
        } else {
            self.size
        };
        std::thread::spawn(move || {
            let progress = |done, of| {
                lock(&board).insert(id, Render::Working(done, of));
            };
            let backdrop = backdrop_of(&one, &folder, drawer.as_ref());
            let end = match film(
                tools.as_ref(),
                &folder,
                &one,
                size,
                backdrop.as_deref(),
                &progress,
            ) {
                Ok(()) => Render::Done,
                Err(why) => Render::Failed(why),
            };
            lock(&board).insert(id, end);
        });
        Ok(())
    }

    /// What the film check finds in a finished film.
    ///
    /// # Complexity
    /// O(f p) for f frames of p pixels.
    pub fn check(&self, id: u32) -> Result<crate::review::Report, String> {
        let video = self.video(id).ok_or("the film is not made yet")?;
        let report = crate::review::read(&self.tools.inspect(&video)?);
        let one = self.get(id).map_err(|e| format!("{e:?}"))?;
        Ok(if one.template == "stage" {
            crate::review::with_shots(report, one.lines.len())
        } else {
            report
        })
    }

    /// A contact sheet of a finished film, drawn when asked for and kept beside it.
    ///
    /// # Complexity
    /// O(f p) for f frames of p pixels.
    pub fn sheet(&self, id: u32) -> Result<PathBuf, String> {
        let video = self.video(id).ok_or("the film is not made yet")?;
        let out = self.folder(id).join("sheet.png");
        let seconds = self.check(id).map(|r| r.seconds).unwrap_or(0.0);
        self.tools.sheet(&video, seconds, &out)?;
        Ok(out)
    }

    /// How the last film of a project stands.
    ///
    /// # Complexity
    /// O(log n).
    pub fn rendering(&self, id: u32) -> Option<Render> {
        lock(&self.board).get(&id).cloned()
    }

    /// The finished film, if any.
    ///
    /// # Complexity
    /// O(1).
    pub fn video(&self, id: u32) -> Option<PathBuf> {
        let path = self.folder(id).join("film.mp4");
        path.is_file().then_some(path)
    }

    /// When the project was last worked on, in seconds since 1970: its script or its film, whichever changed
    /// last.
    ///
    /// # Complexity
    /// O(1).
    pub fn touched(&self, id: u32) -> u64 {
        let folder = self.folder(id);
        crate::layout::latest_change(&[folder.join("explainer.json"), folder.join("film.mp4")])
    }

    /// Where a project keeps its files.
    ///
    /// # Complexity
    /// O(1).
    fn folder(&self, id: u32) -> PathBuf {
        self.root.join(id.to_string())
    }

    /// The numbers of the projects on disk.
    ///
    /// # Complexity
    /// O(n log n).
    fn numbers(&self) -> Result<BTreeSet<u32>, Error> {
        let entries = match std::fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(BTreeSet::new());
            }
            Err(error) => return Err(storage(error)),
        };
        Ok(entries
            .filter_map(Result::ok)
            .filter_map(|entry| entry.file_name().to_str()?.parse().ok())
            .collect())
    }

    /// Replaces a project file whole.
    ///
    /// # Complexity
    /// O(s) in its size.
    fn write(&self, id: u32, one: &Explainer) -> Result<(), Error> {
        let bytes = serde_json::to_vec_pretty(one).map_err(|e| Error::Storage(e.to_string()))?;
        write_atomically(&self.folder(id).join("explainer.json"), &bytes).map_err(storage)
    }
}

/// Changed when the voice program says things differently, so kept voices are made again.
const SPOKEN: u32 = 2;

/// Changed when the scenes change, so that kept stills are rendered again.
const STILLS: u32 = 1;

/// What the 3D program is asked for: the scenes with their seconds, and which frames.
///
/// # Complexity
/// O(s + f) for s scenes and f frames.
fn job(scenes: &[Value], frames: &[u32], size: (u32, u32)) -> String {
    json!({ "fps": FPS, "size": [size.0, size.1], "scenes": scenes, "frames": frames }).to_string()
}

/// What is seen while line `line` is shown: a ready-made scene or one made of parts.
///
/// # Complexity
/// O(t) for t things.
fn scene_of(one: &Explainer, line: usize) -> Result<Value, Error> {
    let custom: Value = json!(one.recipes);
    let kind = one.labels.get(line).map_or("", String::as_str);
    if SCENES.contains(&kind) {
        return Ok(json!({ "kind": kind }));
    }
    one.shots
        .get(line)
        .filter(|shot| kind == "compose" && shot.drawable())
        .map(|shot| {
            let things: Vec<_> = shot
                .things
                .iter()
                .filter(|p| !is_built(&p.thing) || one.recipes.contains_key(&p.thing))
                .collect();
            json!({ "kind": kind, "place": shot.place, "things": things, "custom": custom,
                "weather": shot.weather })
        })
        .ok_or_else(|| Error::Invalid("every line needs a scene".to_owned()))
}

/// A scene with the seconds it is on screen.
///
/// # Complexity
/// O(1).
fn timed(mut scene: Value, start: f64, end: f64) -> Value {
    if let Some(fields) = scene.as_object_mut() {
        fields.insert("start".to_owned(), start.into());
        fields.insert("end".to_owned(), end.into());
    }
    scene
}

/// Each line's scene, changing at the same moment as the words over it.
///
/// # Complexity
/// O(n) lines.
fn cuts(one: &Explainer, times: &[(f64, f64)]) -> Result<Vec<Value>, Error> {
    let starts: Vec<f64> = times
        .iter()
        .enumerate()
        .map(|(n, &(at, _))| if n == 0 { 0.0 } else { (at - EARLY).max(0.0) })
        .collect();
    let ends = starts.iter().skip(1).copied().chain([length(times)]);
    starts
        .iter()
        .zip(ends)
        .enumerate()
        .map(|(n, (&start, end))| Ok(timed(scene_of(one, n)?, start, end)))
        .collect()
}

/// What the templates draw from a project and from what was heard of its voice.
///
/// # Complexity
/// O(1).
fn piece<'a>(one: &'a Explainer, marks: &'a [Vec<(f64, f64)>]) -> Piece<'a> {
    Piece {
        template: &one.template,
        lines: &one.lines,
        labels: &one.labels,
        marks,
        signs: &one.signs,
    }
}

/// The sound of a film, when each line is shown, and when its words were heard.
struct Sound {
    path: PathBuf,
    times: Vec<(f64, f64)>,
    marks: Vec<Vec<(f64, f64)>>,
}

/// Makes the sound of the film, speaking only if the kept voice no longer fits.
///
/// # Complexity
/// O(n) in the length of the sound.
fn sound(tools: &dyn Tools, folder: &Path, one: &Explainer) -> Result<Sound, String> {
    let mut marks = Vec::new();
    let voice = folder.join("voice.wav");
    let times = if one.voice {
        let noted = folder.join("voice.times");
        let record = folder.join("voice.txt");
        let how = manner(&one.tone, &one.speaker);
        // Speaking takes far longer than drawing, so it is done again only when the words
        // or the manner differ.
        let script = format!("{SPOKEN}\n{how}\n{}", one.lines.join("\n"));
        let kept = std::fs::read_to_string(&record)
            .is_ok_and(|old| old == script)
            .then(|| std::fs::read_to_string(&noted).ok())
            .flatten()
            .and_then(|text| {
                marks = read_marks(&text);
                read_times(&text)
            })
            .filter(|_| voice.is_file());
        let spoken = match kept {
            Some(times) => times,
            None => {
                let _ = std::fs::remove_file(&record);
                let _ = std::fs::remove_file(&noted);
                let times = tools.speak_lines(&one.lines, how, &voice)?;
                // The voice program may have noted what it heard; that is kept too.
                let heard = std::fs::read_to_string(&noted).unwrap_or_default();
                marks = read_marks(&heard);
                let text: String = times
                    .iter()
                    .enumerate()
                    .map(|(n, (a, b))| {
                        let said = marks.get(n).into_iter().flatten();
                        let said: String =
                            said.map(|(at, share)| format!(" {at}:{share}")).collect();
                        format!("{a} {b}{said}\n")
                    })
                    .collect();
                write_atomically(&noted, text.as_bytes()).map_err(|e| e.to_string())?;
                write_atomically(&record, script.as_bytes()).map_err(|e| e.to_string())?;
                times
            }
        };
        let shifted = spoken.into_iter();
        shifted
            .map(|(a, b)| (a + VOICE_DELAY, b + VOICE_DELAY))
            .collect()
    } else {
        estimate_times(&one.lines)
    };
    let seconds = length(&times).ceil() as u32;
    let music = if one.music {
        beat(seconds)
    } else {
        vec![0; seconds as usize * RATE as usize]
    };
    let under = folder.join("music.wav");
    write_atomically(&under, &wav::mono(RATE, &music)).map_err(|e| e.to_string())?;
    for (at, _) in marks.iter_mut().flatten() {
        *at += VOICE_DELAY;
    }
    if !one.voice {
        return Ok(Sound {
            path: under,
            times,
            marks: Vec::new(),
        });
    }
    let mixed = folder.join("sound.wav");
    tools.mix(&under, &voice, &mixed)?;
    Ok(Sound {
        path: mixed,
        times,
        marks,
    })
}

/// What is written over the pictures of one film.
struct Words<'a> {
    one: &'a Explainer,
    times: &'a [(f64, f64)],
    marks: &'a [Vec<(f64, f64)>],
}

impl Words<'_> {
    /// How many frames the film has.
    ///
    /// # Complexity
    /// O(n) lines.
    fn frames(&self) -> usize {
        (length(self.times) * f64::from(FPS) + 1e-6).floor() as usize
    }

    /// The drawing of frame `n`.
    ///
    /// # Complexity
    /// O(s) in the size of the piece.
    fn at(&self, n: usize, ruler: &mut Ruler) -> String {
        frame(
            piece(self.one, self.marks),
            self.times,
            n as f64 / f64::from(FPS),
            &mut |text, size| ruler.width(text, size),
        )
    }
}

/// Paints a film drawn wholly from code, a few frames at a time.
///
/// # Complexity
/// O(f (s + p)) time shared among k threads; O(k p) memory.
fn drawn(
    words: &Words<'_>,
    size: (u32, u32),
    encoder: &mut dyn Encoder,
    progress: &dyn Fn(u32, u32),
) -> Result<(), String> {
    let frames = words.frames();
    let mut ruler = Ruler::default();
    let together = std::thread::available_parallelism().map_or(1, |n| n.get().min(6));
    let mut next = 0;
    while next < frames {
        let drawings: Vec<String> = (next..frames.min(next + together))
            .map(|n| words.at(n, &mut ruler))
            .collect();
        // Only this batch is ever held, and it leaves in order.
        let painted: Vec<Result<Vec<u8>, String>> = std::thread::scope(|scope| {
            let working: Vec<_> = drawings
                .iter()
                .map(|svg| scope.spawn(move || pixels(svg, size)))
                .collect();
            working
                .into_iter()
                .map(|w| {
                    w.join()
                        .unwrap_or_else(|_| Err("painting failed".to_owned()))
                })
                .collect()
        });
        for rgba in painted {
            encoder.frame(&rgba?)?;
        }
        next += drawings.len();
        progress(next as u32, frames as u32);
    }
    Ok(())
}

/// Lays the words over each 3D frame as it arrives, then removes the frame.
///
/// # Complexity
/// O(f (s + p)) time; O(p) memory, and the disk holds only frames not yet used.
fn on_stage(
    tools: &dyn Tools,
    folder: &Path,
    words: &Words<'_>,
    size: (u32, u32),
    backdrop: Option<&Path>,
    encoder: &mut dyn Encoder,
    progress: &dyn Fn(u32, u32),
) -> Result<(), String> {
    let frames = words.frames();
    let all: Vec<u32> = (0..frames as u32).collect();
    let mut scenes = cuts(words.one, words.times).map_err(|_| "every line needs a scene")?;
    if let Some(path) = backdrop {
        for scene in &mut scenes {
            if let Some(fields) = scene.as_object_mut() {
                fields.insert("backdrop".to_owned(), path.to_string_lossy().into());
            }
        }
    }
    let job = job(&scenes, &all, size);
    let work = folder.join("stage");
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let mut ruler = Ruler::default();
    let mut done = 0;
    let made = tools.stage(&job, &work, &mut |picture| {
        encoder.frame(&over(&words.at(done, &mut ruler), picture, size)?)?;
        std::fs::remove_file(picture).map_err(|e| e.to_string())?;
        done += 1;
        progress(done as u32, frames as u32);
        Ok(())
    });
    let _ = std::fs::remove_dir_all(&work);
    made?;
    if done == frames {
        Ok(())
    } else {
        Err(format!(
            "the 3D program stopped at frame {done} of {frames}"
        ))
    }
}

/// The picture painted for the film's backdrop, kept in its folder so a second render does not
/// paint it again; None without a backdrop, a stage, a picture engine or a picture.
///
/// # Complexity
/// O(1) once kept; the picture engine dominates otherwise.
fn backdrop_of(one: &Explainer, folder: &Path, drawer: Option<&Drawer>) -> Option<PathBuf> {
    let words = one.backdrop.trim();
    if one.template != "stage" || words.is_empty() {
        return None;
    }
    let kept = folder.join("backdrop.png");
    let said = folder.join("backdrop.txt");
    if kept.is_file() && std::fs::read_to_string(&said).is_ok_and(|was| was == words) {
        return Some(kept);
    }
    let prompt = format!(
        "{words}, wide empty view with nothing in front, no people, no text, no logos, soft even light"
    );
    let drawn = drawer?(&prompt).ok()?;
    std::fs::create_dir_all(folder).ok()?;
    std::fs::copy(drawn, &kept).ok()?;
    std::fs::write(said, words).ok()?;
    Some(kept)
}

/// Makes the film: the sound first, then every frame, handed on as soon as it is painted.
///
/// # Complexity
/// O(f (s + p)) time for f frames, shared among k threads; O(k p) memory.
fn film(
    tools: &dyn Tools,
    folder: &Path,
    one: &Explainer,
    size: (u32, u32),
    backdrop: Option<&Path>,
    progress: &dyn Fn(u32, u32),
) -> Result<(), String> {
    let Sound { path, times, marks } = sound(tools, folder, one)?;
    let part = folder.join("film.part");
    let video = folder.join("film.mp4");
    let made = (|| {
        let mut encoder = tools.encoder(size, FPS, &path, &part)?;
        let words = Words {
            one,
            times: &times,
            marks: &marks,
        };
        if one.template == "stage" {
            on_stage(
                tools,
                folder,
                &words,
                size,
                backdrop,
                encoder.as_mut(),
                progress,
            )?;
        } else {
            drawn(&words, size, encoder.as_mut(), progress)?;
        }
        encoder.finish()?;
        std::fs::rename(&part, &video).map_err(|e| e.to_string())?;
        add_card(tools, &one.card, &video)
    })();
    if made.is_err() {
        // A half-made file is of no use; it may not even exist.
        let _ = std::fs::remove_file(&part);
    }
    made
}

/// Sets the closing words as an animated card after the film. A film that cannot be given one
/// (no Chrome, no Node) stays as it is.
///
/// # Complexity
/// O(f p) for f frames of p pixels.
fn add_card(tools: &dyn Tools, card: &str, film: &Path) -> Result<(), String> {
    let words: String = card.chars().take(MOST_CARD).collect();
    if words.trim().is_empty() {
        return Ok(());
    }
    let carded = film.with_extension("carded");
    if tools.end_card(film, words.trim(), &carded).is_ok() {
        std::fs::rename(&carded, film).map_err(|e| e.to_string())?;
    }
    let _ = std::fs::remove_file(&carded);
    Ok(())
}

/// Refuses what could not be drawn or spoken. A draft may still be unfinished.
///
/// # Complexity
/// O(s) in the size of the project.
fn check(one: &Explainer) -> Result<(), Error> {
    let refuse = |why: &str| Err(Error::Invalid(why.to_owned()));
    if one.name.trim().is_empty() || one.name.chars().count() > 60 {
        return refuse("the name has 1 to 60 characters");
    }
    let Some(needs) = needs(&one.template) else {
        return refuse("the template is weight, number or stage");
    };
    let slots = if one.template == "stage" {
        needs.most
    } else {
        needs.labels
    };
    let sane = |(name, recipe): (&String, &recipes::Recipe)| {
        is_built(name)
            && recipe.clone().cleaned() == *recipe
            && (!recipe.parts.is_empty() || recipe.mesh.is_some())
    };
    if one.recipes.len() > 16 || !one.recipes.iter().all(sane) {
        return refuse("a built thing needs a plain name and parts inside the limits");
    }
    if one.signs.len() > needs.most || one.signs.iter().any(|s| s.chars().count() > 24) {
        return refuse("a line's sign is limited to 24 characters");
    }
    let crowded = |shot: &Shot| {
        let long = |text: &String| text.len() > 24;
        shot.things.len() > 3
            || shot.weather.len() > 4
            || shot.weather.iter().any(|w| w.len() > 12)
            || shot.things.iter().any(|p| p.count > 12)
            || long(&shot.place)
            || shot
                .things
                .iter()
                .any(|p| long(&p.thing) || long(&p.action))
    };
    if one.shots.len() > needs.most || one.shots.iter().any(crowded) {
        return refuse("a scene holds at most three things");
    }
    if one.lines.len() > needs.most || one.labels.len() > slots {
        return refuse("more lines or labels than this template holds");
    }
    if one.lines.iter().any(|line| line.chars().count() > 120) {
        return refuse("a line is limited to 120 characters");
    }
    if one.labels.iter().any(|label| label.chars().count() > 24) {
        return refuse("a label is limited to 24 characters");
    }
    if one.backdrop.chars().count() > MOST_BACKDROP {
        return refuse("the backdrop is at most 200 characters");
    }
    if one.card.chars().count() > MOST_CARD {
        return refuse("the closing card is limited to 80 characters");
    }
    if one.language.chars().count() > 20 {
        return refuse("the language name is too long");
    }
    if !(one.speaker.is_empty() || SPEAKERS.contains(&one.speaker.as_str())) {
        return refuse("the speaker is a woman or a man");
    }
    if !(one.tone.is_empty() || STYLES.contains(&one.tone.as_str())) {
        return refuse("the voice is energetic, friendly or serious");
    }
    Ok(())
}

/// Refuses a film that is not finished being written.
///
/// # Complexity
/// O(s) in the size of the project.
fn complete(one: &Explainer) -> Result<(), Error> {
    let blank = |text: &String| text.trim().is_empty() || text.contains(['\n', '\r']);
    let stage = one.template == "stage";
    let whole = needs(&one.template).is_some_and(|needs| {
        let labels = if stage { one.lines.len() } else { needs.labels };
        one.lines.len() >= needs.fewest && one.labels.len() == labels
    });
    if stage {
        for line in 0..one.lines.len() {
            scene_of(one, line)?;
        }
    }
    if !whole || one.lines.iter().any(blank) || one.labels.iter().any(blank) {
        return Err(Error::Invalid(
            "every line and label needs its words first".to_owned(),
        ));
    }
    Ok(())
}

/// A storage failure.
///
/// # Complexity
/// O(n) in the length of its message.
fn storage(error: std::io::Error) -> Error {
    Error::Storage(error.to_string())
}

/// Locks, carrying on if another thread panicked: the data is only ever replaced whole.
///
/// # Complexity
/// O(1).
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The recipes of the built things the shots use.
///
/// # Complexity
/// O(t) for t things, plus reading each recipe once.
fn shots_recipes(shots: &[Shot], library: &Library) -> Recipes {
    shots
        .iter()
        .flat_map(|s| &s.things)
        .filter(|p| is_built(&p.thing))
        .filter_map(|p| Some((p.thing.clone(), library.get(&p.thing)?)))
        .collect()
}

/// The most earlier lines a continuation is told about.
const SO_FAR: usize = 20;

/// What the agent is told to continue a video: the lines so far, newest last, and how many to
/// add. None when no line has any words.
///
/// # Complexity
/// O(l) for l lines.
fn continuation(lines: &[String], count: usize, topic: &str) -> Option<String> {
    let said: Vec<&str> = lines
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();
    let from = said.len().saturating_sub(SO_FAR);
    let shown: Vec<String> = said
        .iter()
        .skip(from)
        .enumerate()
        .map(|(n, line)| {
            format!(
                "{}. {}",
                from + n + 1,
                line.chars().take(120).collect::<String>()
            )
        })
        .collect();
    if shown.is_empty() {
        return None;
    }
    let about: String = topic.split_whitespace().collect::<Vec<_>>().join(" ");
    let about = if about.is_empty() {
        String::new()
    } else {
        format!(
            "The video is about: {}\n",
            about.chars().take(300).collect::<String>()
        )
    };
    Some(format!(
        "Continue this short video. {about}Here are its lines so far, in order:\n{}\n\nWrite the {count} \
         next scene(s) that follow straight on from the last line, in the same language, tone and \
         story. Do not repeat or summarise what is already said. Write only new scenes.",
        shown.join("\n")
    ))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use crate::director::{assembly_in, parts_in};

    use sanggar_ad::raster::Picture;

    use super::*;
    use crate::tools::{read_marks, read_times};

    #[test]
    fn a_continuation_tells_the_agent_the_lines_so_far_and_how_many_to_add() {
        let lines: Vec<String> = ["Satu.", "  ", "Dua.", &"x".repeat(300)]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        let told = continuation(&lines, 2, "  Nabi   Nuh ").unwrap();
        assert!(
            told.contains("1. Satu.\n2. Dua.\n3. xxx"),
            "blank lines skipped, in order"
        );
        assert!(told.contains("Write the 2 next"));
        assert!(
            told.contains("The video is about: Nabi Nuh\n"),
            "the topic is kept, tidied"
        );
        assert!(!continuation(&lines, 1, "").unwrap().contains("is about"));
        assert!(!told.contains(&"x".repeat(121)), "a long line is cut");
        assert!(continuation(&["  ".to_owned()], 1, "").is_none());
        let many: Vec<String> = (1..=30).map(|n| format!("line {n}.")).collect();
        let told = continuation(&many, 1, "").unwrap();
        assert!(told.contains("11. line 11.") && !told.contains("10. line 10."));
        assert!(
            told.chars().count() < 3000,
            "fits what the agent may be sent"
        );
    }

    #[test]
    fn asking_for_the_next_lines_needs_words_and_a_sensible_count() {
        let root = home("next-lines");
        let explainers = Explainers::new(&root, Arc::new(Fake::default()), (72, 128));
        let said = ["Halo.".to_owned()];
        assert!(matches!(
            explainers.next_lines(&said, 0, ""),
            Err(Error::Invalid(_))
        ));
        assert!(matches!(
            explainers.next_lines(&said, 4, ""),
            Err(Error::Invalid(_))
        ));
        assert!(matches!(
            explainers.next_lines(&[], 1, ""),
            Err(Error::Invalid(_))
        ));
    }

    #[derive(Default)]
    struct Seen {
        spoken: Vec<Vec<String>>,
        mixed: usize,
        frames: usize,
        bytes: usize,
        jobs: Vec<String>,
        told: Vec<(String, String)>,
        corner: Vec<u8>,
        left: usize,
        carded: Vec<String>,
        deep: bool,
        verdicts: Vec<String>,
        looked: usize,
        builds: bool,
        scripts: Vec<String>,
        modular: bool,
        manifests: Vec<String>,
        scanned: usize,
    }

    #[derive(Default, Clone)]
    struct Fake(Arc<Mutex<Seen>>);

    struct Frames(Arc<Mutex<Seen>>, PathBuf);

    impl Encoder for Frames {
        fn frame(&mut self, rgba: &[u8]) -> Result<(), String> {
            let mut seen = self.0.lock().unwrap();
            seen.frames += 1;
            seen.bytes = rgba.len();
            seen.corner = rgba.get(..4).unwrap_or_default().to_vec();
            Ok(())
        }
        fn finish(self: Box<Self>) -> Result<(), String> {
            std::fs::write(&self.1, b"film").map_err(|e| e.to_string())
        }
    }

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
            out: &Path,
        ) -> Result<Box<dyn Encoder>, String> {
            Ok(Box::new(Frames(self.0.clone(), out.to_path_buf())))
        }
        fn resize(&self, _: &Path, _: u32, _: bool, _: &Path) -> Result<(), String> {
            Err("not here".into())
        }
        fn narrate(&self, _: &str, _: &str, _: &Path, _: &Path) -> Result<(), String> {
            Err("not here".into())
        }
        fn can_shape(&self) -> bool {
            true
        }
        fn end_card(&self, film: &Path, words: &str, out: &Path) -> Result<(), String> {
            self.0.lock().unwrap().carded.push(words.to_owned());
            std::fs::copy(film, out)
                .map(|_| ())
                .map_err(|e| e.to_string())
        }
        fn shape(&self, picture: &Path, out: &Path) -> Result<(), String> {
            assert!(picture.is_file(), "the picture was drawn first");
            std::fs::write(out, "ply\n").map_err(|e| e.to_string())
        }
        fn join(&self, _: &[PathBuf], _: &Path, _: &Path) -> Result<(), String> {
            Err("not here".into())
        }
        fn speak_lines(
            &self,
            lines: &[String],
            _: &str,
            out: &Path,
        ) -> Result<Vec<(f64, f64)>, String> {
            self.0.lock().unwrap().spoken.push(lines.to_vec());
            std::fs::write(out, b"voice").map_err(|e| e.to_string())?;
            // Each line takes two seconds here.
            Ok((0..lines.len())
                .map(|n| (n as f64 * 2.0, n as f64 * 2.0 + 1.5))
                .collect())
        }
        fn stage(
            &self,
            job: &str,
            folder: &Path,
            frame: &mut dyn FnMut(&Path) -> Result<(), String>,
        ) -> Result<(), String> {
            self.0.lock().unwrap().jobs.push(job.to_owned());
            let asked: serde_json::Value = serde_json::from_str(job).map_err(|e| e.to_string())?;
            let side = |at: usize| asked["size"][at].as_u64().unwrap() as u32;
            // A blue picture stands in for the 3D render.
            let blue = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}"><rect width="{w}" height="{h}" fill="#0000ff"/></svg>"##,
                w = side(0),
                h = side(1)
            );
            let picture = crate::paint::png(&blue, (side(0), side(1)))?;
            for n in asked["frames"].as_array().unwrap() {
                let path = folder.join(format!("{n}.png"));
                std::fs::write(&path, &picture).map_err(|e| e.to_string())?;
                frame(&path)?;
                if path.exists() {
                    self.0.lock().unwrap().left += 1;
                }
            }
            Ok(())
        }
        fn deep(&self) -> bool {
            self.0.lock().unwrap().deep
        }
        fn scan(&self, photos: &Path, out: &Path) -> Result<(), String> {
            let count = std::fs::read_dir(photos)
                .map_err(|e| e.to_string())?
                .count();
            self.0.lock().unwrap().scanned = count;
            std::fs::write(out, "ply\n").map_err(|e| e.to_string())
        }
        fn photo(&self, picture: &Path, out: &Path) -> Result<(), String> {
            self.0.lock().unwrap().scanned =
                std::fs::read(picture).map_err(|e| e.to_string())?.len();
            std::fs::write(out, "ply\n").map_err(|e| e.to_string())
        }
        fn frames(&self, video: &Path, folder: &Path, count: usize) -> Result<usize, String> {
            let long = std::fs::read(video).map_err(|e| e.to_string())?.len() > 3;
            std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
            let made = if long { count } else { 2 };
            for i in 0..made {
                std::fs::write(folder.join(format!("f{i:04}.jpg")), "jpg")
                    .map_err(|e| e.to_string())?;
            }
            Ok(made)
        }
        fn assemble(&self, manifest: &Path, out: &Path) -> Result<(), String> {
            let text = std::fs::read_to_string(manifest).map_err(|e| e.to_string())?;
            self.0.lock().unwrap().manifests.push(text);
            std::fs::write(out, "ply\n").map_err(|e| e.to_string())
        }
        fn sculpt(&self, _: &str, out: &Path) -> Result<(), String> {
            if !self.0.lock().unwrap().builds {
                return Err("not here".into());
            }
            std::fs::write(out, "ply\n").map_err(|e| e.to_string())
        }
        fn views(&self, _: &Path, folder: &Path) -> Result<Vec<PathBuf>, String> {
            std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
            let one = folder.join("view0.png");
            std::fs::write(&one, "png").map_err(|e| e.to_string())?;
            Ok(vec![one])
        }
        fn look(
            &self,
            _: &str,
            _: &str,
            pictures: &[PathBuf],
            _: &Value,
        ) -> Result<String, String> {
            assert!(!pictures.is_empty(), "something to look at is sent");
            let mut seen = self.0.lock().unwrap();
            seen.looked += 1;
            if seen.verdicts.is_empty() {
                return Err("nothing to say".into());
            }
            Ok(seen.verdicts.remove(0))
        }
        fn write(&self, skill: &str, topic: &str, _: &Value) -> Result<String, String> {
            let told = (skill.to_owned(), topic.to_owned());
            self.0.lock().unwrap().told.push(told);
            if skill.contains("'modular'") {
                let on = self.0.lock().unwrap().modular;
                let part = |n: &str, how: &str, x: f64| {
                    json!({ "name": n, "how": how, "draw": "a part", "center": [x, 0.0, 0.3],
                        "size": [0.4, 0.2, 0.4] })
                };
                return Ok(json!({ "modular": on, "parts": if on {
                    vec![part("wheel", "photo", 0.5), part("fork", "photo", 0.2), part("frame", "script", -0.2)]
                } else { vec![] } })
                .to_string());
            }
            if skill.contains("Blender 4 Python") {
                self.0.lock().unwrap().scripts.push(topic.to_owned());
                return Ok(r#"{"code":"import bpy"}"#.to_owned());
            }
            if skill.contains("3D model out of basic shapes") {
                return Ok(r#"{"parts":[
                    {"shape":"cylinder","size":[6,6,90],"at":[0,0,45],"colour":[146,104,66],"tilt":0},
                    {"shape":"box","size":[40,12,14],"at":[0,0,97],"colour":[120,120,130],"tilt":0}]}"#
                    .to_owned());
            }
            if topic.contains("SHIPTEST") {
                let one = |line: &str| {
                    json!({ "line": line, "sign": "Kapal", "place": "desert", "entities": [
                        { "name": "kapal", "english": "ship", "kind": "object", "about": "a big ship",
                          "size_cm": 600, "count": 1, "role": "lead", "action": "appear" }] })
                };
                return Ok(
                    json!({ "scenes": [one("Kapal dibuat."), one("Kapal selesai.")] }).to_string(),
                );
            }
            if topic.contains("PALUTEST") {
                let one = |line: &str, name: &str, english: &str| {
                    json!({ "line": line, "sign": "Kerja", "place": "desert", "entities": [
                        { "name": name, "english": english, "kind": "object", "about": "a tool",
                          "count": 1, "role": "lead", "action": "bounce" }] })
                };
                return Ok(
                    json!({ "scenes": [one("Nuh menyalakan.", "lentera", "lantern"),
                    one("Lalu lagi.", "lentera", "lantern")] })
                    .to_string(),
                );
            }
            Ok(r#"{"scenes":[
                {"line":"Gaji habis?","sign":"Gaji","place":"room","things":[{"thing":"wallet","action":"shrink"}]},
                {"line":"Catat dulu.","sign":"Catat","place":"office","things":[{"thing":"book","action":"appear"}]}]}"#
                .to_owned())
        }
        fn mix(&self, _: &Path, _: &Path, out: &Path) -> Result<(), String> {
            self.0.lock().unwrap().mixed += 1;
            std::fs::write(out, b"mix").map_err(|e| e.to_string())
        }
    }

    fn home(name: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("sanggar-explain-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        path
    }

    fn two_lines() -> Explainer {
        Explainer {
            name: "Money".into(),
            template: "number".into(),
            lines: vec!["Pay later.".into(), "Pay late.".into()],
            labels: vec!["38%".into()],
            ..Explainer::default()
        }
    }

    fn finished(explainers: &Explainers, id: u32) -> Render {
        let begun = Instant::now();
        loop {
            match explainers.rendering(id) {
                Some(Render::Working(..)) => std::thread::sleep(Duration::from_millis(10)),
                Some(end) => return end,
                None => return Render::Failed("never started".into()),
            }
            assert!(begun.elapsed() < Duration::from_secs(120), "never finished");
        }
    }

    #[test]
    fn a_project_is_created_saved_and_listed() {
        let root = home("save");
        let explainers = Explainers::new(&root, Arc::new(Fake::default()), (72, 128));
        let id = explainers.create("Money").unwrap();
        assert_eq!(explainers.get(id).unwrap().template, "weight");
        assert!(explainers.get(id).unwrap().voice);
        explainers.save(id, &two_lines()).unwrap();
        assert_eq!(explainers.get(id).unwrap(), two_lines());
        assert_eq!(explainers.list().unwrap(), vec![(id, "Money".to_owned())]);
        let _ = std::fs::remove_dir_all(root);
    }

    fn on_stage() -> Explainer {
        Explainer {
            name: "Gold".into(),
            template: "stage".into(),
            lines: vec!["Dig here?".into(), "Not yet.".into()],
            labels: vec!["walk".into(), "dig".into()],
            signs: vec!["GOLD".into()],
            ..Explainer::default()
        }
    }

    #[test]
    fn a_stage_film_lays_the_words_over_rendered_frames() {
        let root = home("stage");
        let fake = Fake::default();
        let explainers = Explainers::new(&root, Arc::new(fake.clone()), (72, 128));
        let id = explainers.create("Gold").unwrap();
        explainers.save(id, &on_stage()).unwrap();
        explainers.render(id).unwrap();
        assert_eq!(finished(&explainers, id), Render::Done);
        let seen = fake.0.lock().unwrap();
        let job: serde_json::Value = serde_json::from_str(seen.jobs.first().unwrap()).unwrap();
        assert_eq!(job["scenes"][0]["kind"], "walk");
        assert_eq!(job["scenes"][1]["kind"], "dig");
        // The second scene begins where the first ends.
        assert_eq!(job["scenes"][0]["end"], job["scenes"][1]["start"]);
        assert_eq!(seen.frames, job["frames"].as_array().unwrap().len());
        assert_eq!(seen.bytes, 72 * 128 * 4);
        assert_eq!(seen.corner, vec![0, 0, 255, 255]);
        // Each rendered picture is removed once it is in the film.
        assert_eq!(seen.left, 0);
        drop(seen);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_still_of_a_scene_is_rendered_once() {
        let root = home("still");
        let fake = Fake::default();
        let explainers = Explainers::new(&root, Arc::new(fake.clone()), (72, 128));
        let id = explainers.create("Gold").unwrap();
        explainers.save(id, &on_stage()).unwrap();
        assert!(explainers.preview(id, 0).unwrap().starts_with(b"\x89PNG"));
        assert!(explainers.preview(id, 0).unwrap().starts_with(b"\x89PNG"));
        assert_eq!(fake.0.lock().unwrap().jobs.len(), 1);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_line_needs_a_scene_that_exists() {
        let root = home("noscene");
        let explainers = Explainers::new(&root, Arc::new(Fake::default()), (72, 128));
        let id = explainers.create("Gold").unwrap();
        for labels in [vec!["walk"], vec!["walk", "volcano"]] {
            let asked = Explainer {
                labels: labels.into_iter().map(str::to_owned).collect(),
                ..on_stage()
            };
            explainers.save(id, &asked).unwrap();
            assert!(matches!(explainers.render(id), Err(Error::Invalid(_))));
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_thing_is_made_from_a_drawn_picture_when_pictures_can_be_had() {
        let root = home("shaped");
        let picture = root.join("picture.png");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(&picture, "png").unwrap();
        let fake = Fake::default();
        let explainers =
            Explainers::new(&root.join("explainers"), Arc::new(fake.clone()), (72, 128))
                .drawing_with(Arc::new(move |_| Ok(picture.clone())));
        let draft = explainers.direct("PALUTEST hammer story").unwrap();
        let made = &draft.recipes["c_lantern"];
        assert_eq!(made.mesh.as_deref(), Some("c_lantern.ply"));
        assert!(made.parts.is_empty(), "a mesh stands in for parts");
        assert!(root.join("assets/c_lantern.ply").is_file());
        let asked = fake
            .0
            .lock()
            .unwrap()
            .told
            .iter()
            .any(|(s, _)| s.contains("3D model out of basic shapes"));
        assert!(!asked, "the agent is not asked to build it from shapes");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_real_thing_the_catalog_has_is_shaped_too_when_it_can_be_and_not_otherwise() {
        let root = home("universal");
        std::fs::create_dir_all(&root).unwrap();
        let picture = root.join("picture.png");
        std::fs::write(&picture, "png").unwrap();
        let plain = Explainers::new(&root.join("a"), Arc::new(Fake::default()), (72, 128));
        let draft = plain.direct("SHIPTEST").unwrap();
        assert!(
            draft.recipes.is_empty(),
            "no pictures, so the catalog's ship"
        );
        assert_eq!(draft.shots[0].things[0].thing, "ship");
        let fake = Fake::default();
        let shaping = Explainers::new(&root.join("b"), Arc::new(fake.clone()), (72, 128))
            .drawing_with(Arc::new(move |_| Ok(picture.clone())));
        let draft = shaping.direct("SHIPTEST").unwrap();
        let (name, made) = draft.recipes.iter().next().unwrap();
        assert_eq!(made.mesh.as_deref(), Some(format!("{name}.ply").as_str()));
        assert_eq!(made.size_cm, 600, "the agent's real size travels with it");
        assert_eq!(
            &draft.shots[0].things[0].thing, name,
            "it stands before the catalog"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_capable_agent_looks_at_the_mesh_and_may_have_it_drawn_again_before_it_is_kept() {
        let root = home("appraised");
        std::fs::create_dir_all(&root).unwrap();
        let picture = root.join("picture.png");
        std::fs::write(&picture, "png").unwrap();
        let fake = Fake::default();
        {
            let mut seen = fake.0.lock().unwrap();
            seen.deep = true;
            seen.verdicts = vec![
                r#"{"verdict":"redraw","flaw":"flat","fix":"three-quarter view, solid hull"}"#
                    .into(),
                r#"{"verdict":"keep","flaw":"","fix":""}"#.into(),
            ];
        }
        let prompts = Arc::new(Mutex::new(Vec::<String>::new()));
        let asked = prompts.clone();
        let shaping = Explainers::new(&root.join("a"), Arc::new(fake.clone()), (72, 128))
            .drawing_with(Arc::new(move |prompt: &str| {
                asked.lock().unwrap().push(prompt.to_owned());
                Ok(picture.clone())
            }));
        let draft = shaping.direct("SHIPTEST").unwrap();
        assert!(
            draft.recipes.values().any(|r| r.mesh.is_some()),
            "the second mesh is kept"
        );
        let drawn = prompts.lock().unwrap().clone();
        let ship: Vec<_> = drawn.iter().filter(|p| !p.contains("backdrop")).collect();
        assert!(ship.len() >= 2, "drawn again: {drawn:?}");
        assert!(
            ship.iter().any(|p| p.contains("solid hull")),
            "the agent's fix is in the next drawing"
        );
        assert_eq!(fake.0.lock().unwrap().looked, 2);
        let notes = std::fs::read_dir(root.join("reviews")).unwrap().count();
        assert_eq!(notes, 1, "what it said is kept for the person to read");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_mesh_the_agent_keeps_finding_wanting_is_not_kept_at_all() {
        let root = home("refused");
        std::fs::create_dir_all(&root).unwrap();
        let picture = root.join("picture.png");
        std::fs::write(&picture, "png").unwrap();
        let fake = Fake::default();
        {
            let mut seen = fake.0.lock().unwrap();
            seen.deep = true;
            seen.verdicts = vec![r#"{"verdict":"redraw","flaw":"blob","fix":"solid"}"#.into(); 3];
        }
        let shaping = Explainers::new(&root.join("a"), Arc::new(fake.clone()), (72, 128))
            .drawing_with(Arc::new(move |_| Ok(picture.clone())));
        let draft = shaping.direct("SHIPTEST").unwrap();
        assert!(
            !draft.recipes.values().any(|r| r.mesh.is_some()),
            "three redraws and still a blob: no mesh stands"
        );
        assert_eq!(fake.0.lock().unwrap().looked, 3);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_made_object_is_scripted_looked_at_and_fixed_before_it_is_kept() {
        let root = home("scripted");
        std::fs::create_dir_all(&root).unwrap();
        let fake = Fake::default();
        {
            let mut seen = fake.0.lock().unwrap();
            seen.deep = true;
            seen.builds = true;
            seen.verdicts = vec![
                r#"{"verdict":"redraw","flaw":"the handle floats","fix":"lengthen the shaft"}"#
                    .into(),
                r#"{"verdict":"keep","flaw":"","fix":""}"#.into(),
            ];
        }
        let drawn = Arc::new(Mutex::new(0usize));
        let counted = drawn.clone();
        let explainers = Explainers::new(&root.join("a"), Arc::new(fake.clone()), (72, 128))
            .drawing_with(Arc::new(move |_| {
                *counted.lock().unwrap() += 1;
                Err("no picture".into())
            }));
        let draft = explainers.direct("SHIPTEST").unwrap();
        assert!(
            draft.recipes.values().any(|r| r.mesh.is_some()),
            "the second script is kept"
        );
        let seen = fake.0.lock().unwrap();
        assert_eq!(
            seen.scripts.len(),
            2,
            "written, then written again after the review"
        );
        assert!(seen.scripts[1].contains("the handle floats"));
        assert!(seen.scripts[1].contains("lengthen the shaft"));
        assert_eq!(seen.looked, 2);
        assert_eq!(*drawn.lock().unwrap(), 0, "no picture was needed");
        drop(seen);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_small_local_agent_builds_nothing_from_scripts() {
        let root = home("unscripted");
        std::fs::create_dir_all(&root).unwrap();
        let fake = Fake::default();
        fake.0.lock().unwrap().builds = true;
        let explainers = Explainers::new(&root.join("a"), Arc::new(fake.clone()), (72, 128));
        let _ = explainers.direct("SHIPTEST").unwrap();
        assert!(fake.0.lock().unwrap().scripts.is_empty());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_machine_is_built_from_parts_that_are_checked_fitted_judged_and_moved() {
        let root = home("modular");
        std::fs::create_dir_all(&root).unwrap();
        let picture = root.join("picture.png");
        std::fs::write(&picture, "png").unwrap();
        let fake = Fake::default();
        {
            let mut seen = fake.0.lock().unwrap();
            seen.deep = true;
            seen.builds = true;
            seen.modular = true;
            seen.verdicts = vec![
                r#"{"verdict":"redraw","flaw":"the whole object","fix":"the part alone"}"#.into(),
                r#"{"verdict":"keep","flaw":"","fix":""}"#.into(),
                r#"{"verdict":"keep","flaw":"","fix":""}"#.into(),
                r#"{"verdict":"redraw","flaw":"wheel too small","moves":[{"name":"wheel","center":[0.5,0,0.4],"size":[0.8,0.2,0.8]}]}"#.into(),
                r#"{"verdict":"keep","flaw":"","moves":[]}"#.into(),
            ];
        }
        let drawn = Arc::new(Mutex::new(Vec::<String>::new()));
        let kept = drawn.clone();
        let explainers = Explainers::new(&root.join("a"), Arc::new(fake.clone()), (72, 128))
            .drawing_with(Arc::new(move |prompt: &str| {
                kept.lock().unwrap().push(prompt.to_owned());
                Ok(picture.clone())
            }));
        let draft = explainers.direct("SHIPTEST").unwrap();
        assert!(
            draft.recipes.values().any(|r| r.mesh.is_some()),
            "the assembly is kept"
        );
        let seen = fake.0.lock().unwrap();
        assert_eq!(seen.manifests.len(), 2, "fitted, moved, fitted again");
        assert!(seen.manifests[0].contains("\"remap\":true"));
        assert!(
            seen.manifests[1].contains("0.8"),
            "the agent's move was applied"
        );
        assert_eq!(
            seen.scripts.len(),
            1,
            "the frame has no picture, it is a script"
        );
        let prompts = drawn.lock().unwrap();
        assert!(
            prompts.iter().any(|p| p.contains("the part alone")),
            "the first picture was drawn again with the agent's fix: {prompts:?}"
        );
        drop(seen);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn parts_and_moves_are_read_with_care() {
        let said = json!({ "modular": true, "parts": [
            { "name": "Front Wheel!", "how": "photo", "draw": "d", "center": [0, 0, 0.3], "size": [0.5, 0.2, 0.5] },
            { "name": "b", "how": "script", "draw": "d", "center": [0, 0, 0], "size": [1, 1, 1] },
            { "name": "c", "how": "photo", "draw": "d", "center": [0, 0, 0], "size": [1, 1, 1] }] })
        .to_string();
        let (modular, parts) = parts_in(&said).unwrap();
        assert!(modular && parts.len() == 3);
        assert_eq!(parts[0].name, "rontheel", "only a to z, 0 to 9 and _ stay");
        assert!(parts[0].photo && !parts[1].photo);
        assert_eq!(
            parts_in(r#"{"modular":false,"parts":[]}"#),
            Some((false, vec![]))
        );
        let few = json!({ "modular": true, "parts": [] }).to_string();
        assert_eq!(parts_in(&few), None, "too few parts");
        let flat = said.replace("[0.5,0.2,0.5]", "[0.0,0.2,0.5]");
        assert_eq!(parts_in(&flat), None, "a part with no size");
        let moves = r#"{"verdict":"redraw","flaw":"x","moves":[{"name":"a","center":[1,2,3],"size":[1,1,1]},{"name":"b","center":[1,2],"size":[1,1,1]}]}"#;
        let (verdict, _, moved) = assembly_in(moves).unwrap();
        assert_eq!(verdict, Verdict::Redraw);
        assert_eq!(moved.len(), 1, "a move that cannot be read is left out");
    }

    #[test]
    fn photographs_taken_all_around_an_object_are_made_into_a_kept_shape() {
        let root = home("scanned");
        let photos = root.join("photos");
        std::fs::create_dir_all(&photos).unwrap();
        let fake = Fake::default();
        let explainers =
            Explainers::new(&root.join("explainers"), Arc::new(fake.clone()), (72, 128));
        let words = || vec!["bike".to_owned()];
        assert!(
            explainers
                .keep_scan("c_bike", words(), 200, &photos)
                .is_err(),
            "no photographs"
        );
        for i in 0..25 {
            std::fs::write(photos.join(format!("{i}.JPG")), "jpg").unwrap();
        }
        std::fs::write(photos.join("notes.txt"), "not a photograph").unwrap();
        assert!(
            explainers.keep_scan("bike", words(), 200, &photos).is_err(),
            "bad name"
        );
        assert!(
            explainers.keep_scan("c_bike", words(), 2, &photos).is_err(),
            "bad size"
        );
        explainers
            .keep_scan("c_bike", words(), 200, &photos)
            .unwrap();
        assert_eq!(
            fake.0.lock().unwrap().scanned,
            25,
            "only the photographs went to the scan"
        );
        assert!(root.join("assets/c_bike.ply").is_file());
        assert!(
            explainers
                .keep_scan("c_bike", words(), 200, &root.join("none"))
                .is_err()
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn one_picture_makes_a_shape_and_a_bad_request_makes_nothing() {
        let root = home("photo3d");
        std::fs::create_dir_all(&root).unwrap();
        let fake = Fake::default();
        let explainers =
            Explainers::new(&root.join("explainers"), Arc::new(fake.clone()), (72, 128));
        let words = || vec!["vase".to_owned()];
        assert!(explainers.keep_photo("c_vase", words(), 30, b"").is_err());
        assert!(explainers.keep_photo("vase", words(), 30, b"png").is_err());
        assert!(explainers.keep_photo("c_vase", words(), 1, b"png").is_err());
        assert!(!root.join("assets/c_vase.ply").exists(), "nothing was kept");
        explainers
            .keep_photo("c_vase", words(), 30, b"picture")
            .unwrap();
        assert_eq!(
            fake.0.lock().unwrap().scanned,
            7,
            "the model saw the picture"
        );
        assert!(root.join("assets/c_vase.ply").is_file());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_video_turned_around_an_object_is_cut_into_pictures_and_scanned() {
        let root = home("scanvideo");
        std::fs::create_dir_all(&root).unwrap();
        let fake = Fake::default();
        let explainers =
            Explainers::new(&root.join("explainers"), Arc::new(fake.clone()), (72, 128));
        let words = || vec!["bike".to_owned()];
        assert!(
            explainers
                .keep_scan_video("c_bike", words(), 200, b"")
                .is_err()
        );
        assert!(
            explainers
                .keep_scan_video("bike", words(), 200, b"video")
                .is_err()
        );
        let why = explainers
            .keep_scan_video("c_bike", words(), 200, b"v")
            .unwrap_err();
        assert!(why.contains("usable pictures"), "{why}");
        assert!(!root.join("assets/c_bike.ply").exists(), "nothing was kept");
        explainers
            .keep_scan_video("c_bike", words(), 200, b"a long enough video")
            .unwrap();
        assert_eq!(fake.0.lock().unwrap().scanned, SCAN_FRAMES);
        assert!(root.join("assets/c_bike.ply").is_file());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_small_local_agent_is_not_asked_to_look_and_its_first_mesh_stands() {
        let root = home("unappraised");
        std::fs::create_dir_all(&root).unwrap();
        let picture = root.join("picture.png");
        std::fs::write(&picture, "png").unwrap();
        let fake = Fake::default();
        let shaping = Explainers::new(&root.join("a"), Arc::new(fake.clone()), (72, 128))
            .drawing_with(Arc::new(move |_| Ok(picture.clone())));
        let draft = shaping.direct("SHIPTEST").unwrap();
        assert!(draft.recipes.values().any(|r| r.mesh.is_some()));
        assert_eq!(fake.0.lock().unwrap().looked, 0);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_verdict_is_read_and_one_that_cannot_be_read_is_none() {
        let said = r#"{"verdict":"redraw","flaw":"flat","fix":"solid"}"#;
        assert_eq!(
            appraisal_in(said),
            Some((Verdict::Redraw, "flat".into(), "solid".into()))
        );
        assert_eq!(appraisal_in(r#"{"verdict":"maybe"}"#), None);
        assert_eq!(appraisal_in("nope"), None);
        assert!(APPRAISE_TASK.contains("Picture 1"));
        assert!(appraisal_schema()["properties"]["verdict"]["enum"].is_array());
    }

    #[test]
    fn a_thing_the_catalog_lacks_is_built_once_kept_and_sent_to_the_3d_program() {
        let root = home("built");
        let fake = Fake::default();
        let explainers =
            Explainers::new(&root.join("explainers"), Arc::new(fake.clone()), (72, 128));
        let draft = explainers.direct("PALUTEST hammer story").unwrap();
        let first = draft.shots.first().unwrap();
        assert_eq!(
            first.things.first().map(|p| p.thing.as_str()),
            Some("c_lantern")
        );
        assert!(
            draft.recipes.contains_key("c_lantern"),
            "its recipe travels with the draft"
        );
        assert!(draft.wanted.is_empty(), "nothing is left as words");
        assert_eq!(
            draft.signs.first().map(String::as_str),
            Some("Kerja"),
            "the sign is the agent's, not a label"
        );
        assert!(
            root.join("assets/c_lantern.json").exists(),
            "kept for the next film"
        );
        let models = fake
            .0
            .lock()
            .unwrap()
            .told
            .iter()
            .filter(|(s, _)| s.contains("3D model out of basic shapes"))
            .count();
        assert_eq!(models, 1, "one model for a thing that two scenes use");
        explainers.direct("PALUTEST again").unwrap();
        let models = fake
            .0
            .lock()
            .unwrap()
            .told
            .iter()
            .filter(|(s, _)| s.contains("3D model out of basic shapes"))
            .count();
        assert_eq!(models, 1, "the library answers the second time");
        // The scene sent to Blender carries the recipe, and drops a built name it has none for.
        let id = explainers.create("Lentera").unwrap();
        let mut film = Explainer {
            template: "stage".into(),
            lines: draft.lines.clone(),
            signs: draft.signs.clone(),
            shots: draft.shots.clone(),
            labels: draft.lines.iter().map(|_| "compose".to_owned()).collect(),
            recipes: draft.recipes.clone(),
            ..Explainer::default()
        };
        let scene = scene_of(&film, 0).unwrap();
        assert!(
            scene["custom"]["c_lantern"]["parts"]
                .as_array()
                .is_some_and(|p| p.len() == 2)
        );
        assert_eq!(scene["things"][0]["thing"], "c_lantern");
        film.recipes.clear();
        let bare = scene_of(&film, 0).unwrap();
        assert_eq!(
            bare["things"].as_array().map(Vec::len),
            Some(0),
            "no recipe, no thing"
        );
        let _ = id;
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_film_with_an_unsafe_recipe_is_refused_and_kept_things_are_found_by_word() {
        let root = home("unsafe");
        let explainers = Explainers::new(
            &root.join("explainers"),
            Arc::new(Fake::default()),
            (72, 128),
        );
        explainers.direct("PALUTEST x").unwrap();
        let found = explainers.built_in("Nuh membawa lentera.");
        assert_eq!(found.keys().collect::<Vec<_>>(), ["c_lantern"]);
        assert!(explainers.built_in("Nuh menanam pohon.").is_empty());
        let id = explainers.create("Lentera").unwrap();
        let mut film = on_stage();
        film.recipes = found.clone();
        assert!(explainers.save(id, &film).is_ok());
        let mut wild = found.clone();
        if let Some(r) = wild.get_mut("c_lantern") {
            r.parts[0].size = [9000, 1, 1];
        }
        film.recipes = wild;
        assert!(matches!(explainers.save(id, &film), Err(Error::Invalid(_))));
        film.recipes = Recipes::from([("hammer".to_owned(), found["c_lantern"].clone())]);
        assert!(
            matches!(explainers.save(id, &film), Err(Error::Invalid(_))),
            "a name must be `c_…`"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_agent_drafts_a_film_that_can_be_made() {
        let root = home("direct");
        let fake = Fake::default();
        let explainers =
            Explainers::new(&root.join("explainers"), Arc::new(fake.clone()), (72, 128));
        std::fs::create_dir_all(root.join("skills")).unwrap();
        std::fs::write(root.join("skills/mine.md"), "ALWAYS MENTION CATS").unwrap();
        assert!(matches!(explainers.direct("x"), Err(Error::Invalid(_))));
        // A topic is short; the brief of a later part is longer and has its own limit.
        let long = "a long brief ".repeat(100);
        assert!(matches!(explainers.direct(&long), Err(Error::Invalid(_))));
        assert!(matches!(
            explainers.continue_story(&"x".repeat(3001)),
            Err(Error::Invalid(_))
        ));
        let other = Explainers::new(&root.join("other"), Arc::new(Fake::default()), (72, 128));
        assert!(other.continue_story(&long).is_ok());
        let draft = explainers.direct(" kenapa gaji cepat habis ").unwrap();
        let id = explainers.create("Gaji").unwrap();
        let film = Explainer {
            name: "Gaji".into(),
            template: "stage".into(),
            labels: vec!["compose".into(), "compose".into()],
            lines: draft.lines.clone(),
            signs: draft.signs.clone(),
            shots: draft.shots.clone(),
            ..Explainer::default()
        };
        explainers.save(id, &film).unwrap();
        // Two scenes made of different parts have two different stills.
        explainers.preview(id, 0).unwrap();
        explainers.preview(id, 1).unwrap();
        assert_eq!(fake.0.lock().unwrap().jobs.len(), 2);
        explainers.render(id).unwrap();
        assert_eq!(finished(&explainers, id), Render::Done);
        let seen = fake.0.lock().unwrap();
        let (skill, topic) = seen.told.first().unwrap();
        assert!(skill.contains("ALWAYS MENTION CATS"));
        assert_eq!(topic, "kenapa gaji cepat habis");
        let job: Value = serde_json::from_str(seen.jobs.last().unwrap()).unwrap();
        assert_eq!(job["scenes"][0]["place"], "room");
        assert_eq!(job["scenes"][1]["things"][0]["thing"], "book");
        drop(seen);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn what_could_not_be_drawn_is_refused() {
        let root = home("refuse");
        let explainers = Explainers::new(&root, Arc::new(Fake::default()), (72, 128));
        let id = explainers.create("x").unwrap();
        for broken in [
            Explainer {
                template: "opera".into(),
                ..two_lines()
            },
            Explainer {
                lines: vec!["a".into(); 9],
                ..two_lines()
            },
            Explainer {
                lines: vec!["a".repeat(121)],
                ..two_lines()
            },
            Explainer {
                labels: vec!["a".repeat(25)],
                ..two_lines()
            },
        ] {
            assert!(matches!(
                explainers.save(id, &broken),
                Err(Error::Invalid(_))
            ));
        }
        // A draft may be unfinished, but a film may not be made of it.
        let draft = Explainer {
            lines: vec!["only one".into()],
            ..two_lines()
        };
        explainers.save(id, &draft).unwrap();
        assert!(matches!(explainers.render(id), Err(Error::Invalid(_))));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_silent_film_is_drawn_frame_by_frame() {
        let root = home("silent");
        let fake = Fake::default();
        let explainers = Explainers::new(&root, Arc::new(fake.clone()), (72, 128));
        let id = explainers.create("x").unwrap();
        explainers.save(id, &two_lines()).unwrap();
        explainers.render(id).unwrap();
        assert_eq!(finished(&explainers, id), Render::Done);
        assert!(explainers.video(id).is_some());
        let seen = fake.0.lock().unwrap();
        // Two lines of 1.2 s, the quiet around them, at 30 frames a second.
        assert_eq!(seen.frames, 112);
        assert_eq!(seen.bytes, 72 * 128 * 4);
        assert!(seen.spoken.is_empty() && seen.mixed == 0);
        drop(seen);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_spoken_film_lasts_as_long_as_its_voice_and_speaks_only_once() {
        let root = home("voice");
        let fake = Fake::default();
        let explainers = Explainers::new(&root, Arc::new(fake.clone()), (72, 128));
        let id = explainers.create("x").unwrap();
        let spoken = Explainer {
            voice: true,
            ..two_lines()
        };
        explainers.save(id, &spoken).unwrap();
        for music in [false, true] {
            explainers
                .save(
                    id,
                    &Explainer {
                        music,
                        ..spoken.clone()
                    },
                )
                .unwrap();
            fake.0.lock().unwrap().frames = 0;
            explainers.render(id).unwrap();
            assert_eq!(finished(&explainers, id), Render::Done);
            // The second line ends at 3.5 s, half a second later in the mix, and 0.8 s of rest.
            assert_eq!(fake.0.lock().unwrap().frames, 144);
        }
        let seen = fake.0.lock().unwrap();
        assert_eq!(seen.spoken.len(), 1);
        assert_eq!(seen.mixed, 2);
        drop(seen);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_film_never_outlives_the_words_it_was_made_from() {
        let root = home("stale");
        let explainers = Explainers::new(&root, Arc::new(Fake::default()), (72, 128));
        let id = explainers.create("x").unwrap();
        explainers.save(id, &two_lines()).unwrap();
        explainers.render(id).unwrap();
        assert_eq!(finished(&explainers, id), Render::Done);
        explainers.save(id, &two_lines()).unwrap();
        assert!(explainers.video(id).is_some(), "nothing changed");
        let renamed = Explainer {
            name: "Other name".into(),
            ..two_lines()
        };
        explainers.save(id, &renamed).unwrap();
        assert!(
            explainers.video(id).is_some(),
            "a name is not in the picture"
        );
        let rewritten = Explainer {
            lines: vec!["Changed.".into(), "Pay late.".into()],
            ..two_lines()
        };
        explainers.save(id, &rewritten).unwrap();
        assert!(explainers.video(id).is_none());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_line_can_be_looked_at_before_the_film_is_made() {
        let root = home("look");
        let explainers = Explainers::new(&root, Arc::new(Fake::default()), (72, 128));
        let id = explainers.create("x").unwrap();
        explainers.save(id, &two_lines()).unwrap();
        assert!(explainers.preview(id, 1).unwrap().starts_with(b"\x89PNG"));
        assert!(matches!(explainers.preview(id, 7), Err(Error::Missing)));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn heard_words_are_read_after_the_line_times() {
        let noted = "0.000 1.500 0.000:0 0.700:0.5\n1.850 3.000\n";
        assert_eq!(read_times(noted), Some(vec![(0.0, 1.5), (1.85, 3.0)]));
        assert_eq!(
            read_marks(noted),
            vec![vec![(0.0, 0.0), (0.7, 0.5)], Vec::new()]
        );
        // A mark that makes no sense is left out rather than believed.
        assert_eq!(
            read_marks("0 1 x:y 0.5:2 0.4:0.3\n"),
            vec![vec![(0.4, 0.3)]]
        );
    }

    #[test]
    fn line_times_are_read_from_the_voice_program() {
        assert_eq!(
            read_times("0.000 1.500\n1.850 3.000\n"),
            Some(vec![(0.0, 1.5), (1.85, 3.0)])
        );
        assert_eq!(read_times("0.0\n"), None);
        assert_eq!(read_times("2 1\n"), None);
        assert_eq!(read_times(""), None);
    }

    #[test]
    fn a_stage_film_ends_on_its_card_only_when_it_has_one() {
        let root = home("card");
        let fake = Fake::default();
        let explainers = Explainers::new(&root, Arc::new(fake.clone()), (72, 128));
        let id = explainers.create("Gold").unwrap();
        explainers.save(id, &on_stage()).unwrap();
        explainers.render(id).unwrap();
        assert_eq!(finished(&explainers, id), Render::Done);
        assert!(fake.0.lock().unwrap().carded.is_empty());
        let mut with = on_stage();
        with.card = "Patience finds gold".into();
        explainers.save(id, &with).unwrap();
        explainers.render(id).unwrap();
        assert_eq!(finished(&explainers, id), Render::Done);
        assert_eq!(
            fake.0.lock().unwrap().carded,
            vec!["Patience finds gold".to_owned()]
        );
        let mut long = on_stage();
        long.card = "x".repeat(81);
        assert!(explainers.save(id, &long).is_err());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_capable_agent_plans_then_writes_then_reviews_twice_and_a_small_one_writes_once() {
        let root = home("deep");
        let fake = Fake::default();
        let explainers = Explainers::new(&root, Arc::new(fake.clone()), (72, 128));
        explainers.direct("SHIPTEST").unwrap();
        assert_eq!(fake.0.lock().unwrap().told.len(), 1);
        fake.0.lock().unwrap().told.clear();
        fake.0.lock().unwrap().deep = true;
        let draft = explainers.direct("SHIPTEST").unwrap();
        assert_eq!(draft.lines.len(), 2);
        let told = fake.0.lock().unwrap().told.clone();
        assert_eq!(told.len(), 4, "plan, draft, two reviews");
        assert_eq!(told[0].0, PLAN_TASK);
        assert!(told[1].1.contains("Follow this plan"));
        for review in &told[2..] {
            assert!(review.0.contains(REVIEW_TASK));
            assert!(review.1.contains("Draft: ") && review.1.contains("Plan: "));
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_person_waiting_can_read_each_step_of_the_agent() {
        let root = home("steps");
        let fake = Fake::default();
        let explainers = Explainers::new(&root, Arc::new(fake.clone()), (72, 128));
        let before = explainers.writing_steps();
        assert_eq!(before["working"], false);
        assert_eq!(before["steps"].as_array().unwrap().len(), 0);
        fake.0.lock().unwrap().deep = true;
        explainers.direct("SHIPTEST").unwrap();
        let after = explainers.writing_steps();
        assert_eq!(after["working"], false, "the draft is over");
        let said: Vec<&str> = after["steps"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["what"].as_str().unwrap())
            .collect();
        assert!(said[0].starts_with("Planning"), "{said:?}");
        assert!(said[1].starts_with("Writing"), "{said:?}");
        assert!(
            said[2].contains("(1 of 2)") && said[3].contains("(2 of 2)"),
            "{said:?}"
        );
        assert!(said.last().unwrap().starts_with("Done"), "{said:?}");
        // A second draft starts its own list.
        fake.0.lock().unwrap().deep = false;
        explainers.direct("SHIPTEST").unwrap();
        assert_eq!(
            explainers.writing_steps()["steps"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_backdrop_is_painted_once_and_set_behind_every_scene() {
        let root = home("backdrop");
        let fake = Fake::default();
        let calls = Arc::new(Mutex::new(Vec::<String>::new()));
        let (seen, file) = (calls.clone(), root.join("paint.png"));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(&file, b"png").unwrap();
        let drawer: Drawer = Arc::new(move |prompt: &str| {
            seen.lock().unwrap().push(prompt.to_owned());
            Ok(file.clone())
        });
        let explainers =
            Explainers::new(&root, Arc::new(fake.clone()), (72, 128)).drawing_with(drawer);
        let id = explainers.create("Gold").unwrap();
        let mut one = on_stage();
        one.backdrop = "a bright showroom".into();
        explainers.save(id, &one).unwrap();
        for _ in 0..2 {
            explainers.render(id).unwrap();
            assert_eq!(finished(&explainers, id), Render::Done);
        }
        assert_eq!(calls.lock().unwrap().len(), 1);
        assert!(calls.lock().unwrap()[0].starts_with("a bright showroom"));
        let seen = fake.0.lock().unwrap();
        let job: serde_json::Value = serde_json::from_str(&seen.jobs[0]).unwrap();
        for scene in job["scenes"].as_array().unwrap() {
            assert!(
                scene["backdrop"]
                    .as_str()
                    .unwrap()
                    .ends_with("backdrop.png")
            );
        }
        drop(seen);
        one.backdrop = "x".repeat(MOST_BACKDROP + 1);
        assert!(explainers.save(id, &one).is_err());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_picture_given_is_kept_as_a_shape_that_lines_can_name() {
        let root = home("keep");
        let explainers = Explainers::new(&root, Arc::new(Fake::default()), (72, 128));
        assert!(explainers.keep_shape("bike", vec![], 200, b"png").is_err());
        assert!(explainers.keep_shape("c_bike", vec![], 200, b"").is_err());
        assert!(explainers.keep_shape("c_bike", vec![], 2, b"png").is_err());
        explainers
            .keep_shape("c_bike", vec!["bike".into(), "motor".into()], 210, b"png")
            .unwrap();
        let known = explainers.built_in("This motor is quick.");
        assert_eq!(known["c_bike"].size_cm, 210);
        let _ = std::fs::remove_dir_all(root);
    }
}
