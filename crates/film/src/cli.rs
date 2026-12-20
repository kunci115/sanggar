//! `sanggar film ...`: the film pipeline from the command line.
//!
//! ```text
//! film check    <spec.json> [--seen visibility.json] [--hard] [--fail]   every named thing is in its shot (and in view)?
//! film place    <direction.json> <out> [--radius m]   a place direction -> <out>/spec.json (cameras from the map)
//! film area     <spec.json> <out> [--osm <dir>]   only the real places (OpenStreetMap), no voice
//! film resolve  <spec.json> <out> [--osm <dir>]     narrate, real maps -> <out>/resolved.json
//! film render   <out> [shot ids...]                 Blender draws the frames
//! film assemble <out> [shot ids...]                 titles, subtitles, voice, final cut
//! film report   <link>                              what the studio reads of a news report at a link
//! ```

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

use crate::{
    assemble, beats, mapdata, models, narrate, objects, osm, osm_plan, report, steps, terrain,
};

/// Reads a JSON file.
///
/// # Complexity
/// O(n) in the file.
fn read_json(path: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// The report of the grounding check and the number of hard misses.
///
/// # Complexity
/// O(S * b * R * k) for S shots, b beats, R registry entries and k words each.
pub fn check_report(spec: &Value, hard_only: bool, seen: Option<&Value>) -> (String, usize) {
    let (mut report, mut hard, mut soft, mut mentions) = (String::new(), 0, 0, 0);
    for shot in spec["shots"].as_array().map_or(&[][..], Vec::as_slice) {
        let bt = beats::split_beats(shot["narration"].as_str().unwrap_or(""), beats::MAX_WORDS);
        mentions += bt.iter().map(|b| objects::extract(b).len()).sum::<usize>();
        let misses = match seen {
            Some(all) => objects::check_seen(&all[shot["id"].as_str().unwrap_or("")], &bt),
            None => objects::check_shot(shot, &bt),
        };
        for m in misses {
            if hard_only && !m.hard {
                continue;
            }
            if m.hard {
                hard += 1
            } else {
                soft += 1
            }
            report.push_str(&format!(
                "{} {:<5} {:<10} <- \"{}\"\n",
                shot["id"].as_str().unwrap_or("?"),
                if m.hard { "HARD" } else { "soft" },
                m.id,
                m.beat
            ));
        }
    }
    report.push_str(&format!(
        "\n{mentions} mentions checked: {hard} hard misses, {soft} soft misses\n"
    ));
    (report, hard)
}

/// The value after `flag`.
///
/// # Complexity
/// O(a) for a arguments.
fn after<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

/// Shot ids given after the fixed arguments (anything not starting with `--`).
///
/// # Complexity
/// O(a).
fn shot_ids(args: &[String], skip: usize) -> Vec<String> {
    args.iter()
        .skip(skip)
        .filter(|a| !a.starts_with("--"))
        .cloned()
        .collect()
}

/// Runs a film command; `args` start after the word `film`. Returns what to print.
///
/// # Complexity
/// O(n) in the work asked; rendering and recording dominate.
pub fn run(args: &[String]) -> Result<String, String> {
    let word = |i: usize| {
        args.get(i)
            .map(String::as_str)
            .ok_or_else(|| "usage: film check|resolve|render|assemble ...".to_owned())
    };
    match word(0)? {
        "check" => {
            let seen = after(args, "--seen")
                .map(|p| read_json(Path::new(p)))
                .transpose()?;
            let (report, hard) = check_report(
                &read_json(Path::new(word(1)?))?,
                args.iter().any(|a| a == "--hard"),
                seen.as_ref(),
            );
            if args.iter().any(|a| a == "--fail") && hard > 0 {
                return Err(report);
            }
            Ok(report)
        }
        "place" => {
            let (dir_path, out) = (word(1)?, PathBuf::from(word(2)?));
            let direction = osm_plan::clean_direction(&read_json(Path::new(dir_path))?)?;
            let cache = after(args, "--osm")
                .map(PathBuf::from)
                .unwrap_or_else(default_osm);
            let radius = after(args, "--radius")
                .and_then(|r| r.parse::<f64>().ok())
                .unwrap_or(350.0);
            let place = direction.get("place").cloned().unwrap_or_default();
            let area = json!({"query": place, "radius": radius});
            let mut scene = osm::area_scene(&area, &cache.join("data"), &mut osm::http)?;
            // Houses the street map lacks, unless `--osm-only`: outlines machines found in
            // aerial pictures, taken only where the map has nothing. Not fatal when it fails.
            let mut filled = 0;
            let mut fill_note = None;
            if !args.iter().any(|a| a == "--osm-only") {
                match osm::area_fill(&mut scene, &area, &cache.join("data")) {
                    Ok(n) => filled = n,
                    Err(e) => fill_note = Some(format!("no extra buildings ({e})")),
                }
            }
            if filled > 0 {
                fill_note = Some(format!(
                    "{filled} buildings the street map lacks were added from Overture Maps"
                ));
            }
            // The shape of the land, unless `--flat`: a place with relief is built on it. A
            // failed download is not a failed film; the land is then flat, and said so.
            let mut land_note = None;
            if !args.iter().any(|a| a == "--flat") {
                match osm::area_land(&scene, &area, &cache.join("data")) {
                    Ok(land) => {
                        if let Some(fields) = scene.as_object_mut() {
                            fields.insert("terrain".to_owned(), land);
                        }
                    }
                    Err(e) => land_note = Some(format!("no terrain ({e}); the land is flat")),
                }
            }
            let mut spec = osm_plan::plan_spec(&direction, &scene, radius);
            // The objects of this film: what its director asked for, from the library.
            let mut placed: Vec<String> = Vec::new();
            let mut held = FilmObjects::default();
            if let Some(library) = after(args, "--objects") {
                held = film_objects(&direction, Path::new(library));
                placed = osm_plan::place_objects(&mut spec, &scene, &held.items);
            }
            let (object_notes, credits) = (held.notes, held.credits);
            // The guard rail: nothing is rendered with a person on the road or a bus through a becak.
            let faults = osm_plan::layout_faults(&spec, &scene);
            if let Some(fields) = spec.as_object_mut() {
                fields.insert("faults".to_owned(), json!(faults));
            }
            if terrain::drape_spec(&mut spec, &scene) {
                let relief = terrain::Terrain::of(&scene).map_or(0.0, |l| l.relief());
                land_note = Some(format!(
                    "the land rises {relief:.0} m across the place; everything stands on it"
                ));
            }
            if let (true, Some(place)) = (
                filled > 0,
                spec.pointer_mut("/areas/place")
                    .and_then(Value::as_object_mut),
            ) {
                place.insert("overture".to_owned(), json!(true));
            }
            if let Some(notes) = spec.get_mut("notes").and_then(Value::as_array_mut) {
                notes.extend(
                    fill_note
                        .into_iter()
                        .chain(land_note)
                        .chain(object_notes)
                        .map(Value::from),
                );
            }
            // Who made the models that were downloaded: kept beside the film, not shown in it.
            if let (false, Some(fields)) = (credits.is_empty(), spec.as_object_mut()) {
                fields.insert("credits".to_owned(), json!(credits));
            }
            fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
            let file = out.join("spec.json");
            let text = serde_json::to_string_pretty(&spec).map_err(|e| e.to_string())?;
            fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))?;
            let notes: Vec<String> = spec
                .get("notes")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|n| n.as_str().map(|s| format!("\nnote: {s}")))
                .collect();
            let placed: String = placed.iter().map(|n| format!("\nplaced: {n}")).collect();
            if !faults.is_empty() && !args.iter().any(|a| a == "--force") {
                let listed: String = faults.iter().map(|f| format!("\nfault: {f}")).collect();
                return Err(format!(
                    "the layout has {} faults; nothing should be rendered{listed}",
                    faults.len()
                ));
            }
            Ok(format!("{}{}{placed}", file.display(), notes.concat()))
        }
        "area" => {
            let (spec_path, out) = (word(1)?, PathBuf::from(word(2)?));
            let mut spec = read_json(Path::new(spec_path))?;
            let cache = after(args, "--osm")
                .map(PathBuf::from)
                .unwrap_or_else(default_osm);
            osm::resolve_areas(&mut spec, &cache.join("data"), &out, &mut osm::http)?;
            fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
            let resolved = out.join("resolved.json");
            fs::write(&resolved, spec.to_string())
                .map_err(|e| format!("{}: {e}", resolved.display()))?;
            Ok(format!("{}/osm", out.display()))
        }
        "resolve" => {
            let (spec_path, out) = (word(1)?, PathBuf::from(word(2)?));
            let mut spec = read_json(Path::new(spec_path))?;
            let cache = after(args, "--osm")
                .map(PathBuf::from)
                .unwrap_or_else(default_osm);
            mapdata::resolve_routes(&mut spec, &cache, &mut mapdata::fetch_osm)?;
            osm::resolve_areas(&mut spec, &cache.join("data"), &out, &mut osm::http)?;
            // The voice of this Mac unless ElevenLabs is asked for (`--voice cloud`): its key
            // is only needed then, and nothing is paid for.
            let cloud = after(args, "--voice") == Some("cloud");
            let own = spec
                .get("voice")
                .and_then(Value::as_str)
                .is_some_and(narrate::is_local);
            if let (false, false, Some(fields)) = (cloud, own, spec.as_object_mut()) {
                fields.insert("voice".to_owned(), json!(narrate::MAC_USUAL));
            }
            let key = if cloud {
                narrate::api_key()?
            } else {
                String::new()
            };
            narrate::narrate(
                &mut spec,
                &out,
                &mut |voice, text| {
                    if narrate::is_local(voice) {
                        narrate::speak_local(voice, text)
                    } else {
                        narrate::speak(&key, voice, text)
                    }
                },
                &narrate::trim_silence,
                &narrate::probe_seconds,
            )?;
            Ok(format!("{}/resolved.json", out.display()))
        }
        "render" => {
            let out = word(1)?;
            let blender = std::env::var("BLENDER")
                .unwrap_or_else(|_| "/Applications/Blender.app/Contents/MacOS/Blender".to_owned());
            let script =
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../helpers/film/render_spec.py");
            let mut child = Command::new(blender)
                .args(["-b", "--python"])
                .arg(script)
                .args([
                    "--",
                    &format!("{out}/resolved.json"),
                    &format!("{out}/frames"),
                ])
                .args(shot_ids(args, 2))
                .stdout(std::process::Stdio::piped())
                .spawn()
                .map_err(|e| format!("blender: {e}"))?;
            // What Blender says is passed on as it was, and each shot it begins is said as
            // a step, so whoever waits sees the film grow.
            let shots = read_json(&PathBuf::from(format!("{out}/resolved.json")))
                .ok()
                .and_then(|spec| Some(spec.get("shots")?.as_array()?.len()))
                .unwrap_or(0);
            let (mut seen, mut current) = (0, String::new());
            if let Some(said) = child.stdout.take() {
                use std::io::{BufRead, Write};
                let mut pass = std::io::stdout();
                for line in std::io::BufReader::new(said).lines().map_while(Result::ok) {
                    let _ = writeln!(pass, "{line}");
                    if let Some(shot) = steps::shot_of_saved(&line).filter(|s| *s != current) {
                        seen += 1;
                        current = shot.to_owned();
                        steps::say(&format!("  rendering shot {seen} of {shots}: {shot}"));
                    }
                }
            }
            let status = child.wait().map_err(|e| format!("blender: {e}"))?;
            status
                .success()
                .then(|| format!("{out}/frames"))
                .ok_or_else(|| "blender failed".to_owned())
        }
        "report" => report::read(word(1)?, &mut report::fetch).map(|(_, said)| said),
        "assemble" => {
            let out = PathBuf::from(word(1)?);
            let spec = read_json(&out.join("resolved.json"))?;
            assemble::assemble(&spec, &out, &shot_ids(args, 2), &mut |a| {
                assemble::ffmpeg(a)
            })
        }
        other => Err(format!("unknown film command: {other}")),
    }
}

