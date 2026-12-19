//! From a request about a place to a film spec, for any place on the map.
//!
//! A model (local or Claude, whichever the studio uses) only decides *what to say and what to
//! look at*: the place name, the light and, per sentence, a kind of view (`aerial`, `street`,
//! `landmark`, `park`, `transit`) and perhaps a landmark name. It never writes coordinates.
//! The cameras are worked out here from the real map data, so they are inside the real place
//! whatever the city is, and a wrong guess by the model cannot put the camera in a field.

use serde_json::{Value, json};

use crate::beats::{MAX_WORDS, split_beats};
use crate::objects::{Req, extract, satisfied};
use crate::osm_mesh::SCALE;

/// The kinds of view a sentence may ask for.
pub const VIEWS: [&str; 5] = ["aerial", "street", "landmark", "park", "transit"];
/// The light presets of the Blender side.
pub const LIGHTS: [&str; 4] = ["golden", "noon", "overcast", "dusk"];

/// The instructions given to the model that directs a film about a place.
pub const DIRECTOR_SKILL: &str = "You direct a short vertical explainer film about a real place. \
The 3D scene is built from OpenStreetMap, so only say things that are true of the place and that \
a viewer could see or that are widely known; never invent figures, dates or events. Write one \
narration sentence per shot, 8 to 20 words, in the language of the request. For every sentence \
choose the view that shows it best: aerial (the whole area from above), street (looking along \
the main road), landmark (one named tall building or monument: put its name, as OpenStreetMap \
would have it, in focus), park (green space), transit (a station entrance or railway). Start \
with an aerial shot. Give the place as a name a map search finds (a place and its city), and \
choose the light that fits the story: golden, noon, overcast or dusk. Use 5 to 9 shots. \
You are given what the map really holds around the place. A landmark view may only focus on a \
building from that list, and its sentence must be about that building; ask for a park or transit \
view only if the map has parks or metro entrances. Anything else you want to say, say in an \
aerial or street shot without claiming that the viewer sees it. Whatever a sentence names must \
be in its picture: cars, motorbikes, buses, taxis and people you name are put on the street, and \
a shop, mall, office or station you name must be the landmark in focus. Never name trains, \
tunnels, toll roads, construction or accidents: this film cannot show them.";

/// The JSON schema of the model's answer.
///
/// # Complexity
/// O(1).
pub fn direction_schema() -> Value {
    json!({
        "type": "object",
        "required": ["place", "light", "title", "shots"],
        "properties": {
            "place": {"type": "string"},
            "light": {"type": "string", "enum": LIGHTS},
            "title": {"type": "array", "items": {"type": "string"}},
            "shots": {"type": "array", "items": {
                "type": "object",
                "required": ["narration", "view", "focus"],
                "properties": {
                    "narration": {"type": "string"},
                    "view": {"type": "string", "enum": VIEWS},
                    "focus": {"type": "string"}
                }
            }}
        }
    })
}

/// A cleaned direction: unknown views and lights become safe defaults and empty shots are
/// dropped, so whatever a small model writes still gives a film.
///
/// # Complexity
/// O(s) for s shots.
pub fn clean_direction(raw: &Value) -> Result<Value, String> {
    let place = raw["place"]
        .as_str()
        .map(str::trim)
        .filter(|p| !p.is_empty());
    let place = place.ok_or("the direction names no place")?;
    let light = raw["light"]
        .as_str()
        .filter(|l| LIGHTS.contains(l))
        .unwrap_or("golden");
    let shots: Vec<Value> = raw["shots"]
        .as_array()
        .map(|a| a.iter().filter_map(clean_shot).collect())
        .unwrap_or_default();
    if shots.is_empty() {
        return Err("the direction has no shots".to_owned());
    }
    let title = raw["title"].as_array().map(|t| {
        t.iter()
            .filter_map(Value::as_str)
            .take(3)
            .collect::<Vec<_>>()
    });
    Ok(json!({"place": place, "light": light, "title": title.unwrap_or_default(), "shots": shots}))
}

/// One shot of a direction, or `None` when it says nothing.
///
/// # Complexity
/// O(1).
fn clean_shot(shot: &Value) -> Option<Value> {
    let text = shot["narration"]
        .as_str()
        .map(str::trim)
        .filter(|t| !t.is_empty())?;
    let view = shot["view"]
        .as_str()
        .filter(|v| VIEWS.contains(v))
        .unwrap_or("aerial");
    let focus = shot["focus"].as_str().map(str::trim).unwrap_or("");
    Some(json!({"narration": text, "view": view, "focus": focus}))
}

/// A point `[x, y]` of a JSON pair.
///
/// # Complexity
/// O(1).
fn xy(v: &Value) -> Option<[f64; 2]> {
    Some([v.get(0)?.as_f64()?, v.get(1)?.as_f64()?])
}

/// The points of a JSON list of pairs.
///
/// # Complexity
/// O(p).
fn line(v: &Value) -> Vec<[f64; 2]> {
    v.as_array()
        .map(|a| a.iter().filter_map(xy).collect())
        .unwrap_or_default()
}

/// A camera move in scene units from metres: from/look at the start, to/look_to at the end.
///
/// # Complexity
/// O(1).
fn camera(from: [f64; 3], look: [f64; 3], to: [f64; 3], look_to: [f64; 3], lens: f64) -> Value {
    let u = |p: [f64; 3]| json!([p[0] * SCALE, p[1] * SCALE, p[2] * SCALE]);
    json!({"from": u(from), "look": u(look), "to": u(to), "look_to": u(look_to), "lens": lens, "smooth": true})
}

/// The distance of the farthest building corner from the origin: how big the place is.
///
/// # Complexity
/// O(B * n) for B buildings of n corners.
fn extent(scene: &Value) -> f64 {
    let reach = scene["buildings"]
        .as_array()
        .map(|bs| {
            bs.iter()
                .flat_map(|b| line(&b["pts"]))
                .map(|p| p[0].hypot(p[1]))
                .fold(0.0, f64::max)
        })
        .unwrap_or(0.0);
    reach.clamp(120.0, 600.0)
}

/// The point at `distance` metres along a polyline and the direction there.
///
/// # Complexity
/// O(p).
fn along(pts: &[[f64; 2]], distance: f64) -> Option<([f64; 2], f64)> {
    let mut left = distance;
    for seg in pts.windows(2) {
        let (a, b) = (seg.first()?, seg.get(1)?);
        let len = (b[0] - a[0]).hypot(b[1] - a[1]);
        if left <= len || seg.len() < 2 {
            let u = if len > 0.0 { left / len } else { 0.0 };
            let p = [a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u];
            return Some((p, (b[1] - a[1]).atan2(b[0] - a[0])));
        }
        left -= len;
    }
    let (last, prev) = (pts.last()?, pts.get(pts.len().checked_sub(2)?)?);
    Some((*last, (last[1] - prev[1]).atan2(last[0] - prev[0])))
}

