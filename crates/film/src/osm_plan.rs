//! From a request about a place to a film spec, for any place on the map.
//!
//! A model (local or Claude, whichever the studio uses) only decides *what to say and what to
//! look at*: the place name, the light and, per sentence, a kind of view (`aerial`, `street`,
//! `landmark`, `park`, `transit`) and perhaps a landmark name. It never writes coordinates.
//! The cameras are worked out here from the real map data, so they are inside the real place
//! whatever the city is, and a wrong guess by the model cannot put the camera in a field.

use std::collections::HashMap;

use serde_json::{Value, json};

use crate::beats::{MAX_WORDS, split_beats};
use crate::objects::{Req, extract, satisfied};
use crate::osm_mesh::SCALE;

/// The kinds of view a sentence may ask for.
pub const VIEWS: [&str; 5] = ["aerial", "street", "landmark", "park", "transit"];
/// Where a built object may stand: on its map building, beside the road, or at the kerb.
pub const OBJECT_PLACES: [&str; 3] = ["landmark", "roadside", "kerb"];
/// The light presets of the Blender side.
pub const LIGHTS: [&str; 4] = ["golden", "noon", "overcast", "dusk"];

/// The instructions given to the model that directs a film about a place.
pub const DIRECTOR_SKILL: &str = "You direct a short vertical film about a real place, built \
in 3D from OpenStreetMap. You are given what the map really holds. Write it as a small story \
with a walk through the place, not a list of facts: open with a hook from above, go down to the \
street, stop at two to four particular places, end with one closing thought. Use 6 to 9 shots. \
\nEvery shot has ONE subject that fills the frame, and its sentence is about that subject: say \
what it is and one concrete detail a visitor would notice there (what is sold, heard, eaten, \
ridden). 8 to 18 words, in the language of the request, warm and specific, never a brochure \
line such as 'offers many things for visitors'. Only say what is true of the place or widely \
known; never invent figures, dates or events. \
\nViews: aerial (the whole area from above; only for the first and last shot), street (eye \
level along the main road), landmark (one named building, seen from the street in front of it: \
put its exact name from the map list in focus), park (green space; only if the map has parks), \
transit (a station entrance or bus stop; only if the map has one). \
\nWhatever a sentence names must be in its picture. Cars, motorbikes, buses, taxis, people and \
trees you name are put there for you. A shop, mall, office, hotel or station you name must be \
the landmark in focus of that shot. Never name trains, tunnels, toll roads, construction or \
accidents. \
\nList in `objects` the things this place is known for that must be built for the film, 2 to 6 \
of them: every building you put in focus (place 'landmark', name exactly as in the map list), \
things that stand beside the road such as its typical street lamp (place 'roadside'), and \
typical vehicles or carts that wait at the kerb such as a becak or andong (place 'kerb'). Give \
each a short description of how it looks, in English because the model sites are English, \
except a thing that has a local name (becak, andong, angkringan): start its description with \
that Indonesian name, as sellers and photographers call it. Give the place as a name a map search finds, \
and the light that fits: golden, noon, overcast or dusk.";

/// The instructions given to the model that directs a film of a news report, shown at the
/// real place where it happened.
pub const NEWS_SKILL: &str = "You direct a short vertical news film. Its pictures are the real \
place where the event happened, built in 3D from OpenStreetMap; its narration is the report. \
You are given the report and what the map really holds. Tell it as a reporter standing there: \
open from above with where and when, go down to the street, give one fact per shot in the \
order a listener needs them, and end with what is still unknown or what comes next. Use 6 to 9 \
shots. \
\nEvery sentence states one fact that is in the request: 8 to 18 words, in the language of the \
request, neutral and plain. Never add a fact, a name, a number, a motive or a guess. A person \
the police suspect is called a suspect, never guilty; what is still being investigated is said \
to be so. Use the names and initials exactly as the request gives them. Never describe the act \
of violence, a body or a wound beyond what the request states, and never show them: the \
picture is the place, calm, after the event. \
\nViews: aerial (the whole area from above; only for the first and last shot), street (eye \
level along the main road), landmark (one named building, seen from the street in front of it: \
put its exact name from the map list in focus; only if the map list has a fitting one), park \
(only if the map has parks), transit (only if the map has one). Most shots of a news film are \
street shots. \
\nList in `objects` 2 to 5 things that mark the place of a police case and must be built for \
the film: a police patrol car, a police line barrier, a parked car the report names (place \
'kerb'); the street lamp of the neighbourhood (place 'roadside'); a building in focus, named \
exactly as in the map list (place 'landmark'). Never a weapon, never a person. Give each a \
short description of how it looks, in English because the model sites are English. Give the \
place as a name a map search finds, and the light that fits: golden, noon, overcast or dusk.";

/// The kinds of film a request can be: about a place, or a news report shown at its place.
pub const KINDS: [&str; 2] = ["place", "news"];