/// Where map tiles are kept unless told otherwise.
///
/// # Complexity
/// O(1).
pub fn default_osm() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    PathBuf::from(home).join("Documents/Projects_/sanggar-assets/osm")
}

/// What the library gives a film: the cards of its objects, what must be said of them, and
/// who is to be credited.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FilmObjects {
    /// The card of every object found, its `file` made a full path.
    pub items: Vec<Value>,
    /// What the film lacks or shows only roughly, for the person who made it.
    pub notes: Vec<String>,
    /// The makers of downloaded models: kept beside the film, not shown in it.
    pub credits: Vec<String>,
}

/// The objects a film's director asked for, each found in the library by its name
/// ([`models::library_find`]). The library also keeps the things of every other film, and a
/// Malioboro lamp has no place in Depok, so nothing is taken that was not asked for. A thing
/// that is missing, or that did not pass its review, is said so in the notes.
///
/// # Complexity
/// O(w · f) for w wanted objects and f folders of the library.
pub fn film_objects(direction: &Value, library: &Path) -> FilmObjects {
    let mut held = FilmObjects::default();
    for wanted in direction
        .get("objects")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(name) = wanted.get("name").and_then(Value::as_str) else {
            continue;
        };
        let found = models::library_find(library, name)
            .and_then(|folder| Some((read_json(&folder.join("object.json")).ok()?, folder)));
        let Some((mut item, folder)) = found else {
            held.notes.push(format!(
                "the film has no '{name}': it could not be found or built"
            ));
            continue;
        };
        if item.get("good") == Some(&Value::Bool(false)) {
            held.notes.push(format!(
                "'{name}' is a rough stand-in: no ready-made model fitted and the one drawn \
                 for it did not pass its review"
            ));
        }
        held.credits.extend(models::credit(&item));
        // A recipe is its folder's recipe.json; a ready-made model names its own file.
        let own = item.get("file").and_then(Value::as_str).map(str::to_owned);
        let file = own.map_or_else(|| folder.join("recipe.json"), |f| folder.join(f));
        // A ready-made model has proportions of its own: the film is planned with the size
        // the model really has once it is fitted, not with the size its thing is said to have.
        let real = (item.get("kind").and_then(Value::as_str) == Some("model"))
            .then(|| crate::shape::extents(&file))
            .flatten()
            .zip(stated_size(&item))
            .map(|(shape, stated)| crate::shape::fitted(stated, shape));
        if let Some(fields) = item.as_object_mut() {
            if let Some(real) = real {
                fields.insert("size_m".to_owned(), json!(real));
            }
            fields.insert("file".to_owned(), json!(file.display().to_string()));
            // Where it stands is this film's choice: the same car waits at every kerb of one
            // film and stands once at the spot of the event in another.
            if let Some(place) = wanted.get("place").and_then(Value::as_str) {
                fields.insert("place".to_owned(), json!(place));
            }
        }
        held.items.push(item);
    }
    held
}