/// The main road near the middle of the place: the closest to the origin among the widest
/// drawn roads that are long enough to drive along. Returns its points.
///
/// # Complexity
/// O(P) for P road points.
fn main_road(scene: &Value) -> Option<Vec<[f64; 2]>> {
    let rank = |k: &str| {
        ["motorway", "trunk", "primary", "secondary", "tertiary"]
            .iter()
            .position(|r| *r == k)
    };
    let mut best: Option<(f64, Vec<[f64; 2]>)> = None;
    for r in scene["roads"].as_array()? {
        let (Some(kind), false) = (r["kind"].as_str().and_then(rank), r["tunnel"] == true) else {
            continue;
        };
        let pts = line(&r["pts"]);
        let length: f64 = pts
            .windows(2)
            .map(|s| match (s.first(), s.get(1)) {
                (Some(a), Some(b)) => (b[0] - a[0]).hypot(b[1] - a[1]),
                _ => 0.0,
            })
            .sum();
        if length < 80.0 {
            continue;
        }
        let near = pts
            .iter()
            .map(|p| p[0].hypot(p[1]))
            .fold(f64::MAX, f64::min);
        let score = near + kind as f64 * 40.0;
        if best.as_ref().is_none_or(|(s, _)| score < *s) {
            best = Some((score, pts));
        }
    }
    best.map(|(_, pts)| pts)
}

/// The aerial camera: a slow arc around the place, high enough to see it all.
///
/// # Complexity
/// O(1).
fn aerial(scene: &Value, turn: f64) -> Value {
    let r = extent(scene) * 0.75;
    let at = |a: f64, k: f64| [r * a.cos(), r * a.sin() * k, r * 0.62];
    let start = -2.1 + turn;
    camera(
        at(start, 1.0),
        [0.0, 0.0, r * 0.06],
        at(start + 0.55, 1.0),
        [0.0, 0.0, r * 0.06],
        30.0,
    )
}

/// The street camera: eye height on the main road, moving along it.
///
/// # Complexity
/// O(P).
fn street(scene: &Value) -> Option<Value> {
    let road = main_road(scene)?;
    let nearest = road
        .iter()
        .map(|p| p[0].hypot(p[1]))
        .enumerate()
        .min_by(|a, b| a.1.total_cmp(&b.1))?
        .0;
    let total: f64 = road
        .windows(2)
        .map(|s| match (s.first(), s.get(1)) {
            (Some(a), Some(b)) => (b[0] - a[0]).hypot(b[1] - a[1]),
            _ => 0.0,
        })
        .sum();
    let here: f64 = road
        .iter()
        .take(nearest)
        .collect::<Vec<_>>()
        .windows(2)
        .map(|s| match (s.first(), s.get(1)) {
            (Some(a), Some(b)) => (b[0] - a[0]).hypot(b[1] - a[1]),
            _ => 0.0,
        })
        .sum();
    let start = (here - 45.0).clamp(0.0, (total - 90.0).max(0.0));
    let ((p0, a0), (p1, _)) = (along(&road, start)?, along(&road, start + 25.0)?);
    let (ahead0, ahead1) = (along(&road, start + 70.0)?.0, along(&road, start + 95.0)?.0);
    let _ = a0;
    Some(camera(
        [p0[0], p0[1], 2.4],
        [ahead0[0], ahead0[1], 13.0],
        [p1[0], p1[1], 2.4],
        [ahead1[0], ahead1[1], 13.0],
        28.0,
    ))
}

/// The buildings of a scene as (outline, height in metres).
///
/// # Complexity
/// O(B * n).
fn solids(scene: &Value) -> Vec<(Vec<[f64; 2]>, f64)> {
    scene["buildings"]
        .as_array()
        .map(|bs| {
            bs.iter()
                .map(|b| (line(&b["pts"]), b["h"].as_f64().unwrap_or(10.0)))
                .collect()
        })
        .unwrap_or_default()
}

/// True when `p` is inside the outline.
///
/// # Complexity
/// O(n).
fn inside_outline(p: [f64; 2], poly: &[[f64; 2]]) -> bool {
    let mut inside = false;
    for (i, a) in poly.iter().enumerate() {
        let Some(b) = poly.get((i + 1) % poly.len()) else {
            continue;
        };
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            inside = !inside;
        }
    }
    inside
}

/// Where along the segment `a`-`b` (0 to 1) the outline is first crossed, if it is.
///
/// # Complexity
/// O(n).
fn first_crossing(a: [f64; 2], b: [f64; 2], poly: &[[f64; 2]]) -> Option<f64> {
    let (rx, ry) = (b[0] - a[0], b[1] - a[1]);
    poly.iter()
        .enumerate()
        .filter_map(|(i, p)| {
            let q = poly.get((i + 1) % poly.len())?;
            let (sx, sy) = (q[0] - p[0], q[1] - p[1]);
            let den = rx * sy - ry * sx;
            if den.abs() < 1e-9 {
                return None;
            }
            let t = ((p[0] - a[0]) * sy - (p[1] - a[1]) * sx) / den;
            let u = ((p[0] - a[0]) * ry - (p[1] - a[1]) * rx) / den;
            ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then_some(t)
        })
        .min_by(f64::total_cmp)
}