/// The director's instructions for a kind of film (see [`KINDS`]); anything unknown is a
/// film about a place.
///
/// # Complexity
/// O(1).
pub fn director_skill(kind: &str) -> &'static str {
    if kind == "news" {
        NEWS_SKILL
    } else {
        DIRECTOR_SKILL
    }
}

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
                "required": ["narration", "view", "focus", "subject"],
                "properties": {
                    "subject": {"type": "string"},
                    "narration": {"type": "string"},
                    "view": {"type": "string", "enum": VIEWS},
                    "focus": {"type": "string"}
                }
            }},
            "objects": {"type": "array", "items": {
                "type": "object",
                "required": ["name", "place", "looks"],
                "properties": {
                    "name": {"type": "string"},
                    "place": {"type": "string", "enum": OBJECT_PLACES},
                    "looks": {"type": "string"}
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
    let objects: Vec<Value> = raw["objects"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|o| {
            let name = o["name"].as_str().map(str::trim).filter(|n| !n.is_empty())?;
            let place = o["place"].as_str().filter(|p| OBJECT_PLACES.contains(p))?;
            Some(json!({"name": name, "place": place, "looks": o["looks"].as_str().unwrap_or("").trim()}))
        })
        .take(6)
        .collect();
    Ok(
        json!({"place": place, "light": light, "title": title.unwrap_or_default(), "shots": shots, "objects": objects}),
    )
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
    let subject = shot["subject"].as_str().map(str::trim).unwrap_or("");
    Some(json!({"narration": text, "view": view, "focus": focus, "subject": subject}))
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
fn street(scene: &Value, index: usize) -> Option<Value> {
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
    // A walking pace: what stands beside the camera stays in the picture.
    let ((p0, a0), (p1, _)) = (along(&road, start)?, along(&road, start + 6.0)?);
    let (ahead0, ahead1) = (along(&road, start + 70.0)?.0, along(&road, start + 95.0)?.0);
    // A walker's view from the pavement, not a car's from the middle of the road; every
    // other street shot is from the other side, further along, so no two look the same.
    let w = road_near(scene, p0).map_or(6.0, |(_, w, _)| w);
    let side = if index.is_multiple_of(2) { 1.0 } else { -1.0 } * (w / 2.0 + 1.6);
    let walls = solids(scene);
    let shift = |p: [f64; 2]| {
        let moved = [p[0] + a0.sin() * side, p[1] - a0.cos() * side];
        if walls
            .iter()
            .any(|(outline, _)| inside_outline(moved, outline))
        {
            p
        } else {
            moved
        }
    };
    let (p0, p1) = (shift(p0), shift(p1));
    Some(camera(
        [p0[0], p0[1], 1.7],
        [ahead0[0], ahead0[1], 6.0],
        [p1[0], p1[1], 1.7],
        [ahead1[0], ahead1[1], 6.0],
        24.0,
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
    if let Some(front) = street_front(scene, at, h) {
        return Some((front, name, matched));
    }
    Some((camera(from, target, closer, target, 24.0), name, matched))
}

/// The camera that looks at the front of something `width` by `height` metres at `target`,
/// from the side of `toward` (a point of the road in front of it), far enough back that the
/// whole front is in the upright frame. Across a narrow street that distance is not there at
/// eye height, so the camera then rises over the roofs opposite, like a drone holding still
/// in front of the building.
///
/// # Complexity
/// O(B * n) for the buildings it must not stand in.
fn front_view(scene: &Value, target: [f64; 2], toward: [f64; 2], width: f64, height: f64) -> Value {
    let (dx, dy) = (toward[0] - target[0], toward[1] - target[1]);
    let far = dx.hypot(dy).max(1.0);
    // A 20 mm lens on an upright frame sees about as wide as it is far away.
    let back = (width.max(height * 0.7) * 1.05).clamp(far + 2.0, 120.0);
    let spot = [target[0] + dx / far * back, target[1] + dy / far * back];
    // Over the roofs opposite as soon as it must stand behind them.
    let lifted = if back > far + 6.0 {
        (back * 0.35).max(14.0)
    } else {
        1.8
    };
    let over = solids(scene)
        .iter()
        .filter(|(outline, _)| inside_outline(spot, outline))
        .map(|(_, h)| h + 4.0)
        .fold(lifted, f64::max);
    let from = [spot[0], spot[1], over];
    let look = [target[0], target[1], (height * 0.45).clamp(2.0, 30.0)];
    let closer = [
        from[0] + (look[0] - from[0]) * 0.1,
        from[1] + (look[1] - from[1]) * 0.1,
        from[2] + (look[2] - from[2]) * 0.1,
    ];
    camera(from, look, closer, look, 20.0)
}

/// How wide the building standing at `at` is: the longest reach of its outline, or a shop's
/// width when the point is on no outline.
///
/// # Complexity
/// O(B * n).
fn width_at(scene: &Value, at: [f64; 2]) -> f64 {
    solids(scene)
        .into_iter()
        .find(|(outline, _)| inside_outline(at, outline))
        .map_or(14.0, |(outline, _)| {
            outline
                .iter()
                .map(|p| (p[0] - at[0]).hypot(p[1] - at[1]))
                .fold(0.0, f64::max)
                * 1.4
        })
}

/// The camera that looks at a building from the street in front of it. `None` when no street
/// is near.
///
/// # Complexity
/// O(P + B * n).
fn street_front(scene: &Value, at: [f64; 2], h: f64) -> Option<Value> {
    let (road, _, here) = road_near(scene, at)?;
    let (q, _) = along(&road, here)?;
    let far = (q[0] - at[0]).hypot(q[1] - at[1]);
    (3.0..=90.0)
        .contains(&far)
        .then(|| front_view(scene, at, q, width_at(scene, at), h))
}

/// The park camera: low at the edge of the largest park, looking across it.
///
/// # Complexity
/// O(P) for the park points.
fn park(scene: &Value) -> Option<Value> {
    let middle = |pts: &[[f64; 2]]| {
        let n = pts.len().max(1) as f64;
        [
            pts.iter().map(|p| p[0]).sum::<f64>() / n,
            pts.iter().map(|p| p[1]).sum::<f64>() / n,
        ]
    };
    // Only a park of this place: a forest or a golf course that merely touches the map
    // has its middle kilometres away, and a camera there films nothing.
    let reach = extent(scene) * 1.5;
    let biggest = scene["parks"]
        .as_array()?
        .iter()
        .map(|p| line(&p["pts"]))
        .filter(|pts| {
            let c = middle(pts);
            c[0].hypot(c[1]) <= reach
        })
        .max_by_key(Vec::len)?;
    let c = middle(&biggest);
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
or dusk) and a short title in up to three lines, in the language of the request. Give the \
kind too: 'news' when the request reports an event (a case, an accident, a decision, \
something that happened on a date), else 'place'. For news the place is where the event \
happened, as exact as a map search can find: the housing estate or street and its city; the \
title is a neutral headline.";

/// The schema of step one.
///
/// # Complexity
/// O(1).
pub fn place_schema() -> Value {
    json!({
        "type": "object", "required": ["place", "light", "title", "kind"],
        "properties": {
            "kind": {"type": "string", "enum": KINDS},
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
        "street" => (street(scene, index), String::new(), "street", true),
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

/// The nearest point of the segment a-b to `p`, and how far along the segment it is (0 to 1).
///
/// # Complexity
/// O(1).
fn on_segment(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> ([f64; 2], f64) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let u = if len2 > 0.0 {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    ([a[0] + dx * u, a[1] + dy * u], u)
}

/// Whether a road is one cars drive on (not a footway, path or cycleway).
///
/// # Complexity
/// O(1).
fn driven(road: &Value) -> bool {
    let on_foot = matches!(
        road["kind"].as_str(),
        Some("footway" | "pedestrian" | "path" | "cycleway" | "steps")
    );
    !on_foot && road["tunnel"] != true
}

/// Side of one square of the ground index, in metres.
const CELL: f64 = 16.0;
/// Side of one square of the index of what stands in a shot, in metres.
const STEP: f64 = 8.0;
/// The widest margin a question about the road may ask for, in metres.
const REACH: f64 = 4.0;

/// The squares of side `size` that the box from `low` to `high` touches.
///
/// # Complexity
/// O(c) for c squares.
fn squares(low: [f64; 2], high: [f64; 2], size: f64) -> impl Iterator<Item = (i64, i64)> {
    let at = |v: f64| (v / size).floor() as i64;
    let (x0, x1, y0, y1) = (at(low[0]), at(high[0]), at(low[1]), at(high[1]));
    (x0..=x1).flat_map(move |x| (y0..=y1).map(move |y| (x, y)))
}

/// Where nothing may be put, indexed once per place so that every later question looks only
/// at its own square of the map: the outlines of buildings and water, and the carriageways.
/// Without it each placed thing would be tried against every building and road of the place.
pub struct Ground {
    walls: Vec<Vec<[f64; 2]>>,
    at_walls: HashMap<(i64, i64), Vec<usize>>,
    lanes: Vec<([f64; 2], [f64; 2], f64)>,
    at_lanes: HashMap<(i64, i64), Vec<usize>>,
}

impl Ground {
    /// The index of a scene.
    ///
    /// # Complexity
    /// O(B * n + P + c): every outline point and road point once, plus the c squares they
    /// cover. Built once; nothing after it is linear in the size of the place.
    pub fn of(scene: &Value) -> Self {
        let mut ground = Self {
            walls: Vec::new(),
            at_walls: HashMap::new(),
            lanes: Vec::new(),
            at_lanes: HashMap::new(),
        };
        let water = scene["water"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|w| w["area"] == true);
        for area in scene["buildings"]
            .as_array()
            .into_iter()
            .flatten()
            .chain(water)
        {
            let outline = line(&area["pts"]);
            let fold = |pick: fn(f64, f64) -> f64, start: f64, i: usize| {
                outline
                    .iter()
                    .filter_map(|p| p.get(i))
                    .fold(start, |m, v| pick(m, *v))
            };
            let (low, high) = (
                [fold(f64::min, f64::MAX, 0), fold(f64::min, f64::MAX, 1)],
                [fold(f64::max, f64::MIN, 0), fold(f64::max, f64::MIN, 1)],
            );
            if outline.len() >= 3 {
                for square in squares(low, high, CELL) {
                    ground
                        .at_walls
                        .entry(square)
                        .or_default()
                        .push(ground.walls.len());
                }
                ground.walls.push(outline);
            }
        }
        for road in scene["roads"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|r| driven(r))
        {
            let half = road["w"].as_f64().unwrap_or(5.0) / 2.0;
            for s in line(&road["pts"]).windows(2) {
                let (Some(a), Some(b)) = (s.first(), s.get(1)) else {
                    continue;
                };
                let pad = half + REACH;
                let low = [a[0].min(b[0]) - pad, a[1].min(b[1]) - pad];
                let high = [a[0].max(b[0]) + pad, a[1].max(b[1]) + pad];
                for square in squares(low, high, CELL) {
                    ground
                        .at_lanes
                        .entry(square)
                        .or_default()
                        .push(ground.lanes.len());
                }
                ground.lanes.push((*a, *b, half));
            }
        }
        ground
    }

    /// Whether `p` (metres) is inside a building or water.
    ///
    /// # Complexity
    /// O(k * n) for the k outlines over the square of `p`; O(1) expected in a city.
    pub fn inside(&self, p: [f64; 2]) -> bool {
        squares(p, p, CELL)
            .filter_map(|square| self.at_walls.get(&square))
            .flatten()
            .filter_map(|i| self.walls.get(*i))
            .any(|outline| inside_outline(p, outline))
    }

    /// Whether `p` (metres) lies on a carriageway, with `margin` (at most [`REACH`]) to spare.
    ///
    /// # Complexity
    /// O(k) for the k road pieces near the square of `p`; O(1) expected.
    pub fn on_road(&self, p: [f64; 2], margin: f64) -> bool {
        squares(p, p, CELL)
            .filter_map(|square| self.at_lanes.get(&square))
            .flatten()
            .filter_map(|i| self.lanes.get(*i))
            .any(|(a, b, half)| {
                let (q, _) = on_segment(p, *a, *b);
                (q[0] - p[0]).hypot(q[1] - p[1]) < half + margin.min(REACH)
            })
    }

    /// Whether something of `radius` may stand at `p`: off the road, out of the walls and
    /// clear of what already stands in the shot.
    ///
    /// # Complexity
    /// O(1) expected: one square of each index.
    fn free(&self, taken: &Taken, p: [f64; 2], radius: f64) -> bool {
        !self.on_road(p, radius * 0.5)
            && !self.inside(p)
            && taken.touching(p, radius, 1.0).is_empty()
    }
}

/// One thing that stands in a shot: its centre, its radius and a tag.
type Stood = ([f64; 2], f64, usize);

/// What stands or drives in one shot, indexed by square: centres, radii and a tag.
#[derive(Clone, Default)]
struct Taken {
    cells: HashMap<(i64, i64), Vec<Stood>>,
    widest: f64,
}

impl Taken {
    /// The index of a list of centres and radii.
    ///
    /// # Complexity
    /// O(t).
    fn of(list: &[([f64; 2], f64)]) -> Self {
        let mut taken = Self::default();
        for (i, (p, r)) in list.iter().enumerate() {
            taken.push(*p, *r, i);
        }
        taken
    }

    /// Adds one thing.
    ///
    /// # Complexity
    /// O(1).
    fn push(&mut self, p: [f64; 2], radius: f64, tag: usize) {
        self.widest = self.widest.max(radius);
        for square in squares(p, p, STEP) {
            self.cells.entry(square).or_default().push((p, radius, tag));
        }
    }

    /// The tags of the things closer to `p` than `slack` times the two radii together.
    ///
    /// # Complexity
    /// O(k) for the k things in the squares around `p`; O(1) expected.
    fn touching(&self, p: [f64; 2], radius: f64, slack: f64) -> Vec<usize> {
        let far = radius + self.widest;
        squares([p[0] - far, p[1] - far], [p[0] + far, p[1] + far], STEP)
            .filter_map(|square| self.cells.get(&square))
            .flatten()
            .filter(|(q, r, _)| (q[0] - p[0]).hypot(q[1] - p[1]) < (r + radius) * slack)
            .map(|(_, _, tag)| *tag)
            .collect()
    }
}

/// The road for cars nearest to `near` (metres), measured to its line and not only to its
/// corners, preferring real streets over service lanes: its points, its width and how far
/// along it the nearest point is.
///
/// # Complexity
/// O(P) for P road points.
fn road_near(scene: &Value, near: [f64; 2]) -> Option<(Vec<[f64; 2]>, f64, f64)> {
    let mut best: Option<(f64, Vec<[f64; 2]>, f64, f64)> = None;
    for r in scene["roads"].as_array()?.iter().filter(|r| driven(r)) {
        let w = r["w"].as_f64().unwrap_or(0.0);
        if w < 5.0 {
            continue;
        }
        // A lane or yard is only taken when it is much nearer than a street.
        let lesser = matches!(
            r["kind"].as_str(),
            Some("service" | "living_street" | "track")
        );
        let pts = line(&r["pts"]);
        let mut run = 0.0;
        for s in pts.windows(2) {
            let (Some(a), Some(b)) = (s.first(), s.get(1)) else {
                continue;
            };
            let len = (b[0] - a[0]).hypot(b[1] - a[1]);
            let (q, u) = on_segment(near, *a, *b);
            let d = (q[0] - near[0]).hypot(q[1] - near[1]) + if lesser { 25.0 } else { 0.0 };
            if best.as_ref().is_none_or(|found| d < found.0) {
                best = Some((d, pts.clone(), w, run + len * u));
            }
            run += len;
        }
    }
    best.map(|(_, pts, w, run)| (pts, w, run))
}

/// Vehicles of `kinds` driving along the road nearest to where the camera looks. A stretch
/// of road the map draws through a building (a gate, a roof over the lane) is left empty:
/// the next vehicle starts past it.
///
/// # Complexity
/// O(P + n) for P road points and n vehicles (at most 4 n places are tried).
fn traffic(
    scene: &Value,
    ground: &Ground,
    look: [f64; 2],
    kinds: &[&str],
    (n, lane): (usize, f64),
) -> Vec<Value> {
    let Some((road, w, here)) = road_near(scene, look) else {
        return Vec::new();
    };
    let gap = |k: &str| match k {
        "motor" | "bajaj" => 5.0,
        "bus_tj" | "kopaja" | "metromini" | "truk" => 17.0,
        _ => 9.0,
    };
    let mut at = (here - 12.0).max(0.0);
    let mut placed = 0;
    (0..n * 4)
        .filter_map(|_| {
            if placed >= n {
                return None;
            }
            let i = placed;
            let kind = kinds.get(i % kinds.len().max(1)).copied()?;
            // Always inside its own lane: never over the kerb, however many streams there are.
            let reach = (w / 2.0 - vehicle_size(kind).0 - 0.2).max(0.0);
            let side = (if i % 2 == 0 { lane } else { -lane } * w / 4.0).clamp(-reach, reach);
            let place = |d: f64| {
                let (p, a) = along(&road, d)?;
                Some(([p[0] + a.sin() * side, p[1] - a.cos() * side], a))
            };
            let ((p, a), (to, _)) = (place(at)?, place(at + 22.0)?);
            at += gap(kind);
            if vehicle_track(p, to, kind)
                .iter()
                .any(|(q, _)| ground.inside(*q))
            {
                return None;
            }
            placed += 1;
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
fn crowd(scene: &Value, ground: &Ground, front: [f64; 2], n: usize, busy: &Taken) -> Vec<Value> {
    let person = |i: usize, at: [f64; 2], face: [f64; 2]| {
        json!({"kind": "person", "at": [at[0] * SCALE, at[1] * SCALE, 0.0],
            "face": [face[0] * SCALE, face[1] * SCALE],
            "sex": if i.is_multiple_of(2) { "Male" } else { "Female" }, "style": "casual"})
    };
    let road = road_near(scene, front).filter(|(road, _, here)| {
        along(road, *here).is_some_and(|(p, _)| (p[0] - front[0]).hypot(p[1] - front[1]) < 15.0)
    });
    let mut taken = busy.clone();
    let mut people = Vec::new();
    // Along the pavement of the road in view, else around where the camera looks; always off
    // the carriageway and out of the walls.
    for i in 0..n * 12 {
        if people.len() >= n {
            break;
        }
        let (at, face) = match &road {
            Some((road, w, here)) => {
                let Some((p, a)) = along(road, here + 2.0 + (i / 2) as f64 * 1.9) else {
                    continue;
                };
                let side = if i.is_multiple_of(2) { 1.0 } else { -1.0 }
                    * (w / 2.0 + 1.5 + (i % 3) as f64 * 0.7);
                ([p[0] + a.sin() * side, p[1] - a.cos() * side], p)
            }
            None => {
                let (turn, away) = (i as f64 * 2.4, 1.2 + i as f64 * 0.45);
                (
                    [front[0] + away * turn.cos(), front[1] + away * turn.sin()],
                    front,
                )
            }
        };
        if ground.free(&taken, at, 0.45) {
            taken.push(at, 0.45, 0);
            people.push(person(people.len(), at, face));
        }
    }
    people
}

/// Trees standing around where the camera looks, never inside a building.
///
/// # Complexity
/// O(n * B) for n trees and B buildings.
fn grove(ground: &Ground, front: [f64; 2], n: usize, busy: &Taken) -> Value {
    let at: Vec<Value> = (0..n * 6)
        .map(|i| {
            let (turn, away) = (i as f64 * 2.4, 5.0 + (i % 5) as f64 * 3.5);
            [front[0] + away * turn.cos(), front[1] + away * turn.sin()]
        })
        .filter(|p| ground.free(busy, *p, 1.2))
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
    (ground, busy): (&Ground, &Taken),
) -> Option<Vec<Value>> {
    match req {
        Req::Any(options) => options
            .iter()
            .find_map(|r| staged(r, scene, (look, front), real, lane, (ground, busy))),
        Req::Vehicle { kinds, min } => {
            Some(traffic(scene, ground, look, kinds, (*min, lane))).filter(|v| v.len() >= *min)
        }
        Req::People(n) => Some(crowd(scene, ground, front, *n, busy)).filter(|v| v.len() >= *n),
        Req::Trees(n) => Some(vec![grove(ground, front, (*n).max(7), busy)]),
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
    show_on(&Ground::of(scene), scene, sentence, cam, (real, on_ground))
}

/// [`show_what_is_said`] on a ground index that is already built, so a film of many shots
/// indexes its place once.
///
/// # Complexity
/// O(b * (R + P + n)) for b beats; nothing in it is linear in the buildings.
fn show_on(
    ground: &Ground,
    scene: &Value,
    sentence: &str,
    cam: &Value,
    (real, on_ground): (bool, bool),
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
    // Where the picture is. A park is looked at on the ground itself; a close or raised
    // camera looks at its subject, so things stand just in front of it; a walker's camera
    // looking far down the street has its picture a few steps ahead of itself.
    let reach = (look[0] - eye(0)).hypot(look[1] - eye(1)).max(1.0);
    let spots = if on_ground {
        [1.0, 0.8, 0.55, 0.4, 0.3]
    } else if reach > 30.0 && eye(2) < 4.0 {
        [12.0 / reach, 17.0 / reach, 8.0 / reach, 24.0 / reach, 0.55]
    } else {
        [0.92, 0.84, 0.74, 0.62, 0.5]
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
        .find(|p| !ground.inside(*p))
        .unwrap_or_else(|| spot(0.55));
    let (mut props, mut unshown): (Vec<Value>, Vec<&'static str>) = (Vec::new(), Vec::new());
    let mut lane = 1.0;
    // Vehicles first: people and trees are then put clear of where the traffic runs.
    let mut named: Vec<_> = split_beats(sentence, MAX_WORDS)
        .iter()
        .flat_map(|beat| extract(beat))
        .collect();
    named.sort_by_key(|entry| !matches!(entry.req, Req::Vehicle { .. }));
    {
        for entry in named {
            if satisfied(&entry.req, &props) {
                continue;
            }
            let busy = Taken::of(&standing(&json!({"props": props})));
            match staged(
                &entry.req,
                scene,
                (look, front),
                real,
                lane,
                (ground, &busy),
            ) {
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
    // Indexed once for the whole film, not once per shot.
    let ground = Ground::of(scene);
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
                    let (things, unshown) = show_on(
                        &ground,
                        scene,
                        told,
                        &cam,
                        (shown.is_some() || used == "transit", used == "park"),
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
                        "narration": s["narration"], "subject": s["subject"],
                        "light": light, "ground": false,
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
fn recipe_prop(item: &Value, at: [f64; 2], turn: f64, grow: f64, role: &str, radius: f64) -> Value {
    // A ready-made model is fitted to its size in metres by the builder; a recipe is in metres.
    let model = item["kind"] == "model";
    let mut args = json!({"file": item["file"],
        "at": [at[0] * SCALE, at[1] * SCALE, 0.0], "rot": turn, "scale": SCALE * grow});
    if let (true, Some(fields)) = (model, args.as_object_mut()) {
        fields.insert("size_m".to_owned(), item["size_m"].clone());
    }
    json!({"kind": "build", "name": if model { "model" } else { "recipe" }, "role": role,
        "radius_m": radius, "args": args})
}

/// Where the objects of a library stand in the place. A `landmark` object stands on the map
/// building of its name, facing the nearest road, sized to that building, and the map's own
/// box is marked to be left out. `roadside` objects (lamps) line the road near what a shot
/// looks at, and `road` objects (a becak) wait at its edge. Returns the notes of what was
/// placed; the props are added to the shots of `spec`.
///
/// # Complexity
/// O(B * n + P) once for the ground index, then O(o * (s * (c + R) + L)) for o objects, s
/// shots, c copies, R roads and L landmarks: no copy is tried against the whole place.
pub fn place_objects(spec: &mut Value, scene: &Value, library: &[Value]) -> Vec<String> {
    let mut notes = Vec::new();
    let ground = Ground::of(scene);
    let mut replaced: Vec<Value> = Vec::new();
    // The shots a kerb object already took the camera of.
    let mut closed: Vec<usize> = Vec::new();
    let looks: Vec<Option<[f64; 2]>> = spec["shots"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|shot| {
            let ground = shot["view_used"] != "aerial";
            let part = |key: &str, i: usize| Some(shot.pointer(key)?.get(i)?.as_f64()? / SCALE);
            // Where the picture is: what a close shot looks at, or 14 m ahead of a camera
            // that looks far down the street.
            let ahead = || {
                let (from, look) = (
                    [part("/camera/from", 0)?, part("/camera/from", 1)?],
                    [part("/camera/look", 0)?, part("/camera/look", 1)?],
                );
                let far = (look[0] - from[0]).hypot(look[1] - from[1]).max(1.0);
                let k = (14.0 / far).min(1.0);
                Some([
                    from[0] + (look[0] - from[0]) * k,
                    from[1] + (look[1] - from[1]) * k,
                ])
            };
            ground.then(ahead).flatten()
        })
        .collect();
    for item in library {
        let name = item["name"].as_str().unwrap_or("");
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
                let wide = match reach {
                    Some(r) if long > 0.0 => (r * 0.8 / long).clamp(0.5, 2.5),
                    _ => 1.0,
                };
                // Never taller than the real building by much: a wide footprint does not
                // make a mall a tower.
                let tall = item["size_m"].get(2).and_then(Value::as_f64).unwrap_or(0.0);
                let real = found.and_then(|l| l["h"].as_f64()).unwrap_or(12.0).max(6.0) * 1.3;
                let grow = if tall > 0.0 {
                    wide.min(real / tall).max(0.4)
                } else {
                    wide
                };
                replaced.push(json!([at[0], at[1]]));
                let size =
                    |i: usize| item["size_m"].get(i).and_then(Value::as_f64).unwrap_or(8.0) * grow;
                // Its front stands where the real front is: the edge of the outline towards
                // the road, found by walking out from the middle.
                let stood = front_of.map_or(at, |road| {
                    let (dx, dy) = (road[0] - at[0], road[1] - at[1]);
                    let far = dx.hypot(dy).max(1.0);
                    let outline = solids(scene)
                        .into_iter()
                        .map(|(o, _)| o)
                        .find(|o| inside_outline(at, o));
                    let edge = outline.map_or(0.0, |o| {
                        (0..400)
                            .map(|i| f64::from(i) * 0.5)
                            .find(|d| {
                                !inside_outline([at[0] + dx / far * d, at[1] + dy / far * d], &o)
                            })
                            .unwrap_or(0.0)
                    });
                    let out =
                        (edge - size(1) / 2.0).clamp(0.0, (far - size(1) / 2.0 - 4.0).max(0.0));
                    [at[0] + dx / far * out, at[1] + dy / far * out]
                });
                // The shot about this building looks at its whole front.
                if let Some(road) = front_of {
                    let view = front_view(scene, stood, road, size(0), size(2));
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
                    props.push(recipe_prop(
                        item,
                        stood,
                        toward + 90.0,
                        grow,
                        "landmark",
                        0.0,
                    ));
                }
                notes.push(format!(
                    "object '{name}': stands on its map building, {grow:.2} times its recipe size"
                ));
            }
            place => {
                let every = item["every_m"].as_f64().unwrap_or(25.0).max(4.0);
                let count = item["count"].as_u64().unwrap_or(2) as usize;
                let size = |i: usize| item["size_m"].get(i).and_then(Value::as_f64).unwrap_or(1.0);
                let radius = (size(0).max(size(1)) / 2.0).clamp(0.3, 4.0);
                let mut views: Vec<(usize, Value)> = Vec::new();
                for (index, ((props, look), shot)) in per_shot
                    .iter_mut()
                    .zip(&looks)
                    .zip(spec["shots"].as_array().into_iter().flatten())
                    .enumerate()
                {
                    let Some((road, w, here)) = look.and_then(|l| road_near(scene, l)) else {
                        continue;
                    };
                    let mut taken = Taken::of(&standing(shot));
                    // Nothing right in front of the lens: the camera takes its own place.
                    let lens =
                        |key: &str| shot.get("camera").and_then(|c| c.get(key)).and_then(metres);
                    for eye in [lens("from"), lens("to")].into_iter().flatten() {
                        taken.push(eye, 6.0, 0);
                    }
                    // The first clear place beside the road at `d` metres along it, on `side`.
                    let beside = |d: f64, side: f64, taken: &mut Taken| {
                        let (p, a) = along(&road, d)?;
                        let at = [1.2, 2.0, 3.0, 4.2]
                            .iter()
                            .map(|extra| {
                                let off = side * (w / 2.0 + radius + extra);
                                [p[0] + a.sin() * off, p[1] - a.cos() * off]
                            })
                            .find(|at| ground.free(taken, *at, radius))?;
                        taken.push(at, radius, 0);
                        Some((at, a))
                    };
                    if place == "roadside" {
                        let first = ((here - 110.0).max(0.0) / every).ceil() as usize;
                        for i in first..first + (220.0 / every) as usize {
                            for side in [1.0, -1.0] {
                                if let Some((at, a)) = beside(i as f64 * every, side, &mut taken) {
                                    props.push(recipe_prop(
                                        item,
                                        at,
                                        a.to_degrees(),
                                        1.0,
                                        "roadside",
                                        radius,
                                    ));
                                }
                            }
                        }
                    } else {
                        // Waiting at the kerb, off the lanes, so that traffic passes it.
                        let mut put = 0;
                        let mut first: Option<([f64; 2], f64, f64)> = None;
                        for i in 0..count * 8 {
                            if put >= count {
                                break;
                            }
                            let side = if i.is_multiple_of(2) { 1.0 } else { -1.0 };
                            if let Some((at, a)) =
                                beside(here + 8.0 + i as f64 * 4.0, side, &mut taken)
                            {
                                props.push(recipe_prop(
                                    item,
                                    at,
                                    a.to_degrees() + 90.0,
                                    1.0,
                                    "kerb",
                                    radius,
                                ));
                                put += 1;
                                first = first.or(Some((at, a, side)));
                            }
                        }
                        // A street shot whose sentence names it, or whose director put it in
                        // the picture (a report never names its props), goes close to the
                        // first one: the first object so named keeps the shot.
                        let says = |key: &str| {
                            shot[key]
                                .as_str()
                                .is_some_and(|n| n.to_lowercase().contains(&name.to_lowercase()))
                        };
                        let named = !name.is_empty() && (says("narration") || says("subject"));
                        let open =
                            !views.iter().any(|(i, _)| *i == index) && !closed.contains(&index);
                        if let (true, true, "street", Some((at, a, side))) =
                            (named, open, shot["view_used"].as_str().unwrap_or(""), first)
                        {
                            // From along the road and a little toward it, still off the
                            // lanes: a three-quarter view, not a flat front.
                            let stand = |d: f64| {
                                let toward = -side * d * 0.4;
                                [
                                    at[0] + a.cos() * d + a.sin() * toward,
                                    at[1] + a.sin() * d - a.cos() * toward,
                                    1.5,
                                ]
                            };
                            let look = [at[0], at[1], size(2) * 0.55];
                            views.push((index, camera(stand(6.5), look, stand(5.0), look, 32.0)));
                        }
                    }
                }
                for (index, view) in views {
                    closed.push(index);
                    if let Some(fields) =
                        spec["shots"].get_mut(index).and_then(Value::as_object_mut)
                    {
                        fields.insert("camera".to_owned(), view);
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

/// Half the width and the whole length of a vehicle of `kind`, in metres, with a little room.
///
/// # Complexity
/// O(1).
fn vehicle_size(kind: &str) -> (f64, f64) {
    match kind {
        "bus_tj" | "kopaja" | "metromini" | "truk" => (1.6, 11.0),
        "motor" | "bajaj" => (0.7, 2.2),
        _ => (1.2, 4.6),
    }
}

/// The ground a vehicle sweeps from `a` to `b`: circles of half its width, a step apart,
/// from its tail at the start to its nose at the end.
///
/// # Complexity
/// O(d) for a path of d metres.
fn vehicle_track(a: [f64; 2], b: [f64; 2], kind: &str) -> Vec<([f64; 2], f64)> {
    let (half, length) = vehicle_size(kind);
    let run = (b[0] - a[0]).hypot(b[1] - a[1]);
    // A parked vehicle has no direction of its own here: it takes a round place.
    if run < 0.5 {
        return vec![(a, length / 2.0)];
    }
    let (ux, uy) = ((b[0] - a[0]) / run, (b[1] - a[1]) / run);
    let steps = ((run + length) / 1.5).ceil() as usize;
    (0..=steps)
        .map(|i| {
            let d = -length / 2.0 + i as f64 * 1.5;
            ([a[0] + ux * d, a[1] + uy * d], half)
        })
        .collect()
}

/// A point of a prop in metres, from its scene units.
///
/// # Complexity
/// O(1).
fn metres(at: &Value) -> Option<[f64; 2]> {
    Some([at.get(0)?.as_f64()? / SCALE, at.get(1)?.as_f64()? / SCALE])
}

/// What already stands or drives in a shot: centres and radii in metres. A moving vehicle
/// takes its whole path.
///
/// # Complexity
/// O(p) for p props.
fn standing(shot: &Value) -> Vec<([f64; 2], f64)> {
    let mut taken = Vec::new();
    for prop in shot["props"].as_array().into_iter().flatten() {
        match (prop["kind"].as_str(), prop["name"].as_str()) {
            (Some("person"), _) => taken.extend(metres(&prop["at"]).map(|p| (p, 0.45))),
            (Some("trees"), _) => {
                taken.extend(
                    prop["at"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(metres)
                        .map(|p| (p, 1.2)),
                );
            }
            (Some("build"), Some("kendaraan")) => {
                let kind = prop
                    .pointer("/args/kind")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let (Some(a), to) = (
                    prop.pointer("/args/at").and_then(metres),
                    prop.pointer("/move/to").and_then(metres),
                ) else {
                    continue;
                };
                taken.extend(vehicle_track(a, to.unwrap_or(a), kind));
            }
            (Some("build"), Some("recipe" | "model")) if prop["role"] != "landmark" => {
                taken.extend(
                    prop.pointer("/args/at")
                        .and_then(metres)
                        .map(|p| (p, prop["radius_m"].as_f64().unwrap_or(1.0))),
                );
            }
            _ => {}
        }
    }
    taken
}

/// The guard rail of a place film: every fault in where things were put, whoever put them.
/// People, trees and roadside objects may not stand on a carriageway or inside a building;
/// vehicles must be on a road; nothing may stand in another thing or in a vehicle's path.
/// An empty answer means the layout may be rendered.
///
/// # Complexity
/// O(B * n + P) once for the ground index, then O(t) expected for the t things of all shots:
/// each is asked about its own square of the map and of the shot, never about every building,
/// road or other thing. (The worst case, everything heaped in one square, is O(t^2).)
pub fn layout_faults(spec: &Value, scene: &Value) -> Vec<String> {
    let replaced = spec
        .pointer("/areas/place/replaced")
        .cloned()
        .unwrap_or(Value::Null);
    let ground = Ground::of(&without_buildings(scene, &replaced));
    let mut faults = Vec::new();
    for shot in spec["shots"].as_array().into_iter().flatten() {
        let id = shot["id"].as_str().unwrap_or("?");
        // (what, where, radius, is a vehicle)
        let mut things: Vec<(String, [f64; 2], f64, bool)> = Vec::new();
        for prop in shot["props"].as_array().into_iter().flatten() {
            match (prop["kind"].as_str(), prop["name"].as_str()) {
                (Some("person"), _) => things
                    .extend(metres(&prop["at"]).map(|p| ("a person".to_owned(), p, 0.45, false))),
                (Some("trees"), _) => things.extend(
                    prop["at"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(metres)
                        .map(|p| ("a tree".to_owned(), p, 1.0, false)),
                ),
                (Some("build"), Some("kendaraan")) => {
                    let kind = prop
                        .pointer("/args/kind")
                        .and_then(Value::as_str)
                        .unwrap_or("vehicle");
                    let (Some(a), to) = (
                        prop.pointer("/args/at").and_then(metres),
                        prop.pointer("/move/to").and_then(metres),
                    ) else {
                        continue;
                    };
                    things.extend(
                        vehicle_track(a, to.unwrap_or(a), kind)
                            .into_iter()
                            .map(|(p, r)| (kind.to_owned(), p, r, true)),
                    );
                }
                (Some("build"), Some("recipe" | "model")) if prop["role"] != "landmark" => {
                    let what = format!("a {} object", prop["role"].as_str().unwrap_or("recipe"));
                    things.extend(
                        prop.pointer("/args/at")
                            .and_then(metres)
                            .map(|p| (what, p, prop["radius_m"].as_f64().unwrap_or(1.0), false)),
                    );
                }
                _ => {}
            }
        }
        for (what, p, _, vehicle) in &things {
            if *vehicle && !ground.on_road(*p, 1.0) {
                faults.push(format!("{id}: {what} drives off the road"));
            } else if !*vehicle && ground.on_road(*p, 0.0) {
                faults.push(format!("{id}: {what} stands on the road"));
            }
            if ground.inside(*p) {
                faults.push(format!("{id}: {what} is inside a building"));
            }
        }
        let mut seen = Taken::default();
        for (i, (what, p, r, vehicle)) in things.iter().enumerate() {
            for (other, _, _, moving) in seen
                .touching(*p, *r, 0.9)
                .iter()
                .filter_map(|j| things.get(*j))
            {
                // Two points of the same traffic stream are not a collision.
                if !(*vehicle && *moving) {
                    faults.push(format!("{id}: {other} and {what} are in the same place"));
                }
            }
            seen.push(*p, *r, i);
        }
    }
    faults.sort();
    faults.dedup();
    faults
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

    #[test]
    fn a_park_far_outside_the_place_is_not_filmed() {
        let mut s = scene();
        if let Some(fields) = s.as_object_mut() {
            fields.insert(
                "parks".to_owned(),
                json!([{"pts": [[4000, 4000], [4100, 4000], [4100, 4100], [4000, 4100], [4050, 4150]]}]),
            );
        }
        assert!(
            park(&s).is_none(),
            "its middle is kilometres from the place"
        );
    }

    #[test]
    fn traffic_leaves_the_road_under_a_building_empty() {
        // A gate is mapped as a building across the road at x = 0..12.
        let mut s = scene();
        if let Some(all) = s["buildings"].as_array_mut() {
            all.push(json!({"pts": [[0, -2], [12, -2], [12, 12], [0, 12]], "h": 6.0}));
        }
        let ground = Ground::of(&s);
        let cars = traffic(&s, &ground, [0.0, 5.0], &["mpv", "sedan"], (4, 1.0));
        assert_eq!(cars.len(), 4, "the cars are still there, past the gate");
        let spec = json!({"shots": [{"id": "s", "props": cars}]});
        let faults = layout_faults(&spec, &s);
        assert!(
            !faults.iter().any(|f| f.contains("inside a building")),
            "{faults:?}"
        );
    }

    #[test]
    fn a_news_request_gets_the_reporter_and_anything_else_the_guide() {
        assert_eq!(director_skill("news"), NEWS_SKILL);
        assert_eq!(director_skill("place"), DIRECTOR_SKILL);
        assert_eq!(director_skill(""), DIRECTOR_SKILL);
        assert!(NEWS_SKILL.contains("suspect") && NEWS_SKILL.contains("Never add a fact"));
        let schema = place_schema();
        assert_eq!(schema["properties"]["kind"]["enum"], json!(KINDS));
        assert!(
            schema["required"]
                .as_array()
                .is_some_and(|r| r.contains(&json!("kind")))
        );
    }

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
        let cam = street(&s, 0).unwrap_or_default();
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

        // A report does not name its props: the director's subject brings the camera close.
        let report = clean_direction(
            &json!({"place": "X", "light": "noon", "title": [], "shots": [
            {"narration": "Polisi menetapkan tersangka.", "view": "street", "focus": "",
             "subject": "A police patrol car parked at the kerb"},
            {"narration": "Kasus masih didalami.", "view": "street", "focus": "",
             "subject": "Quiet street"}]}),
        )
        .unwrap_or_default();
        let mut news = plan_spec(&report, &s, 350.0);
        let far = news["shots"][0]["camera"].clone();
        let car = [
            json!({"name": "police patrol car", "place": "kerb", "file": "c.json",
            "size_m": [1.8, 4.5, 1.5], "count": 1}),
        ];
        place_objects(&mut news, &s, &car);
        assert_ne!(
            news["shots"][0]["camera"], far,
            "the camera went to the car"
        );
        assert_eq!(news["shots"][0]["camera"]["lens"], 32.0);
        assert_ne!(
            news["shots"][1]["camera"]["lens"], 32.0,
            "not named, not moved"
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
        let cam = street(&s, 0).unwrap_or_default();
        let (_, unshown) = show_what_is_said(&s, "Ada plaza besar di sini.", &cam, false, false);
        assert_eq!(unshown, vec!["mal"]);
    }

    #[test]
    fn the_guard_rail_names_things_on_the_road_in_walls_or_in_each_other() {
        let s = scene();
        let u = |x: f64, y: f64| json!([x * SCALE, y * SCALE, 0.0]);
        let shot =
            |props: Value| json!({"areas": {"place": {}}, "shots": [{"id": "s1", "props": props}]});
        let bad = shot(json!([
            {"kind": "person", "at": u(10.0, 5.0)},
            {"kind": "person", "at": u(50.0, 30.0)},
            {"kind": "build", "name": "recipe", "role": "kerb", "radius_m": 1.3, "args": {"at": u(0.0, 20.0)}},
            {"kind": "person", "at": u(0.5, 20.0)},
            {"kind": "build", "name": "kendaraan", "args": {"kind": "mpv", "at": u(-40.0, 60.0)}}]));
        let faults = layout_faults(&bad, &s);
        let has = |part: &str| faults.iter().any(|f| f.contains(part));
        assert!(has("a person stands on the road"), "{faults:?}");
        assert!(has("a person is inside a building"), "{faults:?}");
        assert!(has("are in the same place"), "{faults:?}");
        assert!(has("mpv drives off the road"), "{faults:?}");
        let good = shot(json!([
            {"kind": "person", "at": u(10.0, 14.0)},
            {"kind": "build", "name": "kendaraan", "args": {"kind": "mpv", "at": u(-40.0, 5.0)}, "move": {"to": u(-10.0, 5.0)}}]));
        assert_eq!(layout_faults(&good, &s), Vec::<String>::new());
    }

    #[test]
    fn the_ground_index_answers_as_a_full_search_does_and_stays_fast_on_a_city() {
        // A city of 40,000 buildings in blocks, with a road between every row of blocks.
        let mut buildings = Vec::new();
        let mut roads = Vec::new();
        for i in 0..200 {
            let y = f64::from(i) * 30.0;
            roads.push(json!({"kind": "residential", "w": 6.0, "pts": [[0.0, y], [6000.0, y]]}));
            for j in 0..200 {
                let x = f64::from(j) * 30.0;
                buildings.push(json!({"h": 9.0, "pts": [[x + 4.0, y + 8.0], [x + 24.0, y + 8.0], [x + 24.0, y + 24.0], [x + 4.0, y + 24.0]]}));
            }
        }
        let city = json!({"buildings": buildings, "roads": roads});
        let ground = Ground::of(&city);
        let walls = solids(&city);
        // The same answers as asking every building and every road, on a spread of points.
        for k in 0..400 {
            let p = [f64::from(k) * 14.7 + 1.3, f64::from(k % 37) * 151.1 + 0.9];
            let full = walls.iter().any(|(outline, _)| inside_outline(p, outline));
            assert_eq!(ground.inside(p), full, "inside at {p:?}");
            let lane = (0..200).any(|i| (p[1] - f64::from(i) * 30.0).abs() < 3.0);
            assert_eq!(ground.on_road(p, 0.0), lane, "road at {p:?}");
        }
        // 20,000 things checked in one shot: each looks at its own square only.
        let u = |x: f64, y: f64| json!([x * SCALE, y * SCALE, 0.0]);
        let people: Vec<Value> = (0..20_000)
            .map(|k| json!({"kind": "person", "at": u(f64::from(k % 200) * 30.0 + 1.5, f64::from(k / 200) * 30.0 + 5.0)}))
            .collect();
        let spec = json!({"areas": {"place": {}}, "shots": [{"id": "s1", "props": people}]});
        let began = std::time::Instant::now();
        assert_eq!(layout_faults(&spec, &city), Vec::<String>::new());
        assert!(began.elapsed().as_secs() < 5, "took {:?}", began.elapsed());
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
        let cam = street(&scene(), 0).unwrap_or_default();
        let from = &cam["from"];
        let z = from[2].as_f64().unwrap_or(0.0) / SCALE;
        assert!((z - 1.7).abs() < 1e-9, "{z}");
        let off = (from[1].as_f64().unwrap_or(9.0) / SCALE - 5.0).abs();
        assert!(
            off > 3.0 && off < 9.0,
            "on the pavement beside the road y = 5, not in its lanes: {off}"
        );
        let other = street(&scene(), 1).unwrap_or_default();
        assert_ne!(
            other["from"], cam["from"],
            "the next street shot stands on the other side"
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
