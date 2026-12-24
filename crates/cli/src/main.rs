//! Headless generation, for end-to-end checks and benchmarks.

use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::{Duration, Instant};

use sanggar_api::mcp;
use sanggar_api::server::HttpRemote;
use sanggar_app::system::{free_memory, total_ram};
use sanggar_cli::args::{self, Args};
use sanggar_cli::{default_home, launch};
use sanggar_core::job::State;
use sanggar_core::queue::JobQueue;
use sanggar_engine::client::SdServer;
use sanggar_engine::profile::z_image_turbo_args;
use sanggar_engine::runner::{Host, Request, run};
use sanggar_engine::supervisor::{Launch, Supervisor};
use sanggar_media::file::write_atomically;
use sanggar_store::queue::SqliteQueue;
use serde_json::Value;

const PROMPT: &str = "A red scooter in front of a small coffee shop, morning light, photograph";

/// Below this share of free memory a run is likely to swap. A rule of thumb, not measured.
const LOW_MEMORY_PERCENT: u8 = 25;

/// Prints progress and writes the images.
struct Console {
    path: PathBuf,
    started: Instant,
    last: Option<State>,
}

impl Host for Console {
    /// Prints a state the first time it is seen; this tool never cancels.
    ///
    /// # Complexity
    /// O(1).
    fn wants_cancel(&mut self, state: State) -> bool {
        if self.last != Some(state) {
            say(&format!(
                "  {:6.1}s {state:?}",
                self.started.elapsed().as_secs_f32()
            ));
            self.last = Some(state);
        }
        false
    }

    /// Writes the first image.
    ///
    /// # Complexity
    /// O(n) in the image size.
    fn save(&mut self, images: &[Vec<u8>]) -> Result<(), String> {
        let image = images.first().ok_or("no image")?;
        write_atomically(&self.path, image).map_err(|e| e.to_string())
    }