/// A camera spot around `target` with a clear view of it: not inside a building, and no
/// building (other than the one at the target) taller than the line of sight in between.
/// Tries several distances and every direction, nearest to `prefer` (radians) first.
///
/// # Complexity
/// O(D * 24 * B * n) for D distances, B buildings of n corners.
fn clear_spot(
    scene: &Value,
    target: [f64; 3],
    dists: &[f64],
    z: f64,
    prefer: f64,
) -> Option<[f64; 3]> {
    let blocks = solids(scene);
    let mut turns: Vec<f64> = (0..24)
        .map(|k| k as f64 * std::f64::consts::TAU / 24.0)
        .collect();
    let spread = |a: f64| {
        ((a - prefer + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
            - std::f64::consts::PI)
            .abs()
    };
    turns.sort_by(|a, b| spread(*a).total_cmp(&spread(*b)));
    for &d in dists {
        for &a in &turns {
            let p = [target[0] + a.cos() * d, target[1] + a.sin() * d];
            if blocks.iter().any(|(poly, _)| inside_outline(p, poly)) {
                continue;
            }
            let blocked = blocks.iter().any(|(poly, h)| {
                if inside_outline([target[0], target[1]], poly) {
                    return false;
                }
                first_crossing(p, [target[0], target[1]], poly)
                    .is_some_and(|t| z + (target[2] - z) * t < *h)
            });
            if !blocked {
                return Some([p[0], p[1], z]);
            }
        }
    }
    None
}

/// The landmark camera: from a distance, looking up at the named building, or at the tallest
/// named one when the name is not found.
///
/// # Complexity
/// O(L) for L landmarks.
fn landmark(scene: &Value, focus: &str) -> Option<(Value, String, bool)> {
    let all = scene["landmarks"].as_array()?;
    let want = focus.to_lowercase();
    let named = (!want.is_empty())
        .then(|| {
            all.iter().find(|l| {
                l["name"]
                    .as_str()
                    .is_some_and(|n| n.to_lowercase().contains(&want))
            })
        })
        .flatten();
    let tallest = all.iter().max_by(|a, b| {
        a["h"]
            .as_f64()
            .unwrap_or(0.0)
            .total_cmp(&b["h"].as_f64().unwrap_or(0.0))
    });
    let pick = named.or(tallest)?;
    let matched = named.is_some();
    let (at, h) = (xy(&pick["at"])?, pick["h"].as_f64().unwrap_or(30.0));
    let target = [at[0], at[1], (h * 0.5).clamp(4.0, 60.0)];
    let near = (h * 2.6).clamp(90.0, 220.0);
    let height = (h * 0.5).clamp(18.0, 60.0);
    let from = clear_spot(
        scene,
        target,
        &[near, near * 1.5, near * 0.7, near * 2.2],
        height,
        at[1].atan2(at[0]),
    )?;
    let closer = [
        from[0] + (target[0] - from[0]) * 0.25,
        from[1] + (target[1] - from[1]) * 0.25,
        from[2],
    ];
    let name = pick["name"].as_str().unwrap_or("").to_owned();
    Some((camera(from, target, closer, target, 24.0), name, matched))
}

/// The park camera: low at the edge of the largest park, looking across it.
///
/// # Complexity
/// O(P) for the park points.
fn park(scene: &Value) -> Option<Value> {
    let biggest = scene["parks"]
        .as_array()?
        .iter()
        .map(|p| line(&p["pts"]))
        .max_by_key(Vec::len)?;
    let n = biggest.len().max(1) as f64;
    let c = [
        biggest.iter().map(|p| p[0]).sum::<f64>() / n,
        biggest.iter().map(|p| p[1]).sum::<f64>() / n,
    ];
    let size = biggest
        .iter()
        .map(|p| (p[0] - c[0]).hypot(p[1] - c[1]))
        .fold(0.0, f64::max);
    let target = [c[0], c[1], 1.0];
    let near = (size * 1.4).clamp(45.0, 120.0);
    let from = clear_spot(
        scene,
        target,
        &[near, near * 1.6, near * 0.7],
        22.0,
        c[1].atan2(c[0]),
    )?;
    let closer = [
        from[0] + (c[0] - from[0]) * 0.3,
        from[1] + (c[1] - from[1]) * 0.3,
        18.0,
    ];
    Some(camera(from, target, closer, target, 30.0))
}

/// The transit camera: close to the nearest metro entrance, else the nearest bus stop.
///
/// # Complexity
/// O(E).
fn transit(scene: &Value) -> Option<Value> {
    let nearest = |key: &str| {
        scene[key]
            .as_array()?
            .iter()
            .filter_map(|e| xy(&e["at"]))
            .min_by(|a, b| a[0].hypot(a[1]).total_cmp(&b[0].hypot(b[1])))
    };
    let spot = nearest("entrances").or_else(|| nearest("stops"))?;
    let look = [spot[0], spot[1], 2.0];
    let from = clear_spot(scene, look, &[24.0, 36.0, 16.0], 4.0, 3.9)?;
    let closer = [
        from[0] + (look[0] - from[0]) * 0.4,
        from[1] + (look[1] - from[1]) * 0.4,
        from[2],
    ];
    Some(camera(from, look, closer, look, 30.0))
}

/// What the map really holds, to give the model before it writes: named landmarks with their
/// heights, the names of the main roads, and what kinds of thing exist (parks, metro entrances,
/// water, crossings, trees). The model must stay inside this list.
///
/// # Complexity
/// O(L log L + R) for L landmarks and R roads.
pub fn map_facts(scene: &Value) -> Value {
    let mut marks: Vec<(String, f64)> = scene["landmarks"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|l| Some((l["name"].as_str()?.to_owned(), l["h"].as_f64()?)))
                .collect()
        })
        .unwrap_or_default();
    marks.sort_by(|a, b| b.1.total_cmp(&a.1));
    marks.dedup_by(|a, b| a.0 == b.0);
    let mut roads: Vec<String> = Vec::new();
    for r in scene["roads"].as_array().into_iter().flatten() {
        let big = matches!(
            r["kind"].as_str(),
            Some("motorway" | "trunk" | "primary" | "secondary" | "tertiary")
        );
        let name = r["name"]
            .as_str()
            .filter(|n| big && !roads.iter().any(|x| x == n));
        if let Some(n) = name {
            roads.push(n.to_owned());
        }
    }
    let count = |k: &str| scene[k].as_array().map_or(0, Vec::len);
    json!({
        "named_buildings": marks.iter().take(20).map(|(n, h)| format!("{n} ({h:.0} m)")).collect::<Vec<_>>(),
        "main_roads": roads.iter().take(8).collect::<Vec<_>>(),
        "parks": count("parks"), "metro_entrances": count("entrances"), "bus_stops": count("stops"),
        "water": count("water"), "crossings": count("crossings"), "trees": count("trees"),
    })
}

/// Step one of a direction: only the place, the light and the title.
pub const PLACE_SKILL: &str = "From the request, give the place as a name an OpenStreetMap \
search finds (the place and its city), the light that fits the story (golden, noon, overcast \
or dusk) and a short title in up to three lines, in the language of the request.";

/// The schema of step one.
///
/// # Complexity
/// O(1).
pub fn place_schema() -> Value {
    json!({
        "type": "object", "required": ["place", "light", "title"],
        "properties": {
            "place": {"type": "string"},
            "light": {"type": "string", "enum": LIGHTS},
            "title": {"type": "array", "items": {"type": "string"}}
        }
    })
}

/// The camera for a view, falling back to the aerial one when the place has no such thing.
/// Returns the camera and the landmark name a `landmark` view found (to name it in the film).
///
/// # Complexity
/// O(P).
pub fn camera_for(
    scene: &Value,
    view: &str,
    focus: &str,
    index: usize,
) -> (Value, String, &'static str, bool) {
    let turn = index as f64 * 0.9;
    let (cam, name, used, matched): (Option<Value>, String, &'static str, bool) = match view {
        "street" => (street(scene), String::new(), "street", true),
        "park" => (park(scene), String::new(), "park", true),
        "transit" => (transit(scene), String::new(), "transit", true),
        "landmark" => match landmark(scene, focus) {
            Some((c, n, m)) => (Some(c), n, "landmark", m),
            None => (None, String::new(), "landmark", false),
        },
        _ => (None, String::new(), "aerial", true),
    };
    match cam {
        Some(c) => (c, name, used, matched),
        None => (aerial(scene, turn), name, "aerial", matched),
    }
}