/// The size a card says its thing has, in metres: `None` unless it gives three numbers.
///
/// # Complexity
/// O(1).
fn stated_size(card: &Value) -> Option<[f64; 3]> {
    let side = |i: usize| card.get("size_m")?.get(i)?.as_f64();
    Some([side(0)?, side(1)?, side(2)?])
}

/// The folder name of an object in the library: its name in lower case, with a dash for
/// every character that is not a letter or a digit, none at the ends.
///
/// # Complexity
/// O(n).
pub fn object_slug(name: &str) -> String {
    let slug: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    slug.trim_matches('-').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_film_is_planned_with_the_size_a_ready_made_model_really_has() {
        let library =
            std::env::temp_dir().join(format!("sanggar_film_shape_{}", std::process::id()));
        let _ = fs::remove_dir_all(&library);
        let house = library.join("row-of-shops");
        let _ = fs::create_dir_all(&house);
        // A house as tall as it is long (glTF counts y as up), kept as a row of shops 30 m
        // long and 9 m tall.
        let model = json!({
            "scenes": [{"nodes": [0]}], "nodes": [{"mesh": 0}],
            "meshes": [{"primitives": [{"attributes": {"POSITION": 0}}]}],
            "accessors": [{"min": [0.0, 0.0, 0.0], "max": [1.5, 1.25, 1.5]}]
        });
        let _ = fs::write(house.join("scene.gltf"), model.to_string());
        let _ = fs::write(
            house.join("object.json"),
            r#"{"name": "Row of shops", "kind": "model", "file": "scene.gltf",
                "size_m": [30.0, 12.0, 9.0]}"#,
        );
        // A drawn thing keeps the size its card gives: that one was measured as built.
        let drawn = library.join("police-line");
        let _ = fs::create_dir_all(&drawn);
        let _ = fs::write(
            drawn.join("object.json"),
            r#"{"name": "police line", "good": true, "size_m": [5.0, 0.1, 1.2]}"#,
        );
        let direction = json!({"objects": [
            {"name": "Row of shops", "place": "landmark"}, {"name": "police line"}]});
        let held = film_objects(&direction, &library);
        let size = |i: usize| held.items.get(i).map(|item| item["size_m"].clone());
        assert_eq!(
            size(0),
            Some(json!([10.8, 10.8, 9.0])),
            "by its height, not 30 m long"
        );
        assert_eq!(size(1), Some(json!([5.0, 0.1, 1.2])));
        // A model whose file cannot be read is planned with the size its card gives.
        let _ = fs::remove_file(house.join("scene.gltf"));
        let held = film_objects(&direction, &library);
        assert_eq!(
            held.items.first().map(|item| item["size_m"].clone()),
            Some(json!([30.0, 12.0, 9.0]))
        );
        let _ = fs::remove_dir_all(&library);
    }

    #[test]
    fn a_film_takes_from_the_library_only_what_its_director_asked_for() {
        let library =
            std::env::temp_dir().join(format!("sanggar_film_objects_{}", std::process::id()));
        let _ = fs::remove_dir_all(&library);
        let card = |folder: &str, text: &str| {
            let _ = fs::create_dir_all(library.join(folder));
            let _ = fs::write(library.join(folder).join("object.json"), text);
        };
        card(
            "street-lamp",
            r#"{"name": "Street lamp", "kind": "model", "file": "model.glb"}"#,
        );
        card(
            "malioboro-street-lamp",
            r#"{"name": "Malioboro street lamp", "good": true}"#,
        );
        card(
            "parked-car",
            r#"{"name": "parked car", "good": false, "ladder": 2}"#,
        );
        card(
            "police-tape",
            r#"{"name": "Police tape", "kind": "model", "file": "model/scene.gltf",
                "source": "sketchfab", "page": "https://sketchfab.com/3d-models/t1",
                "licence": "CC Attribution", "author": "Ana"}"#,
        );
        let direction = serde_json::json!({"objects": [
            {"name": "Street lamp"}, {"name": "Parked car", "place": "scene"},
            {"name": "Police tape"}, {"name": "Evidence table"}]});
        let held = film_objects(&direction, &library);
        let files: Vec<&str> = held
            .items
            .iter()
            .filter_map(|i| i.get("file")?.as_str())
            .collect();
        // The lamp asked for, not the lamp of another city that the library also keeps.
        assert_eq!(files.len(), 3);
        assert!(
            files
                .first()
                .is_some_and(|f| f.ends_with("street-lamp/model.glb"))
        );
        assert!(!files.iter().any(|f| f.contains("malioboro")));
        assert!(
            files
                .get(1)
                .is_some_and(|f| f.ends_with("parked-car/recipe.json"))
        );
        // Where a thing stands is this film's choice, not the card's.
        assert_eq!(
            held.items.get(1).map(|i| i["place"].clone()),
            Some(serde_json::json!("scene"))
        );
        // What is rough or missing is said, and the maker of a downloaded model is kept.
        assert_eq!(held.notes.len(), 2);
        assert!(
            held.notes
                .first()
                .is_some_and(|n| n.contains("'Parked car' is a rough stand-in"))
        );
        assert!(
            held.notes
                .get(1)
                .is_some_and(|n| n.contains("no 'Evidence table'"))
        );
        assert_eq!(
            held.credits,
            ["Police tape: model by Ana, CC Attribution, https://sketchfab.com/3d-models/t1"]
        );
        assert_eq!(
            film_objects(&serde_json::json!({}), &library),
            FilmObjects::default()
        );
        let _ = fs::remove_dir_all(&library);
    }

    #[test]
    fn an_object_is_kept_under_its_name_in_plain_letters() {
        assert_eq!(object_slug("Plaza Malioboro"), "plaza-malioboro");
        assert_eq!(object_slug(" police patrol car! "), "police-patrol-car");
    }
    use serde_json::json;

    #[test]
    fn the_report_counts_hard_misses_and_fails_on_request() {
        let spec =
            json!({"shots": [{"id": "a", "narration": "Terowongan bawah tanah.", "props": []}]});
        let (report, hard) = check_report(&spec, false, None);
        assert_eq!(hard, 1);
        assert!(report.contains("a HARD  terowongan"));
    }

    #[test]
    fn unknown_words_are_errors_not_silence() {
        assert!(run(&[]).is_err());
        assert!(run(&["bogus".to_owned()]).is_err());
    }
}