    /// Half a second between polls.
    ///
    /// # Complexity
    /// O(1).
    fn pause(&mut self) {
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Writes one line; a closed terminal is not an error worth stopping for.
///
/// # Complexity
/// O(n) in the length of the line.
fn say(line: &str) {
    let _ = writeln!(io::stdout(), "{line}");
}

/// Queues `count` new images, then runs everything waiting, unfinished work first.
///
/// # Complexity
/// O(j p log n) for j jobs run, p polls per job and n jobs ever stored.
fn generate(args: Args) -> Result<(), String> {
    std::fs::create_dir_all(&args.out).map_err(|e| e.to_string())?;
    let launch = Launch {
        program: args.engine.clone(),
        args: z_image_turbo_args(&args.models, args.port),
        log: Some(args.out.join("engine.log")),
        pid_file: Some(args.out.join("engine.pid")),
        startup_timeout: Duration::from_secs(120),
    };
    let base = format!("http://127.0.0.1:{}", args.port);
    let mut engine = SdServer::new(
        &base,
        Supervisor::new(launch),
        total_ram().ok_or("cannot read the amount of memory")?,
    );
    if let Some(free) = free_memory()
        && free < LOW_MEMORY_PERCENT
    {
        say(&format!(
            "warning: only {free}% of memory is free; close other apps or expect a slow run"
        ));
    }
    let text = |e: sanggar_store::queue::Error| format!("{e:?}");
    let mut queue = SqliteQueue::open(&args.db).map_err(text)?;
    queue.recover().map_err(text)?;
    for seed in (42..).take(args.count as usize) {
        let request = Request {
            prompt: PROMPT.into(),
            width: args.size,
            height: args.size,
            steps: 8,
            seed,
            init: None,
            loras: Vec::new(),
            frames: 1,
        };
        queue.submit(&request).map_err(text)?;
    }
    let mut failures = 0;
    while let Some(id) = queue.start_next().map_err(text)? {
        let request = queue
            .request(id)
            .map_err(text)?
            .ok_or("a queued job has no request")?;
        let mut console = Console {
            path: args.out.join(format!("image-{}.png", id.get())),
            started: Instant::now(),
            last: None,
        };
        say(&format!("job {}", id.get()));
        let end = run(&mut queue, id, &request, &mut engine, &mut console).map_err(text)?;
        say(&format!(
            "  {:6.1}s {end:?} (engine pid {:?})",
            console.started.elapsed().as_secs_f32(),
            engine.pid()
        ));
        failures += u32::from(end != State::Done);
    }
    if failures == 0 {
        Ok(())
    } else {
        Err(format!("{failures} job(s) did not finish"))
    }
}

/// Runs the studio and its page until the process is stopped.
///
/// # Complexity
/// O(1) to start.
fn serve(options: args::Serve) -> Result<(), String> {
    let launched = launch(&options.home, options.engine, options.port)?;
    let url = launched.url;
    say(&format!("Sanggar is at {url}"));
    if options.open {
        Command::new("/usr/bin/open")
            .arg(&url)
            .status()
            .map_err(|e| e.to_string())?;
    }
    loop {
        std::thread::park();
    }
}

/// Speaks MCP on standard input and output, one message per line.
///
/// # Complexity
/// O(m) for m messages, each as [`mcp::respond`] costs.
fn speak_mcp() -> Result<(), String> {
    let home = default_home().ok_or("no home folder")?;
    let mut output = io::stdout();
    for line in io::stdin().lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        // Read the access file each time: the studio may have been restarted.
        let mut remote = Lazy(home.join("api.json"));
        if let Some(answer) = mcp::respond(&line, &mut remote) {
            writeln!(output, "{answer}").map_err(|e| e.to_string())?;
            output.flush().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Connects only when a tool needs the studio, so that MCP starts without it.
struct Lazy(PathBuf);

impl mcp::Remote for Lazy {
    /// Connects and calls.
    ///
    /// # Complexity
    /// O(n) in the sizes of request and answer.
    fn call(&mut self, method: &str, path: &str, body: &Value) -> Result<(u16, Value), String> {
        HttpRemote::from_access(&self.0)?.call(method, path, body)
    }

    /// Waits a second between polls.
    ///
    /// # Complexity
    /// O(1).
    fn pause(&mut self) {
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// `film direct "<request>" <out>`: the studio's agent (local, or the cloud one chosen in
/// `agent.json`) directs a film about the place in the request, then the cameras are planned
/// from the real map and `<out>/spec.json` is written.
///
/// # Complexity
/// O(1) calls besides the model and the map downloads, which dominate.
fn direct(args: &[String]) -> Result<String, String> {
    use sanggar_app::tools::{SystemTools, Tools};
    use sanggar_film::osm_plan::{
        PLACE_SKILL, directed, direction_schema, director_skill, map_facts, place_schema,
    };
    let word = |i: usize| {
        args.get(i)
            .ok_or("usage: film direct \"<request>\" <out> [--radius m]")
    };
    let (request, out) = (&request_read(word(1)?)?, PathBuf::from(word(2)?));
    let home = default_home().ok_or("no studio folder: set SANGGAR_HOME")?;
    let tools = SystemTools::find(&home);
    let ask = |skill: &str, topic: &str, schema: &Value| -> Result<Value, String> {
        let raw = tools.write(skill, topic, schema)?;
        serde_json::from_str(&raw).map_err(|e| format!("the agent's answer: {e}"))
    };
    let first = ask(PLACE_SKILL, &format!("Request: {request}"), &place_schema())?;
    let place = first
        .get("place")
        .and_then(Value::as_str)
        .ok_or("the agent named no place")?;
    let cache = args
        .iter()
        .position(|a| a == "--osm")
        .and_then(|i| args.get(i + 1))
        .map_or_else(sanggar_film::cli::default_osm, PathBuf::from);
    let kind = first.get("kind").and_then(Value::as_str).unwrap_or("place");
    sanggar_film::steps::say(&format!(
        "The request is read as {}: {place}",
        if kind == "news" {
            "a news report, told at its place"
        } else {
            "a film about a place"
        }
    ));
    let area = serde_json::json!({"query": place, "radius": 350.0});
    let scene =
        sanggar_film::osm::area_scene(&area, &cache.join("data"), &mut sanggar_film::osm::http)?;
    let facts = map_facts(&scene);
    let count = |key: &str| scene.get(key).and_then(Value::as_array).map_or(0, Vec::len);
    sanggar_film::steps::say(&format!(
        "The map of the place is read: {} buildings, {} roads, {} named places",
        count("buildings"),
        count("roads"),
        count("landmarks")
    ));
    // What the library holds is said, so a thing is asked for again by its very name.
    let library = home.join("objects");
    let held = sanggar_film::models::library_names(&library);
    let topic = format!(
        "Request: {request}\nPlace: {place}\nWhat the map holds: {facts}\nWhat the studio's \
         library already holds: {}",
        if held.is_empty() {
            "nothing yet".to_owned()
        } else {
            held.join("; ")
        }
    );
    // A news report is told by the reporter at its place; anything else by the guide.
    let skill = director_skill(kind);
    sanggar_film::steps::say("The director writes the shots and lists what must be built");
    let mut direction = directed(&ask(skill, &topic, &direction_schema())?, place, kind)?;
    // The same loop as for stories: what a sentence names must be in its picture. Sentences
    // that name what this film cannot show go back to the model once, with the reason.
    // A news sentence is a fact of the report and is never rewritten to fit the picture.
    let unshown = if kind == "news" {
        Vec::new()
    } else {
        sanggar_film::osm_plan::unshown_notes(&direction, &scene)
    };
    if !unshown.is_empty() {
        let again = format!(
            "{topic}\nYour earlier answer: {direction}\nRewrite it. These sentences name things \
             the picture cannot show; say something the view does show instead:\n{}",
            unshown.join("\n")
        );
        direction = directed(&ask(skill, &again, &direction_schema())?, place, kind)?;
    }
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let listed = |key: &str| direction.get(key).and_then(Value::as_array);
    sanggar_film::steps::say(&format!(
        "The director wrote {} shots and asks for: {}",
        listed("shots").map_or(0, Vec::len),
        listed("objects")
            .into_iter()
            .flatten()
            .filter_map(|o| o.get("name").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join(", ")
    ));
    // Every object the director asked for is built once and kept in the studio's library.
    for wanted in direction
        .get("objects")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let text = |key: &str| wanted.get(key).and_then(Value::as_str).unwrap_or("");
        // Held already under that name, unless its card is due to be made again.
        let folder = sanggar_film::models::library_find(&library, text("name"))
            .unwrap_or_else(|| library.join(sanggar_film::cli::object_slug(text("name"))));
        let fresh = std::fs::read_to_string(folder.join("object.json"))
            .ok()
            .and_then(|card| serde_json::from_str::<Value>(&card).ok())
            .is_some_and(|card| !sanggar_film::models::is_stale(&card));
        if text("name").trim().is_empty() {
            continue;
        }
        if fresh {
            sanggar_film::steps::say(&format!(
                "'{}': already in the studio's library",
                text("name")
            ));
            continue;
        }
        sanggar_film::steps::say(&format!(
            "'{}': looking for a ready-made model, on this Mac and on Sketchfab",
            text("name")
        ));
        let what = format!("{} ({})", text("name"), text("looks"));
        // Where a named building stands, so its street photographs can be found.
        let at = scene
            .get("landmarks")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .find(|l| {
                text("place") == "landmark"
                    && l.get("name")
                        .and_then(Value::as_str)
                        .is_some_and(|n| n.to_lowercase().contains(&text("name").to_lowercase()))
            })
            .and_then(|l| {
                let part = |i: usize| l.get("at")?.get(i)?.as_f64();
                let origin = |k: &str| scene.get("origin")?.get(k)?.as_f64();
                let (lat0, lon0) = (origin("lat")?, origin("lon")?);
                Some(format!(
                    "{},{}",
                    lat0 + part(1)? / 111_320.0,
                    lon0 + part(0)? / (111_320.0 * lat0.to_radians().cos())
                ))
            });
        let asked = [
            "object",
            &what,
            &folder.display().to_string(),
            "--as",
            text("place"),
            "--name",
            text("name"),
            "--where",
            place,
            if at.is_some() { "--at" } else { "--no-place" },
            at.as_deref().unwrap_or(""),
        ]
        .map(str::to_owned);
        match object(&asked) {
            Ok(done) => {
                let card = std::fs::read_to_string(folder.join("object.json"))
                    .ok()
                    .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                    .unwrap_or(Value::Null);
                sanggar_film::steps::say(&format!(
                    "'{}': {}",
                    text("name"),
                    outcome_line(&done, &card)
                ));
            }
            Err(why) => {
                sanggar_film::steps::say(&format!("'{}' was not built: {why}", text("name")));
                writeln!(
                    io::stderr(),
                    "object '{}' was not built: {why}",
                    text("name")
                )
                .map_err(|e| e.to_string())?;
            }
        }
    }
    let file = out.join("direction.json");
    std::fs::write(&file, direction.to_string()).map_err(|e| e.to_string())?;
    sanggar_film::steps::say("Everything is put in its place on the map, and the layout checked");
    let mut place = vec![
        "place".to_owned(),
        file.display().to_string(),
        out.display().to_string(),
        "--objects".to_owned(),
        library.display().to_string(),
    ];
    place.extend(args.iter().skip(3).cloned());
    let placed = sanggar_film::cli::run(&place)?;
    // Where a report is staged is worth a line to whoever waits.
    let planned: Value = std::fs::read_to_string(out.join("spec.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    for note in planned
        .get("notes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|note| note.starts_with("the event is staged"))
    {
        sanggar_film::steps::say(&format!("  {note}"));
    }
    Ok(placed)
}

/// The request as the director is given it: when it holds a link, the report at the link is
/// read and written out under the person's own words ([`sanggar_film::report`]). A link that
/// cannot be read stops the film, unless the person's own words say enough without it.
///
/// # Complexity
/// O(n) in the page; the network dominates.
fn request_read(request: &str) -> Result<String, String> {
    use sanggar_film::{report, steps};
    let Some(link) = report::link_in(request) else {
        return Ok(request.to_owned());
    };
    steps::say("The link in the request is opened and the report read");
    match report::read(link, &mut report::fetch) {
        Ok((found, said)) => {
            steps::say(&format!(
                "  the report is read: \"{}\", {} paragraphs",
                found.title,
                found.paragraphs.len()
            ));
            Ok(report::with_report(request, &said).unwrap_or_else(|| request.to_owned()))
        }
        Err(why) if report::enough_without(request) => {
            steps::say(&format!(
                "  the report could not be read ({why}): the film is made from your own words"
            ));
            Ok(report::own_words(request))
        }
        Err(why) => Err(format!(
            "the report at the link could not be read ({why}). Paste its text instead of the link."
        )),
    }
}

/// What became of an object, as one line for the person who waits. A thing the studio drew
/// says whether its review passed, from its `card`; a ready-made one says the first line of
/// what `film object` answered, with a long path shortened to the name of its file.
///
/// # Complexity
/// O(n) in the answer.
fn outcome_line(done: &str, card: &Value) -> String {
    if card.get("source").and_then(Value::as_str) == Some("recipe") {
        let score = card.get("score").and_then(Value::as_u64).unwrap_or(0);
        return if card.get("good") == Some(&Value::Bool(true)) {
            format!("drawn by the studio, and its review passed ({score} of 100)")
        } else {
            format!(
                "drawn by the studio, but its review did not pass ({score} of 100, {} \
                 needed): the film shows a rough stand-in",
                sanggar_film::recipe::PASSES
            )
        };
    }
    let first = done.lines().next().unwrap_or("").trim();
    match first.rsplit_once(": ") {
        Some((what, path)) if path.starts_with('/') => {
            let file = Path::new(path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            format!("{what} ({file})")
        }
        _ => first.to_owned(),
    }
}

/// The studio's assets folder: the Kenney and Quaternius packs live in it.
///
/// # Complexity
/// O(1).
fn assets_folder() -> PathBuf {
    std::env::var("SANGGAR_ASSETS").map_or_else(
        |_| {
            PathBuf::from(std::env::var("HOME").unwrap_or_default())
                .join("Documents/Projects_/sanggar-assets")
        },
        PathBuf::from,
    )
}

/// The thing an object is made for: what it is and how it looks, the name it is kept under,
/// where it stands, and the place the film is set in.
struct Wanted<'a> {
    /// The thing and its looks, as the director wrote them.
    what: &'a str,
    /// The name on its card.
    called: &'a str,
    /// Where it stands: `landmark`, `roadside` or `kerb`.
    place: &'a str,
    /// The place the film is set in, empty when not known.
    film: &'a str,
}

/// A ready-made model that may be chosen: one of the packs on this Mac, or one on Sketchfab.
enum Candidate {
    /// A model file of the Kenney and Quaternius packs.
    Pack(PathBuf),
    /// A model that can be downloaded.
    Sketchfab(sanggar_film::models::Model),
}

impl Candidate {
    /// What the agent is told beside the picture: where the model is from and what it is
    /// called there, in plain letters only, since a title is written by a stranger.
    ///
    /// # Complexity
    /// O(n) in the name.
    fn label(&self) -> String {
        let plain = |name: &str| -> String {
            name.chars()
                .map(|c| if c.is_alphanumeric() { c } else { ' ' })
                .take(60)
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        };
        match self {
            Self::Pack(file) => format!(
                "from the packs on this Mac: {}",
                plain(file.file_stem().and_then(|s| s.to_str()).unwrap_or(""))
            ),
            Self::Sketchfab(model) => {
                format!(
                    "from Sketchfab: {}, {} faces",
                    plain(&model.name),
                    model.faces
                )
            }
        }
    }
}

/// The size of a thing in metres as the agent knows it, `None` when it gave none.
///
/// # Complexity
/// O(1) besides the model call.
fn size_of(
    tools: &sanggar_app::tools::SystemTools,
    what: &str,
) -> Result<Option<[f64; 3]>, String> {
    use sanggar_app::tools::Tools;
    use sanggar_film::models;
    let raw = tools.write(
        models::SIZE_SKILL,
        &format!("Thing: {what}"),
        &models::size_schema(),
    )?;
    let said: Value = serde_json::from_str(&raw).map_err(|e| format!("the agent's answer: {e}"))?;
    Ok(models::clean_size(&said))
}

/// Puts a model of the packs into `out` with its card. `fit` says how sure the choice is: a
/// model that was only the closest of its kind is marked so on its card.
///
/// # Complexity
/// O(t) for the t files of the pack's textures.
fn keep_pack_model(
    file: &Path,
    out: &Path,
    wanted: &Wanted,
    size: [f64; 3],
    fit: Option<&str>,
) -> Result<(), String> {
    use sanggar_film::models;
    models::copy_pack_model(file, out)?;
    let from = models::Origin {
        source: "model pack",
        page: "",
        licence: "CC0",
        author: "",
    };
    let mut card = models::card(wanted.called, wanted.place, "model.glb", size, from);
    if let (Some(fit), Some(fields)) = (fit, card.as_object_mut()) {
        fields.insert("fit".to_owned(), serde_json::json!(fit));
    }
    std::fs::write(out.join("object.json"), card.to_string()).map_err(|e| e.to_string())
}

/// Looks for a ready-made model of the thing. The packs on this Mac are asked first, by file
/// name: a name that is exactly the thing is used at once. Otherwise the pictures of the packs'
/// nearest models and the thumbnails of what Sketchfab finds (searched in English, in words the
/// agent writes) are looked at together, and the one that is the thing, in the film's look, is
/// copied into `out` with its card (`object.json`). `None` when nothing fits; a pack model of
/// the right kind is then left in `spare` for the case that drawing the thing fails too.
///
/// # Complexity
/// O(n + s · r + t): one question over n file names, s searches of r results, one look at t
/// pictures and at most one download.
fn ready_made(
    tools: &sanggar_app::tools::SystemTools,
    home: &Path,
    wanted: &Wanted,
    out: &Path,
    notes: &mut Vec<Value>,
    spare: &mut Option<PathBuf>,
) -> Result<Option<String>, String> {
    use sanggar_app::tools::Tools;
    use sanggar_film::{models, recipe};
    let what = wanted.what;
    let ask = |raw: Result<String, String>| -> Result<Value, String> {
        serde_json::from_str(&raw?).map_err(|e| format!("the agent's answer: {e}"))
    };
    let score_of = |pick: &Value| pick.get("score").and_then(Value::as_u64).unwrap_or(0);
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let mut shown: Vec<(PathBuf, Candidate)> = Vec::new();

    // The packs: a text question over the file names.
    let files = models::pack_files(&assets_folder());
    if !files.is_empty() {
        let names: Vec<String> = files
            .iter()
            .enumerate()
            .map(|(i, f)| {
                format!(
                    "{i} {}",
                    f.file_stem().and_then(|s| s.to_str()).unwrap_or("")
                )
            })
            .collect();
        let topic = format!("Thing: {what}\nModels:\n{}", names.join("\n"));
        let pick = ask(tools.write(models::PACK_SKILL, &topic, &models::pack_schema()))?;
        let named = models::pack_candidates(&pick, files.len());
        let best = named.first().and_then(|n| files.get(*n));
        if let Some(file) = best.filter(|_| score_of(&pick) >= models::PACK_SCORE)
            && let Some(size) = size_of(tools, what)?
        {
            keep_pack_model(file, out, wanted, size, None)?;
            return Ok(Some(format!(
                "ready-made model from the packs: {}",
                file.display()
            )));
        }
        if score_of(&pick) >= models::SPARE_SCORE {
            *spare = best.cloned();
        }
        notes.push(serde_json::json!({"packs": pick}));
        // What the packs show of the models that were named, for the look below.
        shown.extend(
            named
                .iter()
                .filter_map(|n| files.get(*n))
                .filter_map(|file| {
                    Some((models::pack_preview(file)?, Candidate::Pack(file.clone())))
                })
                .take(3),
        );
    }

    // Sketchfab: searched in the words the agent writes, in English.
    match sanggar_film::keys::secret_at(home, &["SKETCHFAB_TOKEN", "sketchfab_key"]) {
        None => notes.push(
            serde_json::json!({"sketchfab": "no token: put one in cloud.env as SKETCHFAB_TOKEN"}),
        ),
        Some(key) => {
            let written = ask(tools.write(
                models::SEARCH_SKILL,
                &format!("Thing: {what}"),
                &models::search_schema(),
            ))
            .unwrap_or(Value::Null);
            let searches = models::clean_searches(&written, what);
            match models::search_sketchfab(&key, &searches, out, 9) {
                Ok(found) => {
                    sanggar_film::steps::say(&format!(
                        "  Sketchfab was searched for {}: {} models to look at",
                        searches.join(", "),
                        found.len()
                    ));
                    notes.push(
                        serde_json::json!({"sketchfab_searches": searches, "found": found.len()}),
                    );
                    shown.extend(
                        found
                            .into_iter()
                            .map(|(model, file)| (file, Candidate::Sketchfab(model))),
                    );
                }
                Err(why) => notes.push(serde_json::json!({"sketchfab": why})),
            }
        }
    }
    if shown.is_empty() {
        return Ok(None);
    }

    // One look at all of them, the packs' own pictures beside the thumbnails.
    let pictures: Vec<PathBuf> = shown.iter().map(|(file, _)| file.clone()).collect();
    let listed: Vec<String> = shown
        .iter()
        .enumerate()
        .map(|(i, (_, candidate))| format!("{i} {}", candidate.label()))
        .collect();
    let topic = format!(
        "Thing: {what}\nFilm place: {}\nCandidates:\n{}",
        wanted.film,
        listed.join("\n")
    );
    let pick = ask(tools.look(
        models::MODEL_PICK_SKILL,
        &topic,
        &pictures,
        &recipe::pick_schema(),
    ))?;
    let chosen = recipe::passing(&pick, shown.len())
        .filter(|_| score_of(&pick) >= models::MODEL_SCORE)
        .and_then(|n| shown.get(n));
    sanggar_film::steps::say(&format!(
        "  {} pictures of models were looked at: {}. {}",
        shown.len(),
        chosen.map_or_else(
            || "none is the thing".to_owned(),
            |(_, candidate)| format!("chosen, {}", candidate.label())
        ),
        pick.get("why").and_then(Value::as_str).unwrap_or("")
    ));
    notes.push(serde_json::json!({"models": pick, "candidates": listed}));
    let Some((_, candidate)) = chosen else {
        return Ok(None);
    };
    let Some(size) = size_of(tools, what)? else {
        return Ok(None);
    };
    match candidate {
        Candidate::Pack(file) => {
            keep_pack_model(file, out, wanted, size, None)?;
            Ok(Some(format!(
                "ready-made model from the packs, chosen by its picture: {}",
                file.display()
            )))
        }
        Candidate::Sketchfab(model) => {
            let file = models::download_sketchfab(&key_for_download(home)?, &model.uid, out)?;
            let relative = file
                .strip_prefix(out)
                .unwrap_or(&file)
                .display()
                .to_string();
            let from = models::Origin {
                source: "sketchfab",
                page: &model.page,
                licence: &model.licence,
                author: &model.author,
            };
            let card = models::card(wanted.called, wanted.place, &relative, size, from);
            std::fs::write(out.join("object.json"), card.to_string()).map_err(|e| e.to_string())?;
            Ok(Some(format!(
                "ready-made model from Sketchfab: {} ({})",
                model.name, model.page
            )))
        }
    }
}

/// The Sketchfab key, for the download of a model that was found with it.
///
/// # Complexity
/// O(l) for l lines of `cloud.env`.
fn key_for_download(home: &Path) -> Result<String, String> {
    sanggar_film::keys::secret_at(home, &["SKETCHFAB_TOKEN", "sketchfab_key"])
        .ok_or_else(|| "no Sketchfab token".to_owned())
}

/// Gets one object for a film, cheapest source first: the studio's library, a ready-made model
/// ([`ready_made`]), and only then a thing drawn by hand, the way a ring is made: find a picture
/// of it (searched first; drawn by the studio when none found is good enough; or given with
/// `--ref`), have the agent write its recipe, build and render it, then let the agent look at
/// the renders beside the reference and correct the recipe, a few rounds at most. The best
/// round is kept, and when even that one does not pass its review a pack model of the right
/// kind takes its place, if the packs have one.
///
/// # Complexity
/// O(r) rounds of one model call and one Blender run each.
fn object(args: &[String]) -> Result<String, String> {
    use sanggar_app::tools::{SystemTools, Tools};
    use sanggar_film::recipe;
    let word = |i: usize| {
        args.get(i).ok_or(
            "usage: film object \"<what>\" <out> [--ref picture] [--rounds n] [--server url]",
        )
    };
    let after = |flag: &str| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
    };
    let (what, out) = (word(1)?, PathBuf::from(word(2)?));
    let rounds = after("--rounds")
        .and_then(|n| n.parse::<usize>().ok())
        .unwrap_or(3)
        .min(6);
    let home = default_home().ok_or("no studio folder: set SANGGAR_HOME")?;
    let tools = SystemTools::find(&home);
    let mut notes: Vec<Value> = Vec::new();
    let ask = |raw: Result<String, String>| -> Result<Value, String> {
        serde_json::from_str(&raw?).map_err(|e| format!("the agent's answer: {e}"))
    };

    // 0. The ladder: a model the studio has, then a ready-made one, before anything is drawn.
    let source = match after("--source") {
        Some(word) => sanggar_film::models::Source::parse(word)
            .ok_or("--source is one of: auto, library, models, recipe")?,
        None => sanggar_film::models::Source::Auto,
    };
    let place_as = after("--as").map_or("kerb", String::as_str);
    let called = after("--name")
        .cloned()
        .unwrap_or_else(|| recipe::search_words(what));
    let wanted = Wanted {
        what,
        called: &called,
        place: place_as,
        film: after("--where").map_or("", String::as_str),
    };
    // The library answers for a thing of that very name, unless its card is due to be made
    // again: not judged good, and made under older rules than today's.
    if source.library()
        && let Some(held) = sanggar_film::models::library_find(&home.join("objects"), &called)
        && std::fs::read_to_string(held.join("object.json"))
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .is_some_and(|card| !sanggar_film::models::is_stale(&card))
    {
        return Ok(format!("already in the library: {}", held.display()));
    }
    if source == sanggar_film::models::Source::Library {
        return Err("nothing of that name in the library".to_owned());
    }
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let mut spare: Option<PathBuf> = None;
    if source.ready_made() {
        match ready_made(&tools, &home, &wanted, &out, &mut notes, &mut spare) {
            Ok(Some(done)) => return Ok(done),
            Ok(None) => notes.push(serde_json::json!({"ready_made": "none good enough"})),
            Err(why) => notes.push(serde_json::json!({"ready_made": why})),
        }
        if !source.recipe() {
            // Only ready-made models were asked for: the closest of the packs, if any.
            if let Some(file) = &spare
                && let Some(size) = size_of(&tools, what)?
            {
                keep_pack_model(file, &out, &wanted, size, Some(CLOSEST))?;
                return Ok(format!("{CLOSEST}: {}", file.display()));
            }
            let text = serde_json::to_string(&notes).unwrap_or_default();
            return Err(format!("no ready-made model fits: {text}"));
        }
    }

    // 1. The reference: given, found, or drawn.
    let mut reference: Option<PathBuf> = after("--ref").map(PathBuf::from);
    if reference.is_some() {
        notes.push(serde_json::json!({"reference": "given"}));
    } else {
        // A building with a known place is first looked for in street photographs of that
        // very spot, then in the picture search.
        let spot = after("--at").and_then(|at| {
            let (lat, lon) = at.split_once(',')?;
            Some((
                lat.trim().parse::<f64>().ok()?,
                lon.trim().parse::<f64>().ok()?,
            ))
        });
        let key = sanggar_film::keys::secret_at(&home, &["MAPILLARY_TOKEN", "mappiliary_key"]);
        let mut found = match (spot, key) {
            (Some(spot), Some(key)) => recipe::find_street_photos(&key, spot, &out, 6)
                .unwrap_or_else(|why| {
                    notes.push(serde_json::json!({"street": why}));
                    Vec::new()
                }),
            _ => Vec::new(),
        };
        notes.push(serde_json::json!({"street_photographs": found.len()}));
        found.extend(
            recipe::find_references(what, &out, 4).unwrap_or_else(|why| {
                notes.push(serde_json::json!({"search": why}));
                Vec::new()
            }),
        );
        if found.is_empty() {
            notes.push(serde_json::json!({"search": "no photograph found"}));
        }
        let files: Vec<PathBuf> = found.iter().map(|(file, _)| file.clone()).collect();
        if !files.is_empty() {
            let topic = format!("Object: {what}\nCandidates: {}", files.len());
            if let Ok(pick) =
                ask(tools.look(recipe::PICK_SKILL, &topic, &files, &recipe::pick_schema()))
            {
                // A partial view of a named place is still that place. A partial view of
                // anything else is another thing of its kind, with its own country's words on
                // it, and is not built from.
                let score = pick.get("score").and_then(Value::as_u64).unwrap_or(0);
                let chosen = recipe::passing(&pick, files.len())
                    .filter(|_| recipe::reference_serves(score, place_as == "landmark"))
                    .and_then(|n| found.get(n));
                notes.push(serde_json::json!({"reference": match (chosen.is_some(), score) {
                        (true, score) if score >= recipe::GOOD_ENOUGH => "found",
                        (true, _) => "found, a partial view",
                        _ => "none found good enough",
                    },
                    "pick": pick, "page": chosen.map(|(_, f)| f.page.clone()), "licence": chosen.map(|(_, f)| f.licence.clone())}));
                reference = chosen.map(|(file, _)| file.clone());
            }
        }
    }
    if reference.is_none() {
        let server = after("--server").map_or("http://127.0.0.1:18788", String::as_str);
        let token = std::fs::read_to_string(home.join("api.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| v.get("token")?.as_str().map(str::to_owned))
            .unwrap_or_default();
        let drawn = out.join("drawn.png");
        match recipe::draw_reference(server, &token, what, &drawn) {
            Ok(()) => {
                notes.push(serde_json::json!({"reference": "drawn by the picture model, not a photograph"}));
                reference = Some(drawn);
            }
            Err(why) => notes.push(serde_json::json!({"reference": "none", "why": why})),
        }
    }

    // 2. The recipe, then rounds of build, look, correct.
    sanggar_film::steps::say(&format!(
        "  no ready-made model fits: it is drawn by the studio{}",
        if reference.is_some() {
            ", from a reference picture"
        } else {
            ""
        }
    ));
    let schema = recipe::recipe_schema();
    let set_in = if wanted.film.is_empty() {
        String::new()
    } else {
        format!("\nThe film is set in: {}", wanted.film)
    };
    let topic = format!("Object: {what}{set_in}");
    let first = match &reference {
        Some(picture) => tools
            .look(
                recipe::RECIPE_SKILL,
                &topic,
                std::slice::from_ref(picture),
                &schema,
            )
            .or_else(|_| tools.write(recipe::RECIPE_SKILL, &topic, &schema)),
        None => tools.write(recipe::RECIPE_SKILL, &topic, &schema),
    };
    let mut current = recipe::clean_recipe(&ask(first)?)?;
    let script =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../helpers/film/recipe_build.py");
    let blender = std::env::var("BLENDER")
        .unwrap_or_else(|_| "/Applications/Blender.app/Contents/MacOS/Blender".to_owned());
    let file = out.join("recipe.json");
    // The rounds as they were judged: (score, recipe, the folder of its renders).
    let mut judged: Vec<(u64, Value, PathBuf)> = Vec::new();
    let mut good = false;
    for round in 1..=rounds.max(1) {
        let text = serde_json::to_string_pretty(&current).map_err(|e| e.to_string())?;
        std::fs::write(&file, &text).map_err(|e| e.to_string())?;
        let views = out.join(format!("round{round}"));
        let ran = std::process::Command::new(&blender)
            .args(["-b", "--python"])
            .arg(&script)
            .arg("--")
            .arg(&file)
            .arg(&views)
            .output()
            .map_err(|e| format!("blender: {e}"))?;
        if !views.join("front.png").is_file() {
            return Err(format!(
                "the object was not rendered: {}",
                String::from_utf8_lossy(&ran.stderr)
            ));
        }
        let _ = std::fs::write(views.join("recipe.json"), &text);
        let mut pictures: Vec<PathBuf> = reference.iter().cloned().collect();
        pictures.extend(["front", "side", "above"].map(|v| views.join(format!("{v}.png"))));
        let measured = std::fs::read_to_string(views.join("measured.json")).unwrap_or_default();
        let topic = format!(
            "Object: {what}{set_in}\nReference picture given: {}\nMeasured as built: {measured}\nRecipe: {current}",
            reference.is_some()
        );
        let Ok(review) = ask(tools.look(
            recipe::REVIEW_SKILL,
            &topic,
            &pictures,
            &recipe::review_schema(),
        )) else {
            notes.push(
                serde_json::json!({"round": round, "review": "no agent that can see: not checked"}),
            );
            judged.push((0, current.clone(), views));
            break;
        };
        good = review.get("good").and_then(Value::as_bool) == Some(true);
        let score = recipe::review_score(&review);
        sanggar_film::steps::say(&format!(
            "  drawn by the studio, round {round}: scored {score} of 100{}",
            if good { ", nothing left to fix" } else { "" }
        ));
        notes.push(
            serde_json::json!({"round": round, "good": good, "score": score,
            "differences": review.get("differences")}),
        );
        judged.push((score, current.clone(), views));
        if good || round == rounds {
            break;
        }
        if let Some(better) = review
            .get("recipe")
            .and_then(|r| recipe::clean_recipe(r).ok())
        {
            current = better;
        }
    }
    // The round that was judged best is the one kept: a correction can make a thing worse.
    let kept = recipe::best_round(
        &judged
            .iter()
            .map(|(score, _, _)| *score)
            .collect::<Vec<_>>(),
    )
    .and_then(|n| judged.get(n));
    let score = kept.map_or(0, |(score, _, _)| *score);
    if let Some((_, best, _)) = kept {
        let text = serde_json::to_string_pretty(best).map_err(|e| e.to_string())?;
        std::fs::write(&file, text).map_err(|e| e.to_string())?;
    }
    good = good && kept.is_some_and(|(kept_score, _, _)| *kept_score >= recipe::PASSES);
    // When the thing drawn did not pass, a pack model of the right kind is the better picture.
    if !good
        && let Some(spare) = &spare
        && let Some(size) = size_of(&tools, what)?
    {
        keep_pack_model(spare, &out, &wanted, size, Some(CLOSEST))?;
        notes.push(serde_json::json!({"used": CLOSEST, "model": spare.display().to_string()}));
        let report = serde_json::json!({"object": what, "good": false, "notes": notes});
        std::fs::write(out.join("notes.json"), report.to_string()).map_err(|e| e.to_string())?;
        return Ok(format!("{CLOSEST}: {}\n{report}", spare.display()));
    }
    // What the library needs to know to place it: its name, where it stands, its size.
    let size = kept
        .and_then(|(_, _, views)| std::fs::read_to_string(views.join("measured.json")).ok())
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|m| m.get("size_m").cloned())
        .unwrap_or(Value::Null);
    let card = serde_json::json!({"name": called, "place": place_as, "size_m": size,
        "every_m": 22, "count": 2, "source": "recipe", "good": good, "score": score,
        "ladder": sanggar_film::models::LADDER});
    std::fs::write(out.join("object.json"), card.to_string()).map_err(|e| e.to_string())?;
    let report = serde_json::json!({"object": what, "good": good, "notes": notes});
    std::fs::write(out.join("notes.json"), report.to_string()).map_err(|e| e.to_string())?;
    Ok(format!("{}\n{report}", file.display()))
}

/// What a card says of a pack model that was not chosen as the thing itself but kept because
/// the thing drawn in its place did not pass its review.
const CLOSEST: &str = "the closest ready-made model of its kind";

/// Reviews and mends the colour of a rendered film: one frame of every shot is put in a contact
/// sheet, an agent that can see names what is wrong with the colour and gives a new grade, the
/// grade is tried on the same frames, and so on until it finds nothing wrong or the rounds are
/// spent. The grade is kept in `grade.json`, which `film assemble` applies, so no frame is
/// rendered again.
///
/// # Complexity
/// O(r) rounds of one look and one ffmpeg run each.
fn grade(args: &[String]) -> Result<String, String> {
    use sanggar_app::tools::{SystemTools, Tools};
    use sanggar_film::grade as colour;
    let out = PathBuf::from(args.get(1).ok_or("usage: film grade <out> [--rounds n]")?);
    let rounds = args
        .iter()
        .position(|a| a == "--rounds")
        .and_then(|i| args.get(i + 1))
        .and_then(|n| n.parse::<usize>().ok())
        .unwrap_or(3)
        .clamp(1, 5);
    let spec: Value = std::fs::read_to_string(out.join("resolved.json"))
        .map_err(|e| format!("{}: {e}", out.join("resolved.json").display()))
        .and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))?;
    let ids: Vec<String> = spec
        .get("shots")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|s| s.get("id")?.as_str().map(str::to_owned))
        .collect();
    let light = spec
        .pointer("/shots/0/light")
        .and_then(Value::as_str)
        .unwrap_or("golden");
    let frames = colour::middle_frames(&out, &ids);
    if frames.is_empty() {
        return Err("no rendered frames to grade: run film render first".to_owned());
    }
    let home = default_home().ok_or("no studio folder: set SANGGAR_HOME")?;
    let tools = SystemTools::find(&home);
    let folder = out.join("grade");
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    colour::sheet(
        &frames,
        &colour::Grade::default(),
        &folder.join("before.png"),
    )?;
    let measured = colour::measured(&frames);
    let mut current = std::fs::read_to_string(out.join("grade.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .map_or_else(colour::Grade::default, |v| colour::clean_grade(&v));
    let mut notes: Vec<Value> = Vec::new();
    let mut settled = false;
    for round in 1..=rounds {
        let sheet = folder.join(format!("round{round}.png"));
        colour::sheet(&frames, &current, &sheet)?;
        let topic = format!(
            "Light of the film: {light}\nThe grade applied in this picture: {}\nWhat the \
             frames measure before any grade (0 to 1):\n{measured}",
            colour::to_json(&current)
        );
        let raw = tools.look(
            colour::GRADE_SKILL,
            &topic,
            std::slice::from_ref(&sheet),
            &colour::review_schema(),
        )?;
        let answer: Value =
            serde_json::from_str(&raw).map_err(|e| format!("the colourist: {e}"))?;
        notes.push(serde_json::json!({"round": round, "shown": colour::to_json(&current), "answer": answer}));
        if answer.get("good") == Some(&Value::Bool(true)) {
            settled = true;
            break;
        }
        current = colour::clean_grade(answer.get("grade").unwrap_or(&Value::Null));
    }
    std::fs::write(
        out.join("grade.json"),
        colour::to_json(&current).to_string(),
    )
    .map_err(|e| e.to_string())?;
    colour::sheet(&frames, &current, &folder.join("after.png"))?;
    std::fs::write(
        folder.join("notes.json"),
        serde_json::to_string_pretty(&notes).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(format!(
        "{} after {} round(s); grade kept in {}, before and after in {}",
        if settled {
            "the colour is good"
        } else {
            "the rounds are spent"
        },
        notes.len(),
        out.join("grade.json").display(),
        folder.display()
    ))
}

/// Renders one still of each of `ids` into `folder`, through Blender.
///
/// # Complexity
/// O(s) stills; Blender dominates.
fn stills(out: &Path, folder: &Path, ids: &[String]) -> Result<Vec<PathBuf>, String> {
    let blender = std::env::var("BLENDER")
        .unwrap_or_else(|_| "/Applications/Blender.app/Contents/MacOS/Blender".to_owned());
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../helpers/film/render_spec.py");
    let done = std::process::Command::new(blender)
        .args(["-b", "--python"])
        .arg(script)
        .arg("--")
        .arg(out.join("resolved.json"))
        .arg(folder)
        .args(ids)
        .args(["--still", "--size", "540x960"])
        .output()
        .map_err(|e| format!("Blender did not start: {e}"))?;
    if !done.status.success() {
        return Err("Blender could not render the stills".to_owned());
    }
    Ok(ids
        .iter()
        .map(|id| folder.join(format!("{id}.png")))
        .collect())
}

/// Shoots every shot of a film again until it shows what its narration names: one still per
/// shot, an agent that can see judges the composition and answers camera moves, the moves are
/// applied to `resolved.json` (the first state is kept as `resolved.before-shoot.json`), and
/// only the shots that were not right are rendered again. The shots no move could mend are
/// listed with what the scene lacks.
///
/// # Complexity
/// O(r) rounds of one look and a render of the shots not yet right.
fn shoot(args: &[String]) -> Result<String, String> {
    use sanggar_app::tools::{SystemTools, Tools};
    use sanggar_film::shoot as camera;
    let out = PathBuf::from(args.get(1).ok_or("usage: film shoot <out> [--rounds n]")?);
    let rounds = args
        .iter()
        .position(|a| a == "--rounds")
        .and_then(|i| args.get(i + 1))
        .and_then(|n| n.parse::<usize>().ok())
        .unwrap_or(3)
        .clamp(1, 5);
    let path = out.join("resolved.json");
    let read = || -> Result<Value, String> {
        std::fs::read_to_string(&path)
            .map_err(|e| format!("{}: {e}", path.display()))
            .and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))
    };
    let mut spec = read()?;
    let first = out.join("resolved.before-shoot.json");
    if !first.exists() {
        std::fs::copy(&path, &first).map_err(|e| e.to_string())?;
    }
    let ids: Vec<String> = spec
        .get("shots")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|s| s.get("id")?.as_str().map(str::to_owned))
        .collect();
    let home = default_home().ok_or("no studio folder: set SANGGAR_HOME")?;
    let tools = SystemTools::find(&home);
    let folder = out.join("shoot");
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let mut again = ids.clone();
    let mut best: std::collections::HashMap<String, (i64, Value)> =
        std::collections::HashMap::new();
    let mut log: Vec<Value> = Vec::new();
    let mut open: Vec<Value> = Vec::new();
    for round in 1..=rounds {
        let round_folder = folder.join(format!("round{round}"));
        stills(&out, &round_folder, &again)?;
        // Every shot is shown each round, the ones not shot again with their last still.
        let pictures: Vec<PathBuf> = ids
            .iter()
            .map(|id| {
                let fresh = round_folder.join(format!("{id}.png"));
                if fresh.exists() {
                    fresh
                } else {
                    (1..round)
                        .rev()
                        .map(|r| folder.join(format!("round{r}/{id}.png")))
                        .find(|p| p.exists())
                        .unwrap_or(fresh)
                }
            })
            .collect();
        // One picture, one question: a shot cannot be skipped.
        let mut answers: Vec<(String, Value)> = Vec::new();
        for (id, picture) in ids.iter().zip(&pictures) {
            let shot = spec
                .get("shots")
                .and_then(Value::as_array)
                .and_then(|all| {
                    all.iter()
                        .find(|s| s.get("id").and_then(Value::as_str) == Some(id))
                })
                .cloned()
                .unwrap_or(Value::Null);
            let raw = tools.look(
                camera::SHOOT_SKILL,
                &camera::brief(&shot),
                std::slice::from_ref(picture),
                &camera::review_schema(),
            )?;
            let said: Value = serde_json::from_str(&raw)
                .map_err(|e| format!("the director of photography: {e}"))?;
            answers.push((id.clone(), said));
        }
        // What each shot looks like now is kept if it is the best so far.
        for (id, said) in &answers {
            let now = spec
                .get("shots")
                .and_then(Value::as_array)
                .and_then(|all| {
                    all.iter()
                        .find(|s| s.get("id").and_then(Value::as_str) == Some(id))
                })
                .and_then(|s| s.get("camera").cloned());
            let score = camera::score_of(said);
            if let Some(cam) = now
                && best.get(id).is_none_or(|(top, _)| score > *top)
            {
                best.insert(id.clone(), (score, cam));
            }
        }
        let with_id = |(id, said): &(String, Value)| {
            let mut item = said.clone();
            if let Some(fields) = item.as_object_mut() {
                fields.insert("id".to_owned(), serde_json::json!(id));
            }
            item
        };
        let answer: Vec<Value> = answers.iter().map(with_id).collect();
        open = answers
            .iter()
            .filter(|(_, s)| camera::score_of(s) < camera::GOOD)
            .map(with_id)
            .collect();
        log.push(serde_json::json!({"round": round, "answer": answer}));
        sanggar_film::steps::say(&format!(
            "  round {round}, every shot scored of 100: {}",
            answers
                .iter()
                .map(|(id, said)| format!("{id} {}", camera::score_of(said)))
                .collect::<Vec<_>>()
                .join(", ")
        ));
        // The last round only judges: a move that is not looked at again is not applied.
        let moves: Vec<(String, camera::Move)> = if round == rounds {
            Vec::new()
        } else {
            answers
                .iter()
                .filter_map(|(id, s)| Some((id.clone(), camera::move_for(s)?)))
                .collect()
        };
        if moves.is_empty() {
            again.clear();
            break;
        }
        again.clear();
        if let Some(shots) = spec.get_mut("shots").and_then(Value::as_array_mut) {
            for shot in shots {
                let id = shot
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let Some((_, by)) = moves.iter().find(|(m, _)| *m == id) else {
                    continue;
                };
                let moved = shot.get_mut("camera").is_some_and(|c| camera::apply(c, by));
                if moved {
                    again.push(id);
                }
            }
        }
        std::fs::write(
            &path,
            serde_json::to_string_pretty(&spec).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        if again.is_empty() {
            break;
        }
    }
    // The camera of the best-scoring try stays, which may be the one the shot began with.
    if let Some(shots) = spec.get_mut("shots").and_then(Value::as_array_mut) {
        for shot in shots {
            let id = shot
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            if let (Some((_, cam)), Some(fields)) = (best.get(&id), shot.as_object_mut()) {
                fields.insert("camera".to_owned(), cam.clone());
            }
        }
    }
    std::fs::write(
        &path,
        serde_json::to_string_pretty(&spec).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    std::fs::write(
        folder.join("notes.json"),
        serde_json::to_string_pretty(&log).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let left: Vec<String> = open
        .iter()
        .filter_map(|s| {
            Some(format!(
                "{}: {} {}",
                s.get("id")?.as_str()?,
                s.get("problem").and_then(Value::as_str).unwrap_or(""),
                s.get("fix_in_scene").and_then(Value::as_str).unwrap_or("")
            ))
        })
        .collect();
    Ok(if left.is_empty() {
        format!(
            "every shot shows what it names; notes in {}",
            folder.display()
        )
    } else {
        format!(
            "{} shot(s) still wrong after {} round(s):\n{}",
            left.len(),
            log.len(),
            left.join("\n")
        )
    })
}

/// The stages of `film make`, in order, as shown to whoever waits.
const STAGES: [&str; 6] = [
    "Directing the film and finding what it needs",
    "Fetching the map and recording the voice",
    "Checking every shot's composition",
    "Rendering the pictures",
    "Reviewing the colour",
    "Cutting the film",
];

/// Says how far `film make` has come, in `<out>/progress.json`, for a page or a tool to read.
///
/// # Complexity
/// O(1).
fn progress(out: &Path, state: &str, stage: usize, note: &str) {
    let _ = std::fs::create_dir_all(out);
    let line = serde_json::json!({
        "state": state, "stage": stage, "of": STAGES.len(),
        "what": STAGES.get(stage.saturating_sub(1)).copied().unwrap_or(""), "note": note,
    });
    let _ = std::fs::write(out.join("progress.json"), line.to_string());
}

/// What to say when a stage of the film broke the program itself: that it is a fault of the
/// studio, and what the program said as it broke.
///
/// # Complexity
/// O(n) in the message.
fn fault_words(fault: &(dyn std::any::Any + Send)) -> String {
    let said = fault
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| fault.downcast_ref::<String>().cloned())
        .unwrap_or_default();
    format!("a fault in the studio's own program, not in your request: {said}")
}

/// `film make "<request>" <out>`: the whole place film in one go: direct, place, resolve (the
/// voice of this Mac), shoot, render, grade and assemble. `<out>/progress.json` tells how far
/// it has come and `<out>/film.mp4` is the result.
///
/// # Complexity
/// O(s) shots; rendering dominates.
fn make(args: &[String]) -> Result<String, String> {
    let (request, out) = match (args.get(1), args.get(2)) {
        (Some(r), Some(o)) => (r.clone(), PathBuf::from(o)),
        _ => return Err("usage: film make \"<request>\" <out>".to_owned()),
    };
    let text = |s: &str| s.to_owned();
    let spec = out.join("spec.json").display().to_string();
    let folder = out.display().to_string();
    // What is being done is also said line by line, for the page that waits.
    let _ = std::fs::create_dir_all(&out);
    sanggar_film::steps::to(&out.join("steps.log"));
    let go = |stage: usize| -> Result<String, String> {
        progress(&out, "working", stage, "");
        sanggar_film::steps::say(&format!(
            "Step {stage} of {}: {}",
            STAGES.len(),
            STAGES.get(stage.saturating_sub(1)).copied().unwrap_or("")
        ));
        match stage {
            1 => direct(&["direct".into(), request.clone(), folder.clone()]),
            2 => sanggar_film::cli::run(&[text("resolve"), spec.clone(), folder.clone()]),
            3 => shoot(&[text("shoot"), folder.clone(), text("--rounds"), text("2")]),
            4 => sanggar_film::cli::run(&[text("render"), folder.clone()]),
            5 => grade(&[text("grade"), folder.clone(), text("--rounds"), text("2")]),
            _ => sanggar_film::cli::run(&[text("assemble"), folder.clone()]),
        }
    };
    let mut said = String::new();
    for stage in 1..=STAGES.len() {
        // A fault of the program itself is told like any other failure, with its reason.
        let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| go(stage)))
            .unwrap_or_else(|fault| Err(fault_words(fault.as_ref())));
        match done {
            // The gate and the colourist only advise: a film that is not perfect is still a film.
            Err(why) if stage == 3 || stage == 5 => {
                sanggar_film::steps::say(&format!("This check was skipped: {why}"));
                said = format!("{said}\n{why}");
            }
            Err(why) => {
                progress(&out, "failed", stage, &why);
                sanggar_film::steps::say(&format!("Stopped: {why}"));
                return Err(why);
            }
            Ok(note) => said = format!("{said}\n{note}"),
        }
    }
    progress(&out, "done", STAGES.len(), "");
    sanggar_film::steps::say("The film is ready.");
    Ok(format!("{}{said}", out.join("film.mp4").display()))
}

/// `film piece <recipe.json> <out>`: a piece (a ring, a small product) built in Rust from its
/// recipe. Writes the cleaned recipe, what was measured, the glTF binary with its materials
/// and the STL in the recipe's unit; then Blender draws it from three sides, unless
/// `--no-pictures` is given. Blender only draws: the shapes are made here. `--set name=number`
/// gives a parameter of the recipe another value (`--set inner_diameter=18`).
///
/// # Complexity
/// O(t * d) for t triangles and d faces around a vertex, plus one run of Blender.
fn piece(args: &[String]) -> Result<String, String> {
    let word = |i: usize| {
        args.get(i)
            .ok_or("usage: film piece <recipe.json> <out> [--set name=number] [--no-pictures]")
    };
    let (file, out) = (PathBuf::from(word(1)?), PathBuf::from(word(2)?));
    let text = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let raw: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?;
    let set = sanggar_film::formula::settings(args)?;
    let made = sanggar_film::solid::files(&raw, &set)?;
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut said = out.join("piece.glb").display().to_string();
    for (name, bytes) in &made {
        std::fs::write(out.join(name), bytes).map_err(|e| format!("{name}: {e}"))?;
        if *name == "measured.json" {
            said = format!("{said}\n{}", String::from_utf8_lossy(bytes));
        }
    }
    if args.iter().any(|a| a == "--no-pictures") {
        return Ok(said);
    }
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../helpers/film/recipe_build.py");
    let blender = std::env::var("BLENDER")
        .unwrap_or_else(|_| "/Applications/Blender.app/Contents/MacOS/Blender".to_owned());
    let ran = Command::new(&blender)
        .args(["-b", "--python"])
        .arg(&script)
        .arg("--")
        .arg(out.join("piece.glb"))
        .arg(&out)
        .output();
    if !out.join("front.png").is_file() {
        let why = match ran {
            Ok(ran) => String::from_utf8_lossy(&ran.stderr).into_owned(),
            Err(e) => format!("{blender}: {e}"),
        };
        said = format!("{said}\nThe piece was built but not drawn: {why}");
    }
    Ok(said)
}

/// Runs a film command and prints what it made.
///
/// # Complexity
/// O(n) in the work asked; see `sanggar_film::cli::run`.
fn film(args: Vec<String>) -> Result<(), String> {
    let said = match args.first().map(String::as_str) {
        Some("direct") => direct(&args)?,
        Some("object") => object(&args)?,
        Some("piece") => piece(&args)?,
        Some("grade") => grade(&args)?,
        Some("shoot") => shoot(&args)?,
        Some("make") => make(&args)?,
        _ => sanggar_film::cli::run(&args)?,
    };
    writeln!(io::stdout(), "{said}").map_err(|e| e.to_string())
}

/// Picks the subcommand.
///
/// # Complexity
/// O(n) in the arguments, plus the cost of the subcommand.
fn main() -> ExitCode {
    let mut args = std::env::args().skip(1).peekable();
    let outcome = match args.peek().map(String::as_str) {
        Some("serve") => args::parse_serve(args.skip(1), default_home()).and_then(serve),
        Some("mcp") => speak_mcp(),
        Some("film") => film(args.skip(1).collect()),
        _ => args::parse(args).and_then(generate),
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            let _ = writeln!(io::stderr(), "{message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_became_of_a_thing_is_said_in_one_line_and_a_drawing_that_failed_is_not_hidden() {
        let pack = serde_json::json!({"source": "model pack", "good": true});
        assert_eq!(
            outcome_line(
                "ready-made model from the packs: /a/b/light-curved.glb\n{}",
                &pack
            ),
            "ready-made model from the packs (light-curved)"
        );
        assert_eq!(
            outcome_line(
                "ready-made model from Sketchfab: A house (https://x/y)",
                &pack
            ),
            "ready-made model from Sketchfab: A house (https://x/y)"
        );
        let passed = serde_json::json!({"source": "recipe", "good": true, "score": 88});
        assert_eq!(
            outcome_line("/a/b/recipe.json", &passed),
            "drawn by the studio, and its review passed (88 of 100)"
        );
        let rough = serde_json::json!({"source": "recipe", "good": false, "score": 68});
        let said = outcome_line("/a/b/recipe.json", &rough);
        assert!(said.contains("did not pass (68 of 100, 70 needed)") && said.contains("rough"));
    }

    #[test]
    fn a_fault_of_the_program_is_told_as_the_studios_own_with_what_it_said() {
        let broke = std::panic::catch_unwind(|| {
            let (low, high) = (std::hint::black_box(9.0_f64), std::hint::black_box(1.0_f64));
            5.0_f64.clamp(low, high)
        });
        let said = broke.map_or_else(|fault| fault_words(fault.as_ref()), |n| n.to_string());
        assert!(
            said.starts_with("a fault in the studio's own program"),
            "{said}"
        );
        assert!(said.contains("min > max"), "{said}");
        let other: Box<dyn std::any::Any + Send> = Box::new(7_u8);
        assert!(fault_words(other.as_ref()).ends_with("request: "));
    }

    #[test]
    fn progress_names_the_stage_and_what_it_is_for_whoever_waits() {
        let out = std::env::temp_dir().join(format!("sanggar_make_{}", std::process::id()));
        progress(&out, "working", 3, "");
        let said: Value = std::fs::read_to_string(out.join("progress.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or(Value::Null);
        assert_eq!(said.get("stage"), Some(&serde_json::json!(3)));
        assert_eq!(said.get("of"), Some(&serde_json::json!(STAGES.len())));
        assert_eq!(said.get("what"), Some(&serde_json::json!(STAGES[2])));
        progress(&out, "failed", 99, "no map");
        let end = std::fs::read_to_string(out.join("progress.json")).unwrap_or_default();
        assert!(end.contains("\"failed\"") && end.contains("no map"));
        let _ = std::fs::remove_dir_all(&out);
    }
}