/// True when the sentence names the building: every word of the name longer than three
/// letters is in it, ignoring case.
///
/// # Complexity
/// O(n * w) for a sentence of n letters and a name of w words.
fn says(sentence: &str, name: &str) -> bool {
    let text = sentence.to_lowercase();
    let mut words = name
        .split_whitespace()
        .filter(|w| w.chars().count() > 3)
        .peekable();
    words.peek().is_some() && words.all(|w| text.contains(&w.to_lowercase()))
}

/// The landmark a shot is about: the one its `focus` names, else the one its sentence names
/// (small models often leave `focus` empty or write the word "landmark" there), else the
/// focus as given.
///
/// # Complexity
/// O(L * n) for L landmarks and a sentence of n letters.
fn spoken_landmark(scene: &Value, focus: &str, sentence: &str) -> String {
    let names = || {
        scene["landmarks"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|l| l["name"].as_str())
    };
    let want = focus.trim().to_lowercase();
    if !want.is_empty() && names().any(|n| n.to_lowercase().contains(&want)) {
        return focus.trim().to_owned();
    }
    names()
        .find(|n| says(sentence, n))
        .map_or_else(|| focus.trim().to_owned(), str::to_owned)
}

/// Things of the registry that a real building of the map can stand for.
const REAL: [&str; 3] = ["mall", "gedung", "station"];

/// The drivable road nearest to `near` (metres): its points, its width and how far along it
/// the nearest corner is.
///
/// # Complexity
/// O(P) for P road points.
fn road_near(scene: &Value, near: [f64; 2]) -> Option<(Vec<[f64; 2]>, f64, f64)> {
    let mut best: Option<(f64, Vec<[f64; 2]>, f64, f64)> = None;
    for r in scene["roads"].as_array()? {
        let w = r["w"].as_f64().unwrap_or(0.0);
        if w < 5.0 || r["tunnel"] == true {
            continue;
        }
        let pts = line(&r["pts"]);
        let (mut run, mut prev): (f64, Option<[f64; 2]>) = (0.0, None);
        for p in &pts {
            run += prev.map_or(0.0, |q| (p[0] - q[0]).hypot(p[1] - q[1]));
            prev = Some(*p);
            let d = (p[0] - near[0]).hypot(p[1] - near[1]);
            if best.as_ref().is_none_or(|b| d < b.0) {
                best = Some((d, pts.clone(), w, run));
            }
        }
    }
    best.map(|(_, pts, w, run)| (pts, w, run))
}

/// Vehicles of `kinds` driving along the road nearest to where the camera looks.
///
/// # Complexity
/// O(P + n) for P road points and n vehicles.
fn traffic(scene: &Value, look: [f64; 2], kinds: &[&str], n: usize, lane: f64) -> Vec<Value> {
    let Some((road, w, here)) = road_near(scene, look) else {
        return Vec::new();
    };
    let gap = |k: &str| match k {
        "motor" | "bajaj" => 5.0,
        "bus_tj" | "kopaja" | "metromini" | "truk" => 17.0,
        _ => 9.0,
    };
    let mut at = (here - 12.0).max(0.0);
    (0..n)
        .filter_map(|i| {
            let kind = kinds.get(i % kinds.len().max(1)).copied()?;
            let side = if i % 2 == 0 { lane } else { -lane } * w / 4.0;
            let place = |d: f64| {
                let (p, a) = along(&road, d)?;
                Some(([p[0] + a.sin() * side, p[1] - a.cos() * side], a))
            };
            let ((p, a), (to, _)) = (place(at)?, place(at + 22.0)?);
            at += gap(kind);
            let u = |q: [f64; 2]| json!([q[0] * SCALE, q[1] * SCALE, 0.02]);
            Some(json!({"kind": "build", "name": "kendaraan",
                "args": {"kind": kind, "at": u(p), "rot": a.to_degrees()},
                "move": {"to": u(to)}}))
        })
        .collect()
}

/// People where the camera sees them: at the sides of the road when one runs through the
/// middle of the picture, else standing together in front of the camera.
///
/// # Complexity
/// O(P + n).
fn crowd(scene: &Value, front: [f64; 2], n: usize) -> Vec<Value> {
    let person = |i: usize, at: [f64; 2], face: [f64; 2]| {
        json!({"kind": "person", "at": [at[0] * SCALE, at[1] * SCALE, 0.0],
            "face": [face[0] * SCALE, face[1] * SCALE],
            "sex": if i.is_multiple_of(2) { "Male" } else { "Female" }, "style": "casual"})
    };
    let road = road_near(scene, front).filter(|(road, _, here)| {
        along(road, *here).is_some_and(|(p, _)| (p[0] - front[0]).hypot(p[1] - front[1]) < 15.0)
    });
    (0..n)
        .filter_map(|i| match &road {
            Some((road, w, here)) => {
                let (p, a) = along(road, (here - 6.0).max(0.0) + i as f64 * 1.7)?;
                let side =
                    if i % 2 == 0 { 1.0 } else { -1.0 } * (w / 2.0 + 1.6 + (i % 3) as f64 * 0.5);
                Some(person(i, [p[0] + a.sin() * side, p[1] - a.cos() * side], p))
            }
            None => {
                let turn = i as f64 * 2.4;
                let away = 1.2 + i as f64 * 0.45;
                let at = [front[0] + away * turn.cos(), front[1] + away * turn.sin()];
                Some(person(i, at, front))
            }
        })
        .collect()
}

/// Trees standing around where the camera looks, never inside a building.
///
/// # Complexity
/// O(n * B) for n trees and B buildings.
fn grove(scene: &Value, front: [f64; 2], n: usize) -> Value {
    let walls = solids(scene);
    let at: Vec<Value> = (0..n * 3)
        .map(|i| {
            let (turn, away) = (i as f64 * 2.4, 5.0 + (i % 5) as f64 * 3.5);
            [front[0] + away * turn.cos(), front[1] + away * turn.sin()]
        })
        .filter(|p| !walls.iter().any(|(outline, _)| inside_outline(*p, outline)))
        .take(n)
        .map(|p| json!([p[0] * SCALE, p[1] * SCALE, 0.0]))
        .collect();
    json!({"kind": "trees", "name": "tree_detailed", "size": 0.45, "at": at})
}

/// What one requirement puts in the shot, or `None` when a map film cannot show it.
///
/// # Complexity
/// O(P + n) (times the alternatives of an `Any`).
fn staged(
    req: &Req,
    scene: &Value,
    (look, front): ([f64; 2], [f64; 2]),
    real: bool,
    lane: f64,
) -> Option<Vec<Value>> {
    match req {
        Req::Any(options) => options
            .iter()
            .find_map(|r| staged(r, scene, (look, front), real, lane)),
        Req::Vehicle { kinds, min } => {
            Some(traffic(scene, look, kinds, *min, lane)).filter(|v| v.len() >= *min)
        }
        Req::People(n) => Some(crowd(scene, front, *n)).filter(|v| v.len() >= *n),
        Req::Trees(n) => Some(vec![grove(scene, front, (*n).max(7))]),
        Req::Builder(name) if real && REAL.contains(name) => {
            Some(vec![json!({"kind": "real", "name": name})])
        }
        _ => None,
    }
}

/// The props that show what a sentence names, in the way the story pipeline does it: every
/// thing the registry finds in the sentence is put in the shot (vehicles on the nearest road,
/// people beside it, a real building named on screen), and what cannot be shown is returned by
/// name so the sentence can be rewritten instead of talking about something unseen.
///
/// # Complexity
/// O(b * (R + P + n)) for b beats.
pub fn show_what_is_said(
    scene: &Value,
    sentence: &str,
    cam: &Value,
    real: bool,
    on_ground: bool,
) -> (Vec<Value>, Vec<&'static str>) {
    let look = [
        cam.pointer("/look/0")
            .and_then(Value::as_f64)
            .unwrap_or(0.0)
            / SCALE,
        cam.pointer("/look/1")
            .and_then(Value::as_f64)
            .unwrap_or(0.0)
            / SCALE,
    ];
    let eye = |i: usize| {
        cam.get("from")
            .and_then(|f| f.get(i))
            .and_then(Value::as_f64)
            .unwrap_or(0.0)
            / SCALE
    };
    // Where things on the ground are in the picture: partway to what the camera looks at (a
    // park is looked at on the ground itself), and never inside a building.
    let mut walls = solids(scene);
    walls.extend(
        scene["water"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|w| w["area"] == true)
            .map(|w| (line(&w["pts"]), 0.0)),
    );
    let spots = if on_ground {
        [1.0, 0.8, 0.55, 0.4]
    } else {
        [0.55, 0.4, 0.7, 0.25]
    };
    let spot = |k: f64| {
        [
            eye(0) + (look[0] - eye(0)) * k,
            eye(1) + (look[1] - eye(1)) * k,
        ]
    };
    let front = spots
        .iter()
        .map(|k| spot(*k))
        .find(|p| !walls.iter().any(|(outline, _)| inside_outline(*p, outline)))
        .unwrap_or_else(|| spot(0.55));
    let (mut props, mut unshown): (Vec<Value>, Vec<&'static str>) = (Vec::new(), Vec::new());
    let mut lane = 1.0;
    for beat in split_beats(sentence, MAX_WORDS) {
        for entry in extract(&beat) {
            if satisfied(&entry.req, &props) {
                continue;
            }
            match staged(&entry.req, scene, (look, front), real, lane) {
                Some(more) => {
                    props.extend(more);
                    lane += 0.6;
                }
                None if entry.hard => unshown.push(entry.id),
                None => {}
            }
        }
    }
    (props, unshown)
}

/// The film spec for a cleaned direction and the scene of its place. Every shot builds the
/// same area; the cameras come from [`camera_for`]. Each shot also records which view it
/// really got (`view_used`), so a missing park shows as an aerial shot, not as a lie.
///
/// # Complexity
/// O(S * P) for S shots.
pub fn plan_spec(direction: &Value, scene: &Value, radius: f64) -> Value {
    let key = "place";
    let light = direction["light"].as_str().unwrap_or("golden");
    let mut notes: Vec<String> = Vec::new();
    let shots: Vec<Value> = direction["shots"]
        .as_array()
        .map(|a| {
            a.iter()
                .enumerate()
                .map(|(i, s)| {
                    let asked = s["view"].as_str().unwrap_or("aerial");
                    let told = s["narration"].as_str().unwrap_or("");
                    let focus = spoken_landmark(scene, s["focus"].as_str().unwrap_or(""), told);
                    let focus = focus.as_str();
                    let (cam, name, used, matched) = camera_for(scene, asked, focus, i);
                    if used != asked {
                        notes.push(format!(
                            "shot {}: asked for {asked}, the place has none, so it is {used}",
                            i + 1
                        ));
                    } else if !matched {
                        notes.push(format!(
                            "shot {}: no building named '{focus}' on the map, showing '{name}'",
                            i + 1
                        ));
                    } else if used == "landmark"
                        && !says(s["narration"].as_str().unwrap_or(""), &name)
                    {
                        notes.push(format!(
                            "shot {}: the camera shows '{name}' but the sentence does not name it",
                            i + 1
                        ));
                    }
                    let shown = (used == "landmark" && matched).then_some(name.as_str());
                    let (things, unshown) = show_what_is_said(
                        scene,
                        told,
                        &cam,
                        shown.is_some() || used == "transit",
                        used == "park",
                    );
                    for id in &unshown {
                        notes.push(format!(
                            "shot {}: the sentence names '{id}' but a map film cannot show it; rewrite the sentence",
                            i + 1
                        ));
                    }
                    let mut props =
                        vec![json!({"kind": "build", "name": "osm", "args": {"area": key}})];
                    props.extend(things);
                    json!({
                        "id": format!("s{:02}_{}", i + 1, used),
                        "narration": s["narration"], "light": light, "ground": false,
                        "props": props, "unshown": unshown, "tag": shown.unwrap_or(""),
                        "camera": cam, "view_used": used, "view_asked": s["view"], "landmark": name,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    json!({
        "fps": 20, "title": direction["title"],
        "credit": "(c) OpenStreetMap contributors, ODbL",
        "areas": {key: {"query": direction["place"], "radius": radius}},
        "shots": shots, "notes": notes,
    })
}

/// The scene without the buildings that stand on any of `points` (metres): a building made
/// from a recipe takes the place of the plain box the map gave.
///
/// # Complexity
/// O(B * (n + k)) for B buildings of n corners and k points.
pub fn without_buildings(scene: &Value, points: &Value) -> Value {
    let points = line(points);
    let mut scene = scene.clone();
    if points.is_empty() {
        return scene;
    }
    if let Some(all) = scene.get_mut("buildings").and_then(Value::as_array_mut) {
        all.retain(|b| {
            let outline = line(&b["pts"]);
            !points.iter().any(|p| inside_outline(*p, &outline))
        });
    }
    scene
}

/// One use of a recipe object: where, turned how, and how much larger or smaller.
///
/// # Complexity
/// O(1).
fn recipe_prop(file: &Value, at: [f64; 2], turn: f64, grow: f64) -> Value {
    json!({"kind": "build", "name": "recipe", "args": {"file": file,
        "at": [at[0] * SCALE, at[1] * SCALE, 0.0], "rot": turn, "scale": SCALE * grow}})
}

/// Where the objects of a library stand in the place. A `landmark` object stands on the map
/// building of its name, facing the nearest road, sized to that building, and the map's own
/// box is marked to be left out. `roadside` objects (lamps) line the road near what a shot
/// looks at, and `road` objects (a becak) wait at its edge. Returns the notes of what was
/// placed; the props are added to the shots of `spec`.
///
/// # Complexity
/// O(o * (s * n + L)) for o objects, s shots, n copies and L landmarks.
pub fn place_objects(spec: &mut Value, scene: &Value, library: &[Value]) -> Vec<String> {
    let mut notes = Vec::new();
    let mut replaced: Vec<Value> = Vec::new();
    let looks: Vec<Option<[f64; 2]>> = spec["shots"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|shot| {
            let ground = shot["view_used"] != "aerial";
            let part = |i: usize| Some(shot.pointer("/camera/look")?.get(i)?.as_f64()? / SCALE);
            ground.then(|| Some([part(0)?, part(1)?])).flatten()
        })
        .collect();
    for item in library {
        let (name, file) = (item["name"].as_str().unwrap_or(""), &item["file"]);
        let mut per_shot: Vec<Vec<Value>> = vec![Vec::new(); looks.len()];
        match item["place"].as_str().unwrap_or("road") {
            "landmark" => {
                let found = scene["landmarks"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|l| {
                        l["name"].as_str().is_some_and(|n| {
                            !name.is_empty() && n.to_lowercase().contains(&name.to_lowercase())
                        })
                    });
                let Some(at) = found.and_then(|l| xy(&l["at"])) else {
                    notes.push(format!(
                        "object '{name}': no building of that name on the map"
                    ));
                    continue;
                };
                // Its front faces the main road: the nearest point of it, sampled every 4 m.
                let front_of = main_road(scene).and_then(|road| {
                    (0..400)
                        .filter_map(|i| along(&road, f64::from(i) * 4.0).map(|(p, _)| p))
                        .min_by(|p, q| {
                            let d = |r: &[f64; 2]| (r[0] - at[0]).hypot(r[1] - at[1]);
                            d(p).total_cmp(&d(q))
                        })
                });
                let toward =
                    front_of.map_or(-90.0, |p| (p[1] - at[1]).atan2(p[0] - at[0]).to_degrees());
                // The widest reach of the real outline against the longest side of the recipe.
                let reach = solids(scene)
                    .into_iter()
                    .find(|(outline, _)| inside_outline(at, outline))
                    .map(|(outline, _)| {
                        outline
                            .iter()
                            .map(|p| (p[0] - at[0]).hypot(p[1] - at[1]))
                            .fold(0.0, f64::max)
                            * 2.0
                    });
                let long = item["size_m"]
                    .get(0)
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0)
                    .max(item["size_m"].get(1).and_then(Value::as_f64).unwrap_or(0.0));
                let grow = match reach {
                    Some(r) if long > 0.0 => (r * 0.8 / long).clamp(0.5, 2.5),
                    _ => 1.0,
                };
                replaced.push(json!([at[0], at[1]]));
                // The shot about this building looks at its front, from across the road.
                if let Some(road) = front_of {
                    let (dx, dy) = (road[0] - at[0], road[1] - at[1]);
                    let far = dx.hypot(dy).max(1.0);
                    let stand = |extra: f64| {
                        [
                            at[0] + dx / far * (far + extra),
                            at[1] + dy / far * (far + extra),
                            3.0,
                        ]
                    };
                    let look = [at[0], at[1], 7.0];
                    // From the far edge of the road itself: further back stands inside the houses opposite.
                    let view = camera(stand(5.0), look, stand(2.0), look, 17.0);
                    for shot in spec["shots"].as_array_mut().into_iter().flatten() {
                        let about = shot["landmark"]
                            .as_str()
                            .is_some_and(|n| n.to_lowercase().contains(&name.to_lowercase()));
                        if let (true, Some(fields)) = (
                            about && shot["view_used"] == "landmark",
                            shot.as_object_mut(),
                        ) {
                            fields.insert("camera".to_owned(), view.clone());
                        }
                    }
                }
                for props in &mut per_shot {
                    props.push(recipe_prop(file, at, toward + 90.0, grow));
                }
                notes.push(format!(
                    "object '{name}': stands on its map building, {grow:.2} times its recipe size"
                ));
            }
            place => {
                let every = item["every_m"].as_f64().unwrap_or(25.0).max(4.0);
                let count = item["count"].as_u64().unwrap_or(2) as usize;
                for (props, look) in per_shot.iter_mut().zip(&looks) {
                    let Some((road, w, here)) = look.and_then(|l| road_near(scene, l)) else {
                        continue;
                    };
                    if place == "roadside" {
                        let first = ((here - 110.0).max(0.0) / every).ceil() as usize;
                        for i in first..first + (220.0 / every) as usize {
                            let Some((p, a)) = along(&road, i as f64 * every) else {
                                continue;
                            };
                            for side in [1.0, -1.0] {
                                let off = side * (w / 2.0 + 1.0);
                                let at = [p[0] + a.sin() * off, p[1] - a.cos() * off];
                                props.push(recipe_prop(file, at, a.to_degrees(), 1.0));
                            }
                        }
                    } else {
                        for i in 0..count {
                            let Some((p, a)) = along(&road, here + 6.0 + i as f64 * 7.0) else {
                                continue;
                            };
                            let off = w / 2.0 - 1.2;
                            let at = [p[0] + a.sin() * off, p[1] - a.cos() * off];
                            props.push(recipe_prop(file, at, a.to_degrees() + 90.0, 1.0));
                        }
                    }
                }
                notes.push(format!(
                    "object '{name}': placed along the road in ground-level shots"
                ));
            }
        }
        for (shot, props) in spec["shots"]
            .as_array_mut()
            .into_iter()
            .flatten()
            .zip(per_shot)
        {
            if let Some(all) = shot.get_mut("props").and_then(Value::as_array_mut) {
                all.extend(props);
            }
        }
    }
    if let Some(areas) = spec.get_mut("areas").and_then(Value::as_object_mut) {
        for area in areas.values_mut() {
            if let Some(fields) = area.as_object_mut() {
                fields.insert("replaced".to_owned(), json!(replaced));
            }
        }
    }
    notes
}

/// The notes of a direction that say a sentence names something its picture cannot show.
///
/// # Complexity
/// O(s) shots, each as [`plan_spec`].
pub fn unshown_notes(direction: &Value, scene: &Value) -> Vec<String> {
    plan_spec(direction, scene, 350.0)
        .get("notes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|n| n.contains("cannot show"))
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tiny place: one long main road along x, two buildings, a park, an entrance.
    fn scene() -> Value {
        json!({
            "buildings": [
                {"pts": [[40, 20], [60, 20], [60, 40], [40, 40]], "h": 30.0},
                {"pts": [[-80, -60], [-60, -60], [-60, -40], [-80, -40]], "h": 120.0}],
            "roads": [
                {"kind": "primary", "w": 11.0, "tunnel": false, "pts": [[-150, 5], [0, 5], [150, 5]]},
                {"kind": "residential", "w": 5.5, "tunnel": false, "pts": [[0, 0], [0, 300]]}],
            "landmarks": [{"name": "Menara Contoh", "at": [-70, -50], "h": 120.0}, {"name": "Toko Kecil", "at": [50, 30], "h": 12.0}],
            "parks": [{"pts": [[100, 100], [140, 100], [140, 140], [100, 140]]}],
            "entrances": [{"at": [20, -10]}],
        })
    }

    #[test]
    fn what_a_sentence_names_is_put_in_its_shot_and_the_rest_is_reported() {
        let s = scene();
        let cam = street(&s).unwrap_or_default();
        let said = "Bus dan sepeda motor melintas.";
        let (props, unshown) = show_what_is_said(&s, said, &cam, false, false);
        let kinds: Vec<&str> = props
            .iter()
            .filter_map(|p| p["args"]["kind"].as_str())
            .collect();
        let motors = kinds.iter().filter(|k| **k == "motor").count();
        assert!(kinds.contains(&"bus_tj") && motors >= 2, "{kinds:?}");
        assert!(unshown.is_empty(), "{unshown:?}");
        let beats = split_beats(said, MAX_WORDS);
        assert!(crate::objects::check_shot(&json!({"props": props}), &beats).is_empty());

        let (people, _) = show_what_is_said(&s, "Pejalan kaki beristirahat.", &cam, false, false);
        let (green, none) =
            show_what_is_said(&s, "Pepohonan memberi keteduhan.", &cam, false, true);
        let planted = green
            .iter()
            .find(|p| p["kind"] == "trees")
            .map(|p| p["at"].clone());
        assert!(planted.and_then(|a| a.as_array().map(Vec::len)) >= Some(5) && none.is_empty());
        let standing = people.iter().filter(|p| p["kind"] == "person").count();
        assert!(
            standing >= 3,
            "people are named, so they stand there: {people:?}"
        );

        let dug = "Terowongan digali dengan mesin bor.";
        let (_, unshown) = show_what_is_said(&s, dug, &cam, false, false);
        assert!(unshown.contains(&"terowongan"), "{unshown:?}");

        // objects from the library
        let d = clean_direction(
            &json!({"place": "X", "light": "noon", "title": [], "shots": [
            {"narration": "Dari atas.", "view": "aerial", "focus": ""},
            {"narration": "Di jalan.", "view": "street", "focus": ""}]}),
        )
        .unwrap_or_default();
        let mut spec = plan_spec(&d, &s, 350.0);
        let library = [
            json!({"name": "Menara Contoh", "place": "landmark", "file": "m.json", "size_m": [20, 10, 60]}),
            json!({"name": "lampu", "place": "roadside", "file": "l.json", "every_m": 25}),
            json!({"name": "Tugu Hilang", "place": "landmark", "file": "t.json"}),
        ];
        let said = place_objects(&mut spec, &s, &library);
        assert!(
            said.iter()
                .any(|n| n.contains("Tugu Hilang") && n.contains("no building")),
            "{said:?}"
        );
        let uses = |shot: usize, file: &str| {
            spec["shots"][shot]["props"].as_array().map_or(0, |all| {
                all.iter().filter(|p| p["args"]["file"] == file).count()
            })
        };
        assert_eq!(
            (uses(0, "m.json"), uses(1, "m.json")),
            (1, 1),
            "the building is in every shot"
        );
        assert_eq!(
            uses(0, "l.json"),
            0,
            "lamps are not set out for a view from above"
        );
        assert!(uses(1, "l.json") >= 4, "lamps line both sides of the road");
        assert_eq!(spec["areas"]["place"]["replaced"], json!([[-70.0, -50.0]]));
        let kept = without_buildings(&s, &spec["areas"]["place"]["replaced"]);
        assert_eq!(
            kept["buildings"].as_array().map(Vec::len),
            Some(1),
            "its plain box is left out"
        );

        let told = json!({"place": "X", "light": "noon", "title": [], "shots": [
            {"narration": dug, "view": "street", "focus": ""},
            {"narration": said, "view": "street", "focus": ""}]});
        let back = unshown_notes(&told, &s);
        assert_eq!(
            back.len(),
            2,
            "the tunnel and the drill of shot 1 go back: {back:?}"
        );
        assert!(back.iter().all(|n| n.starts_with("shot 1:")), "{back:?}");

        let (cam, _, _) = landmark(&s, "Menara Contoh").unwrap_or_default();
        let tall = "Menara Contoh adalah gedung tertinggi.";
        let (props, unshown) = show_what_is_said(&s, tall, &cam, true, false);
        assert!(unshown.is_empty());
        let has = |kind: &str, key: &str, value: &str| {
            props.iter().any(|p| p["kind"] == kind && p[key] == value)
        };
        assert!(
            has("real", "name", "gedung"),
            "the real building stands for it"
        );
        // Without the building in focus, a mall that is only talked about is not shown.
        let cam = street(&s).unwrap_or_default();
        let (_, unshown) = show_what_is_said(&s, "Ada plaza besar di sini.", &cam, false, false);
        assert_eq!(unshown, vec!["mal"]);
    }

    #[test]
    fn a_building_made_from_a_recipe_replaces_the_box_of_the_map() {
        let s = scene();
        let all = without_buildings(&s, &json!([]));
        assert_eq!(
            all["buildings"].as_array().map(Vec::len),
            Some(2),
            "nothing asked, nothing left out"
        );
        let one = without_buildings(&s, &json!([[50.0, 30.0]]));
        let left = one["buildings"].as_array().cloned().unwrap_or_default();
        assert_eq!(left.len(), 1);
        assert_eq!(
            left.first().map(|b| b["h"].clone()),
            Some(json!(120.0)),
            "the other one stays"
        );
        let none = without_buildings(&s, &json!([[500.0, 500.0]]));
        assert_eq!(
            none["buildings"].as_array().map(Vec::len),
            Some(2),
            "a point on no building"
        );
    }

    #[test]
    fn a_direction_is_cleaned_to_known_views_and_lights() {
        let raw = json!({"place": " Bandung ", "light": "disco", "title": ["A"], "shots": [
            {"narration": "Satu.", "view": "flying", "focus": ""},
            {"narration": "  ", "view": "street", "focus": ""},
            {"narration": "Dua.", "view": "park", "focus": "x"}]});
        let d = clean_direction(&raw).unwrap_or_default();
        assert_eq!(d["place"], "Bandung");
        assert_eq!(d["light"], "golden", "an unknown light falls back");
        assert_eq!(
            d["shots"].as_array().map(Vec::len),
            Some(2),
            "a shot that says nothing is dropped"
        );
        assert_eq!(
            d["shots"][0]["view"], "aerial",
            "an unknown view falls back"
        );
        assert!(clean_direction(&json!({"place": "", "shots": []})).is_err());
    }

    #[test]
    fn the_street_camera_sits_at_eye_height_on_the_main_road_looking_along_it() {
        let cam = street(&scene()).unwrap_or_default();
        let from = &cam["from"];
        let z = from[2].as_f64().unwrap_or(0.0) / SCALE;
        assert!((z - 2.4).abs() < 1e-9, "{z}");
        assert!(
            (from[1].as_f64().unwrap_or(9.0) / SCALE - 5.0).abs() < 1e-6,
            "on the road's line y = 5"
        );
        let (lx, fx) = (
            cam["look"][0].as_f64().unwrap_or(0.0),
            from[0].as_f64().unwrap_or(0.0),
        );
        assert!((lx - fx).abs() > 40.0 * SCALE, "it looks far ahead along x");
    }

    #[test]
    fn a_landmark_view_finds_the_named_building_or_the_tallest() {
        let (_, named, ok) = landmark(&scene(), "toko").unwrap_or_default();
        assert_eq!((named.as_str(), ok), ("Toko Kecil", true));
        let (_, tallest, _) = landmark(&scene(), "").unwrap_or_default();
        assert_eq!(tallest, "Menara Contoh");
        let (_, unknown, found) = landmark(&scene(), "tidak ada").unwrap_or_default();
        assert!(!found, "and it is reported as not matched");
        assert_eq!(
            unknown, "Menara Contoh",
            "an unknown name falls back to the tallest"
        );
    }

    #[test]
    fn a_camera_spot_is_never_inside_a_building_and_sees_its_target() {
        // A wall of tall buildings stands between the preferred side and the target.
        let scene = json!({"buildings": [
            {"pts": [[-30, 40], [30, 40], [30, 60], [-30, 60]], "h": 80.0},
            {"pts": [[-5, -5], [5, -5], [5, 5], [-5, 5]], "h": 20.0}]});
        let spot = clear_spot(
            &scene,
            [0.0, 0.0, 10.0],
            &[50.0],
            20.0,
            std::f64::consts::FRAC_PI_2,
        )
        .unwrap_or_default();
        let behind_wall = spot[1] > 35.0 && spot[0].abs() < 35.0;
        assert!(
            !behind_wall,
            "the preferred side is walled off, got {spot:?}"
        );
        assert!((spot[0].hypot(spot[1]) - 50.0).abs() < 1e-6);
        assert!(!inside_outline(
            [spot[0], spot[1]],
            &[[-30.0, 40.0], [30.0, 40.0], [30.0, 60.0], [-30.0, 60.0]]
        ));
    }

    #[test]
    fn a_view_the_place_cannot_give_becomes_an_aerial_shot_and_says_so() {
        let bare = json!({"buildings": [], "roads": [], "landmarks": [], "parks": [], "entrances": [], "stops": []});
        for asked in ["street", "park", "transit", "landmark"] {
            let (_, _, used, _) = camera_for(&bare, asked, "", 0);
            assert_eq!(used, "aerial", "{asked}");
        }
        let (_, _, used, _) = camera_for(&scene(), "park", "", 0);
        assert_eq!(used, "park");
    }

    #[test]
    fn the_facts_list_the_named_buildings_tallest_first_and_what_exists() {
        let f = map_facts(&scene());
        assert_eq!(f["named_buildings"][0], "Menara Contoh (120 m)");
        assert_eq!(f["parks"], 1);
        assert_eq!(f["metro_entrances"], 1);
        assert_eq!(f["trees"], 0);
    }

    #[test]
    fn a_shot_that_does_not_match_the_map_leaves_a_note() {
        let d = clean_direction(
            &json!({"place": "X", "light": "noon", "title": [], "shots": [
            {"narration": "Tugu.", "view": "landmark", "focus": "Tugu Yogya"},
            {"narration": "Stasiun.", "view": "transit", "focus": ""}]}),
        )
        .unwrap_or_default();
        let bare = json!({"buildings": [], "roads": [], "landmarks": [{"name": "Hotel A", "at": [0, 80], "h": 40.0}], "parks": [], "entrances": []});
        let spec = plan_spec(&d, &bare, 350.0);
        let notes = spec["notes"].as_array().cloned().unwrap_or_default();
        assert_eq!(
            notes.len(),
            3,
            "the station it names is not shown either: {notes:?}"
        );
        assert!(
            notes
                .first()
                .and_then(Value::as_str)
                .is_some_and(|n| n.contains("Hotel A"))
        );
    }

    #[test]
    fn a_landmark_sentence_that_does_not_name_its_building_leaves_a_note() {
        assert!(says(
            "Di sini berdiri MENARA Contoh yang tinggi.",
            "Menara Contoh"
        ));
        assert!(!says("Pasar ini ramai.", "Menara Contoh"));
        let d = clean_direction(
            &json!({"place": "X", "light": "noon", "title": [], "shots": [
            {"narration": "Pasar ini ramai.", "view": "landmark", "focus": "Menara Contoh"}]}),
        )
        .unwrap_or_default();
        let spec = plan_spec(&d, &scene(), 350.0);
        let note = spec["notes"][0].as_str().unwrap_or("").to_owned();
        assert!(note.contains("does not name it"), "{note}");
    }

    #[test]
    fn a_shot_finds_its_landmark_in_the_sentence_when_the_focus_is_useless() {
        let s = scene();
        assert_eq!(
            spoken_landmark(&s, "landmark", "Toko Kecil ini ramai."),
            "Toko Kecil"
        );
        assert_eq!(
            spoken_landmark(&s, "menara", "Toko Kecil ini ramai."),
            "menara"
        );
        assert_eq!(spoken_landmark(&s, "", "Tidak ada apa-apa."), "");
    }

    #[test]
    fn the_spec_has_one_shot_per_sentence_and_names_the_area_once() {
        let d = clean_direction(
            &json!({"place": "Kota X", "light": "dusk", "title": ["KOTA X"], "shots": [
            {"narration": "Dari atas.", "view": "aerial", "focus": ""},
            {"narration": "Di jalan.", "view": "street", "focus": ""}]}),
        )
        .unwrap_or_default();
        let spec = plan_spec(&d, &scene(), 350.0);
        assert_eq!(spec["shots"].as_array().map(Vec::len), Some(2));
        assert_eq!(spec["areas"]["place"]["query"], "Kota X");
        assert_eq!(spec["shots"][1]["light"], "dusk");
        assert_eq!(spec["shots"][1]["view_used"], "street");
        assert_eq!(spec["shots"][0]["props"][0]["args"]["area"], "place");
    }
}
