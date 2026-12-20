//! Objects made from a recipe: a thing a film needs is first described as data (its parts,
//! sizes in metres or, for a small piece, millimetres, materials, any text written on it), built from that data, rendered, looked
//! at next to its reference picture and corrected by changing the recipe, never the mesh.
//!
//! The recipe is the only thing that changes per object. The model writes it; this module
//! cleans it so that whatever the model answers, the builder gets parts it can make.

use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};

/// The shapes the builder of a film's objects can make.
pub const SHAPES: [&str; 5] = ["box", "cylinder", "sphere", "cone", "text"];
/// The shapes a piece may be made of (see [`crate::solid`], which builds them).
pub const PIECE_SHAPES: [&str; 8] = [
    "box", "cylinder", "sphere", "cone", "torus", "sweep", "lathe", "gem",
];
/// The outlines a swept part may have.
pub const PROFILES: [&str; 4] = ["rect", "round", "dome", "points"];
/// The most parts one object may have.
pub const MOST_PARTS: usize = 80;
/// The most points the path of one swept part may have.
pub const MOST_POINTS: usize = 64;
/// The most groups of parts a piece may have.
pub const MOST_GROUPS: usize = 16;
/// The most copies of a part that are set along a path.
pub const MOST_COPIES: usize = 200;

/// What the model is told before it writes a recipe.
pub const RECIPE_SKILL: &str = "You design one real-world object as a recipe of simple 3D parts \
for a stylised low-poly film. Units are metres. Z is up, the ground is z = 0, the object stands \
centred on the origin and its front faces -Y. Use real sizes (a street lamp is about 5 m tall, a \
becak about 2.3 m long). Each part is a box, cylinder, sphere, cone or text. `size` is the full \
extent on x, y, z before rotation; a cylinder or cone runs along `axis` and its other two sizes \
are its diameter. `at` is the centre of the part. `rot` is degrees about x, y, z. Use `repeat` \
for rows of equal parts (count and the step between them) and `mirror` to copy a part to the \
other side of the x or y axis. Text is written exactly as given, upright, facing -Y; its size z \
is the letter height. Name every visible part of the reference; 8 to 40 parts is usual. Colours \
are red, green, blue from 0 to 1. Build only the object itself: no people, vehicles, trees, \
street furniture, ground or neighbouring buildings, even when the picture shows them. For a \
building, model its street front (walls, roof shape, entrance, awnings, windows) and its signs, \
each with the exact words that can be read. If you are given a reference picture, follow its \
shapes, proportions and colours. Write on the object only what its description asks for or, \
for a named building, the words of its own signs. Never copy from the picture the name, \
initials, flag or badge of a force, company, city or country the description does not name: \
the picture may be of another country than the film's. Do not copy logos you cannot read.";

/// What the model is told before it writes the recipe of a piece: a thing that is made to
/// its true size (a ring, a small product, a component) and not a prop of a film.
pub const PIECE_SKILL: &str = "You design one object as a recipe of 3D parts that is built to \
its true size: a piece of jewellery, a small product, a component. Set `units` to \"mm\" \
(millimetres) for anything that fits in a hand, else \"m\". Z is up, the piece stands on z = 0 \
centred on the origin and its front faces -Y. Use real sizes: a ring has an inner diameter of \
15 to 21 mm, a band 1.5 to 2.5 mm thick, claws of wire 0.7 to 1 mm thick. Each part is a box, \
cylinder, sphere, cone, torus, sweep, lathe or gem. `size` is the full extent on x, y, z before \
rotation; a cylinder or cone runs along `axis` and its other two sizes are its diameter. A \
torus is a ring about `axis`: its size along the axis is the thickness of the ring, the other \
two its outer diameter. A sweep draws a `profile` (rect, round or dome, with a width and a \
height; a dome is flat on the inside and rounded on the outside, as a ring's band; or \
`points` with a list of [across, up] points that go round an outline that does not cross \
itself, without repeating the first point at the end, for a bracket or a plate) along a \
`path` of points measured from `at`; `closed` joins the last point to the first and `smooth` \
rounds the corners; `taper` is [start, end], the factors the profile is scaled by at the \
first and the last point (a leg that thins is [1, 0.6]), and a closed sweep has none. With `coords` \"polar\" every point is an angle in degrees about `axis`, \
a radius and a distance along the axis, and the path runs in arcs between the points: two \
points make a curved strand, a closed path a band. The angle starts at +z and turns towards \
+x about the y axis, at +x towards +y about z, at +y towards +z about x. A lathe turns an `outline` of [radius, height] points about `axis` through `at`, heights \
measured from `at`: an open outline is closed to the axis at both ends (a vase, a knob, a \
bottle), a `closed` one is a ring with that section (the wall of a cup); `smooth` rounds it, \
and `size` is not used. A gem is a cut stone \
with facets, its flat table facing +z before rotation and `size` its width, length and depth. \
`at` is the centre of a part (the point a path is measured from, for a sweep). `rot` is \
degrees about x, y, z. Use `repeat` for equal parts: the count, the step between them and, \
to set them around the piece, a `turn` in degrees about x, y, z at every step (two copies \
half a turn apart make the two shoulders of a ring). `mirror` copies a part to the other side \
of the x or y axis. Parts that belong together (the four legs of a stool, the claws of a \
setting) may be put in a group: list `groups` once, each with an `id`, and name it in the \
`group` of every part that belongs to it. A group has `at`, `rot`, `repeat` (with `turn`) and \
`mirror` like a part, and places all its parts together after the parts have been placed \
themselves, so one part and a group of four turned 90 degrees make four legs. For many equal \
parts in a row or round a curve (the small stones of a shoulder, the studs of a rim) give the \
part `repeat.along`: a `path` like a sweep's (with `coords`, `axis`, `closed`, `smooth`) and \
either the `spacing` between the copies, which fills the path from end to end, or their \
`count`; each copy stands on the path with its z pointing away from it. Parts of one material that belong together must overlap a little, so that \
they join into one body. Name every visible part of the reference. Colours are red, green, \
blue from 0 to 1; a metal has `metal` 1 and a low `rough`. List in `guessed` every size you \
could not read from the reference or the description (the finger size, the size of a stone). \
Build only the piece itself: no hand, box, stand or background.";

/// What the model is told when it compares renders with the reference.
pub const REVIEW_SKILL: &str = "You are checking a 3D object built from a recipe. The first \
picture is the reference (when there is one); the others are renders of the object as built, \
from the front-left, the side and above. List the visible differences that matter to someone \
recognising the object: missing parts, wrong proportions, wrong colours, parts floating or \
intersecting, text unreadable, and anything that is not part of the object itself (people, \
vehicles, trees, neighbouring buildings), which must be removed. The object must be what \
`Object` describes, for a film set in the place given: words, initials, a flag or a badge its \
description does not ask for (those of another country's police, say) are wrong even when the \
reference shows them, and must be removed or replaced by what the description says. Score 0 \
to 100 how well a viewer would recognise the thing asked for at a glance: 90 or more when \
there is nothing to fix, 70 when it is clearly the thing with small flaws, 50 when it is the \
right kind of shape but crude or wrong in places, below 40 when a viewer would not know what \
it is. Set `good` to true only when you list no missing part, no wrong proportion and nothing \
to remove. Otherwise set it to false and return the whole corrected recipe: change the \
recipe, keep what was right.";

/// The score from which a drawn object passes its review: clearly the thing, small flaws.
pub const PASSES: u64 = 70;

/// The score of a review, 0 to 100. A review that gives none is read from its verdict: one
/// that found nothing to fix stands for 90, one that found something for 40.
///
/// # Complexity
/// O(1).
pub fn review_score(review: &Value) -> u64 {
    let good = review.get("good").and_then(Value::as_bool) == Some(true);
    review
        .get("score")
        .and_then(Value::as_u64)
        .map_or(if good { 90 } else { 40 }, |score| score.min(100))
}

/// Which of the rounds, given by their scores in order, is kept: the highest, and of equal
/// ones the later, which has the earlier one's faults mended. `None` when there was no round.
///
/// # Complexity
/// O(r) for r rounds.
pub fn best_round(scores: &[u64]) -> Option<usize> {
    scores
        .iter()
        .enumerate()
        .max_by_key(|(round, score)| (**score, *round))
        .map(|(round, _)| round)
}

/// Whether a found picture that scored `score` is built from. A partial view of a named place
/// is still that place and truer than a drawn one. A partial view of anything else is another
/// thing of its kind (a barricade of another country's police for a police line), so only a
/// good one serves.
///
/// # Complexity
/// O(1).
pub fn reference_serves(score: u64, named_place: bool) -> bool {
    score >= if named_place { USABLE } else { GOOD_ENOUGH }
}

/// The JSON schema of a recipe made of `shapes`. A piece may also name its unit, sweep a
/// profile along a path, set a cut on a gem and turn its repeated parts.
///
/// # Complexity
/// O(1).
fn schema_of(shapes: &[&str], piece: bool) -> Value {
    let triple = json!({"type": "array", "items": {"type": "number"}});
    let mut schema = json!({"type": "object", "additionalProperties": false,
    "required": ["object", "materials", "parts"],
    "properties": {
        "object": {"type": "string"},
        "guessed": {"type": "array", "items": {"type": "string"}},
        "materials": {"type": "array", "items": {"type": "object", "additionalProperties": false,
            "required": ["name", "color"],
            "properties": {"name": {"type": "string"}, "color": triple,
                "rough": {"type": "number"}, "metal": {"type": "number"}, "glow": {"type": "number"}}}},
        "parts": {"type": "array", "items": {"type": "object", "additionalProperties": false,
            "required": ["id", "shape", "size", "at", "material"],
            "properties": {"id": {"type": "string"}, "shape": {"type": "string", "enum": shapes},
                "size": triple, "at": triple, "rot": triple,
                "axis": {"type": "string", "enum": ["x", "y", "z"]},
                "material": {"type": "string"}, "text": {"type": "string"},
                "repeat": {"type": "object", "additionalProperties": false, "required": ["count", "step"],
                    "properties": {"count": {"type": "integer"}, "step": triple}},
                "mirror": {"type": "string", "enum": ["", "x", "y"]}}}}
    }});
    if !piece {
        return schema;
    }
    let more = json!({"group": {"type": "string"},
        "path": {"type": "array", "items": triple},
        "coords": {"type": "string", "enum": ["xyz", "polar"]},
        "closed": {"type": "boolean"}, "smooth": {"type": "boolean"},
        "profile": {"type": "object", "additionalProperties": false, "required": ["kind", "width", "height"],
            "properties": {"kind": {"type": "string", "enum": PROFILES},
                "width": {"type": "number"}, "height": {"type": "number"},
                "points": {"type": "array", "items": {"type": "array", "items": {"type": "number"}}}}},
        "taper": {"type": "array", "items": {"type": "number"}},
        "outline": {"type": "array", "items": {"type": "array", "items": {"type": "number"}}},
        "cut": {"type": "string", "enum": ["brilliant"]}});
    if let (Some(part), Some(more)) = (
        schema
            .pointer_mut("/properties/parts/items/properties")
            .and_then(Value::as_object_mut),
        more.as_object(),
    ) {
        part.remove("text");
        part.extend(more.clone());
    }
    let along = json!({"type": "object", "additionalProperties": false, "required": ["path"],
            "properties": {"path": {"type": "array", "items": triple.clone()},
                "coords": {"type": "string", "enum": ["xyz", "polar"]},
                "axis": {"type": "string", "enum": ["x", "y", "z"]},
                "closed": {"type": "boolean"}, "smooth": {"type": "boolean"},
                "spacing": {"type": "number"}, "count": {"type": "integer"}}});
    if let Some(repeat) = schema
        .pointer_mut("/properties/parts/items/properties/repeat/properties")
        .and_then(Value::as_object_mut)
    {
        repeat.insert("turn".to_owned(), triple.clone());
        repeat.insert("along".to_owned(), along.clone());
    }
    if let Some(top) = schema
        .pointer_mut("/properties")
        .and_then(Value::as_object_mut)
    {
        top.insert(
            "units".to_owned(),
            json!({"type": "string", "enum": ["m", "mm"]}),
        );
        let repeat = json!({"type": "object", "additionalProperties": false, "required": ["count", "step"],
            "properties": {"count": {"type": "integer"}, "step": triple.clone(), "turn": triple.clone(),
                "along": along.clone()}});
        top.insert(
            "groups".to_owned(),
            json!({"type": "array", "items": {"type": "object", "additionalProperties": false,
                "required": ["id"],
                "properties": {"id": {"type": "string"}, "at": triple.clone(), "rot": triple, "repeat": repeat,
                    "mirror": {"type": "string", "enum": ["", "x", "y"]}}}}),
        );
    }
    schema
}

/// The JSON schema of a film object's recipe.
///
/// # Complexity
/// O(1).
pub fn recipe_schema() -> Value {
    schema_of(&SHAPES, false)
}

/// The JSON schema of a piece's recipe.
///
/// # Complexity
/// O(1).
pub fn piece_schema() -> Value {
    schema_of(&PIECE_SHAPES, true)
}

/// The JSON schema of a review.
///
/// # Complexity
/// O(1).
pub fn review_schema() -> Value {
    json!({"type": "object", "additionalProperties": false,
        "required": ["good", "score", "differences", "recipe"],
        "properties": {"good": {"type": "boolean"}, "score": {"type": "integer"},
            "differences": {"type": "array", "items": {"type": "string"}},
            "recipe": recipe_schema()}})
}

/// Three numbers of `value`, each kept inside `low..=high`; `usual` where one is missing.
///
/// # Complexity
/// O(1).
fn triple(value: Option<&Value>, (low, high): (f64, f64), usual: f64) -> Value {
    let part = |i: usize| {
        value
            .and_then(|v| v.get(i))
            .and_then(Value::as_f64)
            .filter(|n| n.is_finite())
            .unwrap_or(usual)
            .clamp(low, high)
    };
    json!([part(0), part(1), part(2)])
}

/// What the numbers of a recipe are held within, by the unit it is written in.
struct Limits {
    /// Whether the recipe is a piece's: it has more shapes and may turn its repeated parts.
    piece: bool,
    /// The unit, as the cleaned recipe names it.
    units: &'static str,
    /// The smallest and the largest extent of a part.
    size: (f64, f64),
    /// How far from the origin a part may be.
    reach: f64,
    /// The extent of a part that gives none.
    usual: f64,
}

/// The limits of a recipe. A film object is always in metres, and so is a piece that names
/// no unit or one not known; a small piece (a ring) is in millimetres, where a wire of half
/// a millimetre must not be thickened to the 5 mm a street lamp's bolt may have.
///
/// # Complexity
/// O(1).
fn limits(units: Option<&str>, piece: bool) -> Limits {
    if piece && units == Some("mm") {
        Limits {
            piece,
            units: "mm",
            size: (0.05, 500.0),
            reach: 500.0,
            usual: 1.0,
        }
    } else {
        Limits {
            piece,
            units: "m",
            size: (0.005, 80.0),
            reach: 80.0,
            usual: 0.1,
        }
    }
}

/// The path of a swept part: the points that are three numbers, each held within reach, the
/// first [`MOST_POINTS`] of them. A polar point is an angle, a radius and a distance along
/// the axis, so its angle is held to ten turns and its radius is not negative.
///
/// # Complexity
/// O(p) for p points given.
fn clean_path(path: Option<&Value>, polar: bool, limits: &Limits) -> Vec<Value> {
    let far = (-limits.reach, limits.reach);
    let bounds = if polar {
        [(-3600.0, 3600.0), (0.0, limits.reach), far]
    } else {
        [far, far, far]
    };
    path.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|point| {
            let point = point.as_array().filter(|p| p.len() == 3)?;
            let held: Vec<f64> = point
                .iter()
                .zip(bounds)
                .filter_map(|(n, (low, high))| {
                    n.as_f64()
                        .filter(|n| n.is_finite())
                        .map(|n| n.clamp(low, high))
                })
                .collect();
            (held.len() == 3).then(|| json!(held))
        })
        .take(MOST_POINTS)
        .collect()
}

/// The outline a swept part is drawn with: a known kind (round when it is not) and a width
/// and height within what a part may measure. A `points` outline keeps its first
/// [`MOST_POINTS`] points that are two numbers, and is round when fewer than three are left.
///
/// # Complexity
/// O(p) for the p points of the outline given.
fn clean_profile(profile: Option<&Value>, limits: &Limits) -> Value {
    let kind = profile
        .and_then(|p| p.get("kind"))
        .and_then(Value::as_str)
        .filter(|k| PROFILES.contains(k))
        .unwrap_or("round");
    let side = |key: &str| {
        profile
            .and_then(|p| p.get(key))
            .and_then(Value::as_f64)
            .filter(|n| n.is_finite())
            .unwrap_or(limits.usual)
            .clamp(limits.size.0, limits.size.1)
    };
    let points: Vec<Value> = if kind == "points" {
        profile
            .and_then(|p| p.get("points"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|p| {
                let p = p.as_array().filter(|p| p.len() == 2)?;
                let held: Vec<f64> = p
                    .iter()
                    .filter_map(Value::as_f64)
                    .filter(|n| n.is_finite())
                    .map(|n| n.clamp(-limits.reach, limits.reach))
                    .collect();
                (held.len() == 2).then(|| json!(held))
            })
            .take(MOST_POINTS)
            .collect()
    } else {
        Vec::new()
    };
    let mut points = points;
    points.dedup();
    if points.len() > 1 && points.first() == points.last() {
        points.pop();
    }
    if kind == "points" && points.len() < 3 {
        return json!({"kind": "round", "width": side("width"), "height": side("height")});
    }
    let mut clean = json!({"kind": kind, "width": side("width"), "height": side("height")});
    if let (Some(fields), true) = (clean.as_object_mut(), kind == "points") {
        fields.insert("points".to_owned(), Value::Array(points));
    }
    clean
}

/// What only one shape has: the path and outline of a sweep, the outline of a lathe, the cut of a gem. `None` for a
/// sweep whose path has fewer than two points, which cannot be drawn.
///
/// # Complexity
/// O(p) for the p points of a sweep's path or of a lathe's outline, O(1) for any other shape.
fn shape_fields(part: &Value, shape: &str, limits: &Limits) -> Option<Value> {
    match shape {
        "sweep" => {
            let polar = part.get("coords").and_then(Value::as_str) == Some("polar");
            let path = clean_path(part.get("path"), polar, limits);
            let flag = |key: &str| part.get(key).and_then(Value::as_bool) == Some(true);
            (path.len() >= 2).then(|| {
                let taper: Vec<f64> = part
                    .get("taper")
                    .and_then(Value::as_array)
                    .filter(|t| t.len() == 2)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_f64)
                    .filter(|n| n.is_finite())
                    .map(|n| n.clamp(0.05, 20.0))
                    .collect();
                let taper = if taper.len() == 2 {
                    taper
                } else {
                    vec![1.0, 1.0]
                };
                json!({"coords": if polar { "polar" } else { "xyz" }, "taper": taper,
                    "closed": flag("closed"), "smooth": flag("smooth"),
                    "profile": clean_profile(part.get("profile"), limits), "path": path})
            })
        }
        "lathe" => {
            let outline: Vec<Value> = part
                .get("outline")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|p| {
                    let p = p.as_array().filter(|p| p.len() == 2)?;
                    let (r, h) = (p.first()?.as_f64()?, p.get(1)?.as_f64()?);
                    (r.is_finite() && h.is_finite()).then(|| {
                        json!([
                            r.clamp(0.0, limits.reach),
                            h.clamp(-limits.reach, limits.reach)
                        ])
                    })
                })
                .take(MOST_POINTS)
                .collect();
            let flag = |key: &str| part.get(key).and_then(Value::as_bool) == Some(true);
            (outline.len() >= 2).then(
                || json!({"outline": outline, "closed": flag("closed"), "smooth": flag("smooth")}),
            )
        }
        "gem" => Some(json!({"cut": "brilliant"})),
        _ => Some(json!({})),
    }
}

/// The `repeat` of a part or a group: a count made whole and held to 1 to 40, the step between
/// copies and, for a piece, the `turn` about the piece at every step and the path it may be set
/// along.
///
/// # Complexity
/// O(p) for the p points of an `along` path given, O(1) without one.
fn repeat_of(holder: &Value, limits: &Limits) -> Value {
    let count = holder
        .pointer("/repeat/count")
        .and_then(Value::as_f64)
        .filter(|n| n.is_finite())
        .map_or(1, |n| n.round().clamp(1.0, 40.0) as u64);
    let half = limits.reach / 2.0;
    let mut repeat = json!({"count": count,
        "step": triple(holder.pointer("/repeat/step"), (-half, half), 0.0)});
    if let (true, Some(fields)) = (limits.piece, repeat.as_object_mut()) {
        let turn = triple(holder.pointer("/repeat/turn"), (-360.0, 360.0), 0.0);
        fields.insert("turn".to_owned(), turn);
        if let Some(along) = clean_along(holder.pointer("/repeat/along"), limits) {
            fields.insert("along".to_owned(), along);
        }
    }
    repeat
}

/// Where a repeated part is set along a path: the path (cleaned like a sweep's), how its points
/// are read, and either the `spacing` between copies (0, or within a size) or their `count`
/// (1 to [`MOST_COPIES`]). `None` when it is not an object or its path has fewer than two points.
///
/// # Complexity
/// O(p) for the p points of the path given.
fn clean_along(along: Option<&Value>, limits: &Limits) -> Option<Value> {
    let along = along.filter(|a| a.is_object())?;
    let polar = along.get("coords").and_then(Value::as_str) == Some("polar");
    let path = clean_path(along.get("path"), polar, limits);
    if path.len() < 2 {
        return None;
    }
    let flag = |key: &str| along.get(key).and_then(Value::as_bool) == Some(true);
    let spacing = along
        .get("spacing")
        .and_then(Value::as_f64)
        .filter(|n| n.is_finite() && *n > 0.0)
        .map_or(0.0, |n| n.clamp(limits.size.0, limits.size.1));
    let count = along
        .get("count")
        .and_then(Value::as_f64)
        .filter(|n| n.is_finite())
        .map_or(1, |n| n.round().clamp(1.0, MOST_COPIES as f64) as u64);
    let axis = along
        .get("axis")
        .and_then(Value::as_str)
        .filter(|a| ["x", "y", "z"].contains(a))
        .unwrap_or("z");
    Some(
        json!({"coords": if polar { "polar" } else { "xyz" }, "axis": axis,
        "closed": flag("closed"), "smooth": flag("smooth"), "path": path,
        "spacing": spacing, "count": count}),
    )
}

/// The groups of a piece: each with an id (not empty, the first of that id), a place, a
/// turn about x, y, z, a repeat and a mirror, at most [`MOST_GROUPS`] of them.
///
/// # Complexity
/// O(g log g) for g groups given: the ids seen are kept in a `BTreeSet`.
fn clean_groups(raw: &Value, limits: &Limits) -> Vec<Value> {
    let mut seen = std::collections::BTreeSet::new();
    raw.get("groups")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|g| {
            let id = g.get("id")?.as_str()?.trim();
            (!id.is_empty() && seen.insert(id.to_owned())).then(|| {
                let mirror = g
                    .get("mirror")
                    .and_then(Value::as_str)
                    .filter(|m| ["x", "y"].contains(m))
                    .unwrap_or("");
                json!({"id": id, "at": triple(g.get("at"), (-limits.reach, limits.reach), 0.0),
                    "rot": triple(g.get("rot"), (-360.0, 360.0), 0.0),
                    "repeat": repeat_of(g, limits), "mirror": mirror})
            })
        })
        .take(MOST_GROUPS)
        .collect()
}

/// One part the builder can make, or `None` when it is of no known shape, has no size or is
/// a sweep without a path. In a piece, its `group` is kept when it is one of `groups`.
///
/// # Complexity
/// O(p + g) for the p points of a part's path, outline or `along` path, and the g groups its
/// `group` is looked for among.
fn clean_part(
    part: &Value,
    materials: &[String],
    groups: &[String],
    limits: &Limits,
) -> Option<Value> {
    let shape = part.get("shape")?.as_str()?;
    let known = if limits.piece {
        PIECE_SHAPES.contains(&shape)
    } else {
        SHAPES.contains(&shape)
    };
    if !known {
        return None;
    }
    let text: String = part
        .get("text")
        .and_then(Value::as_str)
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control())
        .take(40)
        .collect();
    if shape == "text" && text.trim().is_empty() {
        return None;
    }
    let material = part
        .get("material")
        .and_then(Value::as_str)
        .filter(|m| materials.iter().any(|known| known == m))
        .or_else(|| materials.first().map(String::as_str))?;
    let axis = part
        .get("axis")
        .and_then(Value::as_str)
        .filter(|a| ["x", "y", "z"].contains(a))
        .unwrap_or("z");
    let mirror = part
        .get("mirror")
        .and_then(Value::as_str)
        .filter(|m| ["x", "y"].contains(m))
        .unwrap_or("");
    let own = shape_fields(part, shape, limits)?;
    let far = limits.reach;
    let mut clean = json!({
        "id": part.get("id").and_then(Value::as_str).unwrap_or("part"),
        "shape": shape,
        "size": triple(part.get("size"), limits.size, limits.usual),
        "at": triple(part.get("at"), (-far, far), 0.0),
        "rot": triple(part.get("rot"), (-360.0, 360.0), 0.0),
        "axis": axis, "material": material, "text": text.trim(),
        "repeat": repeat_of(part, limits),
        "mirror": mirror,
    });
    if let (true, Some(clean)) = (limits.piece, clean.as_object_mut()) {
        let own = groups
            .iter()
            .any(|g| Some(g.as_str()) == part.get("group").and_then(Value::as_str));
        let group = part.get("group").and_then(Value::as_str).filter(|_| own);
        clean.insert("group".to_owned(), json!(group.unwrap_or("")));
    }
    if let (Some(clean), Some(own)) = (clean.as_object_mut(), own.as_object()) {
        clean.extend(own.clone());
    }
    Some(clean)
}

/// A film object's recipe the builder can trust: known shapes only, sizes and places within
/// reason, every part with a material that exists, colours from 0 to 1. Fails when nothing
/// can be built.
///
/// # Complexity
/// O(p + m) for p parts and m materials.
pub fn clean_recipe(raw: &Value) -> Result<Value, String> {
    clean(raw, false)
}

/// A piece's recipe [`crate::solid`] can trust: as [`clean_recipe`], with the shapes of a
/// piece, in the unit the recipe names, every path within reach.
///
/// # Complexity
/// O(p + m + q) for p parts, m materials and q points on the paths of the swept parts.
pub fn clean_piece(raw: &Value) -> Result<Value, String> {
    clean(raw, true)
}

/// The recipe of a film object or of a piece, cleaned.
///
/// # Complexity
/// O(p + m + q) for p parts, m materials and q points on the paths of the swept parts.
fn clean(raw: &Value, piece: bool) -> Result<Value, String> {
    let mut materials: Vec<Value> = raw
        .get("materials")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|m| {
            let name = m.get("name")?.as_str()?.trim();
            let level = |key: &str, usual: f64| {
                m.get(key)
                    .and_then(Value::as_f64)
                    .unwrap_or(usual)
                    .clamp(0.0, if key == "glow" { 5.0 } else { 1.0 })
            };
            (!name.is_empty()).then(|| {
                json!({"name": name, "color": triple(m.get("color"), (0.0, 1.0), 0.5),
                    "rough": level("rough", 0.6), "metal": level("metal", 0.0), "glow": level("glow", 0.0)})
            })
        })
        .take(24)
        .collect();
    if materials.is_empty() {
        materials.push(json!({"name": "plain", "color": [0.6, 0.6, 0.6], "rough": 0.6, "metal": 0.0, "glow": 0.0}));
    }
    let names: Vec<String> = materials
        .iter()
        .filter_map(|m| m.get("name")?.as_str().map(str::to_owned))
        .collect();
    let limits = limits(raw.get("units").and_then(Value::as_str), piece);
    let groups = if piece {
        clean_groups(raw, &limits)
    } else {
        Vec::new()
    };
    let group_ids: Vec<String> = groups
        .iter()
        .filter_map(|g| g.get("id")?.as_str().map(str::to_owned))
        .collect();
    let parts: Vec<Value> = raw
        .get("parts")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|p| clean_part(p, &names, &group_ids, &limits))
        .take(MOST_PARTS)
        .collect();
    if parts.is_empty() {
        return Err("the recipe has no part that can be built".to_owned());
    }
    let object = raw
        .get("object")
        .and_then(Value::as_str)
        .unwrap_or("object");
    let mut clean = json!({"object": object.trim(), "units": limits.units,
        "guessed": raw.get("guessed").cloned().unwrap_or_else(|| json!([])),
        "materials": materials, "parts": parts});
    if let (true, Some(fields)) = (piece, clean.as_object_mut()) {
        fields.insert("groups".to_owned(), Value::Array(groups));
    }
    Ok(clean)
}

/// What the model is told when it picks a reference among pictures found on the internet.
pub const PICK_SKILL: &str = "You are choosing a reference picture for building a 3D object. \
You are given the name of the object and some candidate pictures, in order, numbered from 0. \
Pick the one that shows that very object most clearly and most completely (the whole thing, \
from outside, in daylight, not a map, logo, drawing, crowd or interior). Score it from 0 to 100 \
for how well a modeller could build the object from it. If none shows the object, answer -1 \
with score 0.";

/// The score from which a found picture is a good reference.
pub const GOOD_ENOUGH: u64 = 60;
/// The lowest score at which a found picture is still used. A real photograph that shows only
/// part of a real place is truer than a drawn one, which invents the place; below this one is
/// drawn instead.
pub const USABLE: u64 = 35;

/// The JSON schema of the pick.
///
/// # Complexity
/// O(1).
pub fn pick_schema() -> Value {
    json!({"type": "object", "additionalProperties": false, "required": ["best", "score", "why"],
        "properties": {"best": {"type": "integer"}, "score": {"type": "integer"}, "why": {"type": "string"}}})
}

/// The candidate that passes: its number, when the model picked one that exists and scored
/// it at least [`USABLE`].
///
/// # Complexity
/// O(1).
pub fn passing(pick: &Value, candidates: usize) -> Option<usize> {
    let best = usize::try_from(pick.get("best")?.as_i64()?).ok()?;
    let score = pick.get("score")?.as_u64()?;
    (best < candidates && score >= USABLE).then_some(best)
}

/// A picture found on the internet: where to fetch it, its page and its licence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// The address of a reduced copy of the picture.
    pub picture: String,
    /// The page that describes it.
    pub page: String,
    /// Its licence, as the source names it.
    pub licence: String,
}

/// The photographs in an answer of the Wikimedia Commons search.
///
/// # Complexity
/// O(r) for r results.
pub fn commons_found(answer: &Value) -> Vec<Found> {
    let mut pages: Vec<&Value> = answer
        .pointer("/query/pages")
        .and_then(Value::as_object)
        .map(|pages| pages.values().collect())
        .unwrap_or_default();
    pages.sort_by_key(|p| p.get("index").and_then(Value::as_u64).unwrap_or(u64::MAX));
    pages
        .into_iter()
        .filter_map(|page| {
            let info = page.pointer("/imageinfo/0")?;
            let mime = info.get("mime")?.as_str()?;
            if mime != "image/jpeg" && mime != "image/png" {
                return None;
            }
            Some(Found {
                picture: info.get("thumburl")?.as_str()?.to_owned(),
                page: info.get("descriptionurl")?.as_str()?.to_owned(),
                licence: info
                    .pointer("/extmetadata/LicenseShortName/value")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown")
                    .to_owned(),
            })
        })
        .collect()
}

/// The words to search for: the name without any explanation in brackets.
///
/// # Complexity
/// O(n) in the text.
pub fn search_words(what: &str) -> String {
    what.split(['(', '['])
        .next()
        .unwrap_or(what)
        .trim()
        .to_owned()
}

/// Searches Wikimedia Commons for photographs of `what` and saves up to `most` of them in
/// `folder` as `found_N.jpg`. Returns what was saved, in the order of the search.
///
/// # Complexity
/// O(most) requests.
pub fn find_references(
    what: &str,
    folder: &Path,
    most: usize,
) -> Result<Vec<(std::path::PathBuf, Found)>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .http_status_as_error(false)
        .build()
        .into();
    let client = "SanggarStudio/0.1 (local film tool)";
    let search = || -> Result<Value, String> {
        let mut got = agent
            .get("https://commons.wikimedia.org/w/api.php")
            .header("User-Agent", client)
            .query("action", "query")
            .query("format", "json")
            .query("generator", "search")
            .query("gsrnamespace", "6")
            .query("gsrlimit", "8")
            .query(
                "gsrsearch",
                format!("{} filetype:bitmap", search_words(what)),
            )
            .query("prop", "imageinfo")
            .query("iiprop", "url|mime|extmetadata")
            .query("iiurlwidth", "1024")
            .call()
            .map_err(|e| format!("the picture search could not be reached: {e}"))?;
        let text = got.body_mut().read_to_string().map_err(|e| e.to_string())?;
        let answer: Value = serde_json::from_str(&text)
            .map_err(|e| format!("the picture search answered oddly: {e}"))?;
        match answer.pointer("/error/info").and_then(Value::as_str) {
            Some(why) => Err(format!("the picture search refused: {why}")),
            None => Ok(answer),
        }
    };
    // The search is often too busy for a moment; it is asked up to three times.
    let mut answer = search();
    for _ in 0..2 {
        if answer.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_secs(6));
        answer = search();
    }
    let answer = answer?;
    let mut saved = Vec::new();
    for found in commons_found(&answer).into_iter().take(most) {
        let Ok(mut picture) = agent
            .get(&found.picture)
            .header("User-Agent", client)
            .call()
        else {
            continue;
        };
        let Ok(bytes) = picture
            .body_mut()
            .with_config()
            .limit(8_000_000)
            .read_to_vec()
        else {
            continue;
        };
        let file = folder.join(format!("found_{}.jpg", saved.len()));
        if picture.status().as_u16() == 200 && std::fs::write(&file, bytes).is_ok() {
            saved.push((file, found));
        }
    }
    Ok(saved)
}

/// The street photographs in a Mapillary answer that look at the place `(lat, lon)`: taken
/// 10 to 110 m from it (a shop is often seen across a wide street) by a camera turned towards it, the most squarely facing first.
///
/// # Complexity
/// O(r log r) for r photographs.
pub fn street_found(answer: &Value, lat: f64, lon: f64) -> Vec<Found> {
    let mut facing: Vec<(f64, [f64; 3], Found)> = answer
        .get("data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|shot| {
            let at = |i: usize| shot.pointer("/geometry/coordinates")?.get(i)?.as_f64();
            let east = (lon - at(0)?) * 111_320.0 * lat.to_radians().cos();
            let north = (lat - at(1)?) * 111_320.0;
            let far = east.hypot(north);
            // Compass bearings run clockwise from north.
            let bearing = east.atan2(north).to_degrees().rem_euclid(360.0);
            let turned = shot.get("compass_angle")?.as_f64()?;
            let off = ((turned - bearing + 180.0).rem_euclid(360.0) - 180.0).abs();
            let usable = (10.0..=110.0).contains(&far)
                && off <= 50.0
                && shot.get("is_pano") != Some(&Value::Bool(true));
            let id = shot.get("id")?.as_str()?;
            usable.then(|| {
                (
                    off + (far - 22.0).abs() * 0.5,
                    [east, north, turned],
                    Found {
                        picture: shot
                            .get("thumb_1024_url")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_owned(),
                        page: format!("https://www.mapillary.com/app/?pKey={id}"),
                        licence: "CC BY-SA 4.0, Mapillary contributors".to_owned(),
                    },
                )
            })
        })
        .filter(|(_, _, found)| !found.picture.is_empty())
        .collect();
    facing.sort_by(|a, b| a.0.total_cmp(&b.0));
    // One camera at one place is one view: photographs of the same stretch of the same drive
    // (within 6 m, or turned alike within 15 degrees) are all but one dropped, so the
    // choice is between different views.
    let mut kept: Vec<([f64; 3], Found)> = Vec::new();
    for (_, spot, found) in facing {
        let twin = kept.iter().any(|(k, _)| {
            (k[0] - spot[0]).hypot(k[1] - spot[1]) < 6.0
                && ((k[2] - spot[2] + 180.0).rem_euclid(360.0) - 180.0).abs() < 15.0
        });
        if !twin {
            kept.push((spot, found));
        }
    }
    kept.into_iter().map(|(_, found)| found).collect()
}

/// Street photographs of the building at `(lat, lon)` from Mapillary, saved into `folder`:
/// what stands there as people on the street see it, with its real signs. `key` is the
/// person's Mapillary token.
///
/// # Complexity
/// O(r log r + most): one search of r photographs and up to `most` downloads.
pub fn find_street_photos(
    key: &str,
    (lat, lon): (f64, f64),
    folder: &Path,
    most: usize,
) -> Result<Vec<(std::path::PathBuf, Found)>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .http_status_as_error(false)
        .build()
        .into();
    // About 120 m to every side.
    let (dy, dx) = (0.0011, 0.0011 / lat.to_radians().cos().max(0.2));
    let mut got = agent
        .get("https://graph.mapillary.com/images")
        .header("Authorization", format!("OAuth {key}"))
        .query("fields", "id,compass_angle,is_pano,geometry,thumb_1024_url")
        .query(
            "bbox",
            format!("{},{},{},{}", lon - dx, lat - dy, lon + dx, lat + dy),
        )
        .query("limit", "2000")
        .call()
        .map_err(|e| format!("the street photographs could not be reached: {e}"))?;
    let text = got.body_mut().read_to_string().map_err(|e| e.to_string())?;
    let answer: Value = serde_json::from_str(&text)
        .map_err(|e| format!("the street photographs answered oddly: {e}"))?;
    if let Some(why) = answer.pointer("/error/message").and_then(Value::as_str) {
        return Err(format!("the street photographs refused: {why}"));
    }
    let mut saved = Vec::new();
    if std::env::var("SANGGAR_DEBUG").is_ok() {
        eprintln!(
            "street: {} photographs asked, {} usable",
            answer
                .get("data")
                .and_then(Value::as_array)
                .map_or(0, Vec::len),
            street_found(&answer, lat, lon).len()
        );
    }
    for found in street_found(&answer, lat, lon).into_iter().take(most) {
        let got = agent
            .get(&found.picture)
            .header("User-Agent", "SanggarStudio/0.1 (local film tool)")
            .call();
        if std::env::var("SANGGAR_DEBUG").is_ok() {
            eprintln!(
                "street photo {}: {:?}",
                found.page,
                got.as_ref()
                    .map(|g| g.status().as_u16())
                    .map_err(ToString::to_string)
            );
        }
        let Ok(mut picture) = got else { continue };
        let Ok(bytes) = picture
            .body_mut()
            .with_config()
            .limit(8_000_000)
            .read_to_vec()
        else {
            continue;
        };
        let file = folder.join(format!("street_{}.jpg", saved.len()));
        if picture.status().as_u16() == 200 && std::fs::write(&file, bytes).is_ok() {
            saved.push((file, found));
        }
    }
    Ok(saved)
}

/// The words given to the local picture model to draw a reference of `what`.
///
/// # Complexity
/// O(n) in the text.
pub fn reference_prompt(what: &str) -> String {
    format!(
        "Reference photo of {}: the whole object, three-quarter front view, centred, plain light \
         grey studio background, even daylight, sharp, true colours, nothing else in frame",
        what.trim()
    )
}

/// Has the running studio draw a reference picture of `what` into `out` when the person gave
/// none: one picture job on its queue, waited for. `server` is its address, `token` its key.
///
/// # Complexity
/// O(1) here; the picture model takes its own time.
pub fn draw_reference(server: &str, token: &str, what: &str, out: &Path) -> Result<(), String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .http_status_as_error(false)
        .build()
        .into();
    let bearer = format!("Bearer {token}");
    let body = json!({"prompt": reference_prompt(what), "width": 768, "height": 768});
    let mut sent = agent
        .post(format!("{server}/api/jobs"))
        .header("Authorization", &bearer)
        .send(body.to_string())
        .map_err(|e| format!("the studio is not running at {server}: {e}"))?;
    let said: Value = serde_json::from_str(
        &sent
            .body_mut()
            .read_to_string()
            .map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let id = said
        .get("id")
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("the studio did not take the picture: {said}"))?;
    for _ in 0..180 {
        std::thread::sleep(Duration::from_secs(3));
        let mut got = agent
            .get(format!("{server}/api/jobs/{id}"))
            .header("Authorization", &bearer)
            .call()
            .map_err(|e| e.to_string())?;
        let job: Value =
            serde_json::from_str(&got.body_mut().read_to_string().map_err(|e| e.to_string())?)
                .unwrap_or(Value::Null);
        let state = job.get("state").map(Value::to_string).unwrap_or_default();
        if state.contains("failed") || state.contains("cancelled") {
            return Err(format!("the reference picture was not drawn: {state}"));
        }
        if state.contains("done") {
            let mut picture = agent
                .get(format!("{server}/api/jobs/{id}/image"))
                .header("Authorization", &bearer)
                .call()
                .map_err(|e| e.to_string())?;
            let bytes = picture
                .body_mut()
                .read_to_vec()
                .map_err(|e| e.to_string())?;
            return std::fs::write(out, bytes).map_err(|e| e.to_string());
        }
    }
    Err("the reference picture took too long".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_weak_picture_serves_a_named_place_but_not_a_thing() {
        // The barricade of another country's police, a partial view scored 35.
        assert!(!reference_serves(35, false));
        assert!(reference_serves(35, true));
        assert!(reference_serves(GOOD_ENOUGH, false));
        assert!(!reference_serves(USABLE - 1, true));
        assert!(RECIPE_SKILL.contains("Never copy from the picture the name"));
        assert!(REVIEW_SKILL.contains("even when the reference shows them"));
    }

    #[test]
    fn the_best_round_of_a_drawn_thing_is_the_one_kept() {
        // A correction made it worse: the earlier round stays.
        assert_eq!(best_round(&[55, 40, 30]), Some(0));
        // Equal scores: the later round has the earlier one's faults mended.
        assert_eq!(best_round(&[55, 72, 72]), Some(2));
        assert_eq!(best_round(&[]), None);
        assert_eq!(review_score(&json!({"good": false, "score": 55})), 55);
        assert_eq!(review_score(&json!({"good": true, "score": 400})), 100);
        assert_eq!(review_score(&json!({"good": true})), 90);
        assert_eq!(review_score(&json!({"good": false})), 40);
        assert!(review_score(&json!({"good": false})) < PASSES);
        assert_eq!(review_schema()["required"][1], json!("score"));
    }

    #[test]
    fn a_recipe_is_cleaned_to_parts_the_builder_can_make() {
        let raw = json!({"object": " lampu ", "materials": [
                {"name": "green", "color": [0.1, 2.0, -1.0], "metal": 3.0},
                {"name": "", "color": [1, 1, 1]}],
            "parts": [
                {"id": "pole", "shape": "cylinder", "size": [0.12, 0.12, 900.0], "at": [0, 0, 2.2], "material": "green"},
                {"id": "blob", "shape": "nurbs", "size": [1, 1, 1], "at": [0, 0, 0], "material": "green"},
                {"id": "sign", "shape": "text", "text": "  ", "size": [1, 0.1, 0.3], "at": [0, 0, 1], "material": "green"},
                {"id": "arm", "shape": "box", "size": [0.5, 0.05, 0.05], "at": [0.3, 0, 4.0], "material": "gold",
                 "mirror": "x", "repeat": {"count": 500, "step": [0, 0, 0.2]}}]});
        let clean = clean_recipe(&raw).unwrap_or_default();
        assert_eq!(clean["object"], "lampu");
        let parts = clean["parts"].as_array().cloned().unwrap_or_default();
        assert_eq!(
            parts.len(),
            2,
            "an unknown shape and an empty text are dropped"
        );
        assert_eq!(
            parts[0]["size"][2], 80.0,
            "a size beyond reason is held back"
        );
        assert_eq!(parts[0]["axis"], "z");
        assert_eq!(
            parts[1]["material"], "green",
            "an unknown material falls back to the first"
        );
        assert_eq!(
            (&parts[1]["mirror"], &parts[1]["repeat"]["count"]),
            (&json!("x"), &json!(40))
        );
        assert_eq!(clean["materials"][0]["color"], json!([0.1, 1.0, 0.0]));
        assert_eq!(clean["materials"][0]["metal"], 1.0);
        assert_eq!(clean["materials"].as_array().map(Vec::len), Some(1));
    }

    #[test]
    fn a_recipe_with_nothing_to_build_is_refused_and_a_bare_one_gets_a_material() {
        assert!(clean_recipe(&json!({"object": "x", "materials": [], "parts": []})).is_err());
        let bare = json!({"parts": [{"id": "a", "shape": "box", "size": [1, 1, 1], "at": [0, 0, 0.5], "material": "?"}]});
        let clean = clean_recipe(&bare).unwrap_or_default();
        assert_eq!(clean["parts"][0]["material"], "plain");
    }

    #[test]
    fn a_small_piece_is_measured_in_millimetres() {
        let part = |size: Value, at: Value| json!({"id": "p", "shape": "box", "size": size, "at": at, "material": "gold"});
        let gold = json!([{"name": "gold", "color": [0.9, 0.7, 0.3]}]);
        let ring = json!({"object": "ring", "units": "mm", "materials": gold,
            "parts": [part(json!([2.2, 0.8, 300.0]), json!([0, 0, 300.0])),
                part(json!([0.001, 9000.0, 1.0]), json!([0, -9000.0, 0]))]});
        let piece = clean_piece(&ring).unwrap_or_default();
        assert_eq!(piece["units"], "mm");
        assert_eq!(
            piece["parts"][0]["size"],
            json!([2.2, 0.8, 300.0]),
            "a wire of 0.8 mm and a length of 300 mm are both kept"
        );
        assert_eq!(piece["parts"][0]["at"], json!([0.0, 0.0, 300.0]));
        assert_eq!(piece["parts"][1]["size"], json!([0.05, 500.0, 1.0]));
        assert_eq!(piece["parts"][1]["at"], json!([0.0, -500.0, 0.0]));
        // A piece that names no unit, or one not known, is in metres with the limits of a prop.
        for units in [json!("m"), json!("inch"), Value::Null] {
            let large = clean_piece(&json!({"object": "lamp", "units": units, "materials": gold,
                "parts": [part(json!([0.0015, 0.1, 300.0]), json!([0, 0, 2.0]))]}))
            .unwrap_or_default();
            assert_eq!(large["units"], "m");
            assert_eq!(large["parts"][0]["size"], json!([0.005, 0.1, 80.0]));
        }
        // A film object is in metres whatever it says: its builder knows no other unit.
        let prop = clean_recipe(&ring).unwrap_or_default();
        assert_eq!(prop["units"], "m");
        assert_eq!(prop["parts"][0]["size"], json!([2.2, 0.8, 80.0]));
        assert_eq!(
            piece_schema()["properties"]["units"]["enum"],
            json!(["m", "mm"])
        );
    }

    #[test]
    fn a_part_of_a_piece_may_be_swept_along_a_path_or_be_a_ring_or_a_cut_stone() {
        let many: Vec<Value> = (0..70).map(|i| json!([i, 0, 0])).collect();
        let sweep = |id: &str, more: Value| {
            let mut part = json!({"id": id, "shape": "sweep", "size": [1, 1, 1], "at": [0, 0, 9.75], "material": "gold"});
            if let (Some(part), Some(more)) = (part.as_object_mut(), more.as_object()) {
                part.extend(more.clone());
            }
            part
        };
        let raw = json!({"object": "ring", "units": "mm", "materials": [{"name": "gold", "color": [0.9, 0.7, 0.3]}],
            "parts": [
                sweep("band", json!({"axis": "y", "coords": "polar", "closed": true,
                    "profile": {"kind": "dome", "width": 2.2, "height": 1.5},
                    "path": [[0, 9.0, 0], [120, 9.0, 0], [9000, 9000.0, "x"], [240, 9.0, 0]]})),
                sweep("claw", json!({"smooth": true, "profile": {"kind": "star", "width": 0.001},
                    "path": [[0, 0, 0], [0, 0, 2], [0.5, 0, 3]]})),
                sweep("point", json!({"path": [[0, 0, 0]]})),
                sweep("long", json!({"path": many})),
                {"id": "via", "shape": "torus", "size": [1.72, 1.72, 0.48], "at": [0, 0, 20], "material": "gold"},
                {"id": "stone", "shape": "gem", "size": [5.6, 8.0, 3.37], "at": [0, 0, 21.5], "material": "gold", "cut": "pear"},
                {"id": "name", "shape": "text", "text": "A", "size": [1, 1, 1], "at": [0, 0, 1], "material": "gold"}]});
        let clean = clean_piece(&raw).unwrap_or_default();
        let parts = clean["parts"].as_array().cloned().unwrap_or_default();
        let ids: Vec<&str> = parts.iter().filter_map(|p| p["id"].as_str()).collect();
        assert_eq!(
            ids,
            ["band", "claw", "long", "via", "stone"],
            "a path of one point cannot be swept, and a piece has no text"
        );
        let band = &parts[0];
        assert_eq!(
            (&band["coords"], &band["closed"], &band["smooth"]),
            (&json!("polar"), &json!(true), &json!(false))
        );
        assert_eq!(
            band["path"],
            json!([[0.0, 9.0, 0.0], [120.0, 9.0, 0.0], [240.0, 9.0, 0.0]]),
            "a point that is not three numbers is left out"
        );
        assert_eq!(
            band["profile"],
            json!({"kind": "dome", "width": 2.2, "height": 1.5})
        );
        let claw = &parts[1];
        assert_eq!(
            (&claw["coords"], &claw["closed"], &claw["smooth"]),
            (&json!("xyz"), &json!(false), &json!(true))
        );
        assert_eq!(
            claw["profile"],
            json!({"kind": "round", "width": 0.05, "height": 1.0}),
            "an unknown profile is round, a missing side has the usual size, a hair is thickened"
        );
        assert_eq!(parts[2]["path"].as_array().map(Vec::len), Some(MOST_POINTS));
        assert_eq!(parts[4]["cut"], "brilliant", "the one cut there is");
        assert!(parts[3].get("path").is_none() && parts[3].get("cut").is_none());
        // The film's builder makes none of these: its recipe keeps only the text.
        let film = clean_recipe(&raw).unwrap_or_default();
        let kept: Vec<&str> = film["parts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| p["id"].as_str())
            .collect();
        assert_eq!(kept, ["name"]);
    }

    #[test]
    fn a_repeated_part_of_a_piece_may_turn_about_it_at_every_step() {
        let raw = json!({"object": "ring", "units": "mm", "materials": [{"name": "gold", "color": [0.9, 0.7, 0.3]}],
            "parts": [
                {"id": "shoulder", "shape": "box", "size": [1, 1, 1], "at": [5, 0, 9], "material": "gold",
                 "repeat": {"count": 2, "step": [0, 0, 0], "turn": [0, 0, 180]}},
                {"id": "plain", "shape": "box", "size": [1, 1, 1], "at": [0, 0, 1], "material": "gold",
                 "repeat": {"count": 3, "step": [1, 0, 0], "turn": [0, 9000, "x"]}}]});
        let clean = clean_piece(&raw).unwrap_or_default();
        assert_eq!(
            clean["parts"][0]["repeat"]["turn"],
            json!([0.0, 0.0, 180.0])
        );
        assert_eq!(
            clean["parts"][1]["repeat"]["turn"],
            json!([0.0, 360.0, 0.0])
        );
        let film = clean_recipe(&raw).unwrap_or_default();
        assert!(film["parts"][0]["repeat"].get("turn").is_none());
    }

    #[test]
    fn the_model_is_told_every_shape_a_piece_may_have_and_the_film_only_its_own() {
        for shape in PIECE_SHAPES {
            assert!(PIECE_SKILL.contains(shape), "{shape} is not explained");
        }
        for word in ["polar", "profile", "turn", "millimetres", "guessed"] {
            assert!(PIECE_SKILL.contains(word), "{word} is not explained");
        }
        let part = |schema: &Value| schema["properties"]["parts"]["items"]["properties"].clone();
        let (piece, film) = (part(&piece_schema()), part(&recipe_schema()));
        for field in ["path", "coords", "closed", "smooth", "profile", "cut"] {
            assert!(piece.get(field).is_some(), "{field} is not in the schema");
            assert!(
                film.get(field).is_none(),
                "{field} is not for a film object"
            );
        }
        assert_eq!(piece["shape"]["enum"], json!(PIECE_SHAPES));
        assert!(piece["repeat"]["properties"].get("turn").is_some());
        assert!(piece.get("text").is_none() && film.get("text").is_some());
        assert_eq!(film["shape"]["enum"], json!(SHAPES));
        assert!(!RECIPE_SKILL.contains("sweep") && !RECIPE_SKILL.contains("torus"));
    }

    #[test]
    fn the_ring_that_ships_as_an_example_is_a_recipe_the_builder_takes_whole() {
        let ring: Value =
            serde_json::from_str(include_str!("../../../helpers/film/recipes/ring.json"))
                .unwrap_or_default();
        let ring = crate::formula::resolved(&ring, &[]).unwrap_or_default();
        let clean = clean_piece(&ring).unwrap_or_default();
        assert_eq!(clean["units"], "mm");
        assert_eq!(
            clean["parts"], ring["parts"],
            "cleaning changes nothing: every part, size and path is within what the builder makes"
        );
        assert_eq!(clean["materials"], ring["materials"]);
    }

    #[test]
    fn a_count_may_be_any_number_and_is_made_whole() {
        let part = |count: Value| {
            json!({"object": "row", "units": "mm", "parts": [{"id": "p", "shape": "box",
                "size": [1, 1, 1], "at": [0, 0, 0], "repeat": {"count": count, "step": [2, 0, 0]}}]})
        };
        for (given, kept) in [
            (json!(7.6), 8),
            (json!(3.0), 3),
            (json!(-3), 1),
            (json!(1e9), 40),
            (json!("many"), 1),
        ] {
            let clean = clean_piece(&part(given.clone())).unwrap_or_default();
            assert_eq!(clean["parts"][0]["repeat"]["count"], kept, "{given}");
        }
    }

    #[test]
    fn a_swept_part_may_be_drawn_with_an_outline_of_its_own() {
        let sweep = |profile: Value| {
            json!({"object": "bar", "units": "mm", "parts": [{"id": "b", "shape": "sweep",
                "size": [1, 1, 1], "at": [0, 0, 0], "path": [[0, 0, 0], [0, 0, 5]], "profile": profile}]})
        };
        let kept = |profile: Value| {
            clean_piece(&sweep(profile)).unwrap_or_default()["parts"][0]["profile"].clone()
        };
        assert_eq!(
            kept(json!({"kind": "points", "points": [[0, 0], [4, 0], [9000, "x"], [1, "y"]]})),
            json!({"kind": "round", "width": 1.0, "height": 1.0}),
            "two usable points are not an outline"
        );
        let good = kept(json!({"kind": "points", "points": [[0, 0], [4, 0], [4, 9000.0], [0, 1]]}));
        assert_eq!(good["kind"], "points");
        assert_eq!(
            good["points"],
            json!([[0.0, 0.0], [4.0, 0.0], [4.0, 500.0], [0.0, 1.0]])
        );
        let many: Vec<Value> = (0..70).map(|i| json!([i, i % 3])).collect();
        let long = kept(json!({"kind": "points", "points": many}));
        assert_eq!(long["points"].as_array().map(Vec::len), Some(MOST_POINTS));
        assert!(
            piece_schema()["properties"]["parts"]["items"]["properties"]["profile"]["properties"]
                .get("points")
                .is_some()
        );
        assert!(PIECE_SKILL.contains("points"));
    }

    #[test]
    fn a_turned_shape_is_kept_with_its_outline_and_a_film_has_none() {
        let raw = |outline: Value| {
            json!({"object": "vase", "units": "mm", "parts": [
                {"id": "v", "shape": "lathe", "size": [1, 1, 1], "at": [0, 0, 0], "outline": outline,
                 "closed": true},
                {"id": "b", "shape": "box", "size": [1, 1, 1], "at": [0, 0, 0]}]})
        };
        assert!(PIECE_SHAPES.contains(&"lathe") && PIECE_SKILL.contains("lathe"));
        let clean = clean_piece(&raw(json!([
            [-2, 0],
            [30, 9000],
            [5, "x"],
            [1, 2, 3],
            [4, 10]
        ])))
        .unwrap_or_default();
        assert_eq!(
            clean["parts"][0]["outline"],
            json!([[0.0, 0.0], [30.0, 500.0], [4.0, 10.0]])
        );
        assert_eq!(clean["parts"][0]["closed"], true);
        assert_eq!(clean["parts"][0]["smooth"], false);
        let alone = clean_piece(&raw(json!([[1, 2]]))).unwrap_or_default();
        assert_eq!(
            alone["parts"].as_array().map(Vec::len),
            Some(1),
            "one point is no outline"
        );
        let film = clean_recipe(&raw(json!([[1, 2], [3, 4]]))).unwrap_or_default();
        assert_eq!(film["parts"].as_array().map(Vec::len), Some(1));
        let part = |schema: &Value| schema["properties"]["parts"]["items"]["properties"].clone();
        assert!(part(&piece_schema()).get("outline").is_some());
        assert!(part(&recipe_schema()).get("outline").is_none());
    }

    #[test]
    fn a_taper_is_two_factors_held_within_reason() {
        let taper = |given: Value| {
            let raw = json!({"object": "leg", "units": "mm", "parts": [{"id": "l", "shape": "sweep",
                "size": [1, 1, 1], "at": [0, 0, 0], "path": [[0, 0, 0], [0, 0, 5]], "taper": given}]});
            clean_piece(&raw).unwrap_or_default()["parts"][0]["taper"].clone()
        };
        assert_eq!(taper(json!([1, 0.5])), json!([1.0, 0.5]));
        assert_eq!(taper(json!([0, 900])), json!([0.05, 20.0]));
        for bad in [json!("thin"), json!([1]), json!([1, "x"]), Value::Null] {
            assert_eq!(taper(bad), json!([1.0, 1.0]));
        }
        assert!(
            piece_schema()["properties"]["parts"]["items"]["properties"]
                .get("taper")
                .is_some()
        );
        assert!(PIECE_SKILL.contains("taper"));
    }

    #[test]
    fn parts_of_a_piece_may_belong_to_groups_that_are_cleaned_like_parts() {
        let group = |id: Value, count: Value| {
            json!({"id": id, "at": [0, 0, 9000], "rot": [0, 0, 720], "mirror": "z",
                "repeat": {"count": count, "step": [1, 0, 0], "turn": [0, 0, 90]}})
        };
        let mut groups: Vec<Value> = (0..20)
            .map(|i| group(json!(format!("g{i}")), json!(4)))
            .collect();
        groups.insert(1, group(json!("g0"), json!(9)));
        groups.insert(0, group(json!(""), json!(4)));
        let raw = json!({"object": "stool", "units": "mm", "groups": groups, "parts": [
            {"id": "a", "shape": "box", "size": [1, 1, 1], "at": [0, 0, 0], "group": "g3"},
            {"id": "b", "shape": "box", "size": [1, 1, 1], "at": [0, 0, 0], "group": "nope"},
            {"id": "c", "shape": "box", "size": [1, 1, 1], "at": [0, 0, 0], "group": "g17"}]});
        let clean = clean_piece(&raw).unwrap_or_default();
        let kept = clean["groups"].as_array().cloned().unwrap_or_default();
        assert_eq!(kept.len(), MOST_GROUPS);
        assert_eq!(kept[0]["id"], "g0");
        assert_eq!(
            kept[0]["repeat"]["count"], 4,
            "the first of two of one id is kept"
        );
        assert_eq!(kept[0]["at"], json!([0.0, 0.0, 500.0]));
        assert_eq!(kept[0]["rot"], json!([0.0, 0.0, 360.0]));
        assert_eq!(kept[0]["mirror"], "");
        assert_eq!(kept[0]["repeat"]["turn"], json!([0.0, 0.0, 90.0]));
        let owners: Vec<&str> = clean["parts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| p["group"].as_str())
            .collect();
        assert_eq!(owners, ["g3", "", ""], "g17 is past the sixteenth group");
        let film = clean_recipe(&raw).unwrap_or_default();
        assert!(film.get("groups").is_none() && film["parts"][0].get("group").is_none());
        assert!(piece_schema()["properties"].get("groups").is_some());
        assert!(
            piece_schema()["properties"]["parts"]["items"]["properties"]
                .get("group")
                .is_some()
        );
        assert!(recipe_schema()["properties"].get("groups").is_none());
        assert!(PIECE_SKILL.contains("group"));
    }

    #[test]
    fn copies_along_a_path_are_cleaned_like_a_path() {
        let along = |value: Value| {
            let raw = json!({"object": "r", "units": "mm", "parts": [{"id": "s", "shape": "cone",
                "size": [1, 1, 1], "at": [0, 0, 0], "repeat": {"count": 1, "step": [0, 0, 0], "along": value}}]});
            clean_piece(&raw).unwrap_or_default()["parts"][0]["repeat"]["along"].clone()
        };
        let good = along(
            json!({"coords": "polar", "axis": "y", "closed": true, "path": [[0, 10, 0], [90, 10, 0], [9000, 10, "x"]],
            "spacing": 0.001, "count": 9000}),
        );
        assert_eq!(good["coords"], "polar");
        assert_eq!(good["axis"], "y");
        assert_eq!(good["closed"], true);
        assert_eq!(good["smooth"], false);
        assert_eq!(good["path"], json!([[0.0, 10.0, 0.0], [90.0, 10.0, 0.0]]));
        assert_eq!(good["spacing"], 0.05, "a spacing is held within a size");
        assert_eq!(good["count"], MOST_COPIES);
        let counted =
            along(json!({"path": [[0, 0, 0], [1, 0, 0]], "spacing": "wide", "count": 2.6}));
        assert_eq!(
            (
                &counted["coords"],
                &counted["axis"],
                &counted["spacing"],
                &counted["count"]
            ),
            (&json!("xyz"), &json!("z"), &json!(0.0), &json!(3))
        );
        assert!(
            along(json!({"path": [[0, 0, 0]], "count": 3})).is_null(),
            "one point is no path"
        );
        assert!(along(json!("far")).is_null());
        assert!(
            piece_schema()["properties"]["parts"]["items"]["properties"]["repeat"]["properties"]
                .get("along")
                .is_some()
        );
        assert!(PIECE_SKILL.contains("along"));
    }

    #[test]
    fn a_free_outline_has_no_repeated_points() {
        let kept = |points: Value| {
            let raw = json!({"object": "bar", "units": "mm", "parts": [{"id": "b", "shape": "sweep",
                "size": [1, 1, 1], "at": [0, 0, 0], "path": [[0, 0, 0], [0, 0, 5]],
                "profile": {"kind": "points", "points": points}}]});
            clean_piece(&raw).unwrap_or_default()["parts"][0]["profile"].clone()
        };
        let square = json!([[0.0, 0.0], [4.0, 0.0], [4.0, 3.0], [0.0, 3.0]]);
        assert_eq!(
            kept(json!([[0, 0], [4, 0], [4, 3], [0, 3], [0, 0]]))["points"],
            square,
            "closed by repeating the first"
        );
        assert_eq!(
            kept(json!([[0, 0], [4, 0], [4, 0], [4, 3], [0, 3]]))["points"],
            square,
            "a point twice running"
        );
        assert_eq!(
            kept(json!([[0, 0], [4, 0], [0, 0]]))["kind"],
            "round",
            "two different points are no outline"
        );
        assert!(PIECE_SKILL.contains("first point"));
    }

    #[test]
    fn found_pictures_are_photographs_in_search_order_with_their_licence() {
        let answer = json!({"query": {"pages": {
            "9": {"index": 2, "imageinfo": [{"mime": "image/jpeg", "thumburl": "https://x/b.jpg",
                "descriptionurl": "https://x/File:B", "extmetadata": {"LicenseShortName": {"value": "CC BY-SA 4.0"}}}]},
            "4": {"index": 1, "imageinfo": [{"mime": "image/png", "thumburl": "https://x/a.png", "descriptionurl": "https://x/File:A"}]},
            "7": {"index": 3, "imageinfo": [{"mime": "image/svg+xml", "thumburl": "https://x/c.png", "descriptionurl": "https://x/File:C"}]}}}});
        let found = commons_found(&answer);
        let pictures: Vec<&str> = found.iter().map(|f| f.picture.as_str()).collect();
        assert_eq!(
            pictures,
            ["https://x/a.png", "https://x/b.jpg"],
            "drawings are left out"
        );
        let licences: Vec<&str> = found.iter().map(|f| f.licence.as_str()).collect();
        assert_eq!(licences, ["unknown", "CC BY-SA 4.0"]);
        assert!(commons_found(&json!({})).is_empty());
    }

    #[test]
    fn the_search_uses_the_name_without_the_explanation_in_brackets() {
        assert_eq!(
            search_words("becak Yogyakarta (Indonesian cycle rickshaw)"),
            "becak Yogyakarta"
        );
        assert_eq!(search_words(" Plaza Malioboro "), "Plaza Malioboro");
    }

    #[test]
    #[ignore = "asks the internet"]
    fn live_search() {
        let dir = std::env::temp_dir().join("sanggar-live-search");
        let _ = std::fs::create_dir_all(&dir);
        let got = find_references("Plaza Malioboro", &dir, 2);
        eprintln!("{got:?}");
    }

    /// Asks the real service; run by hand with `MAPILLARY_TOKEN` set.
    #[test]
    #[ignore = "needs the network and a Mapillary token"]
    fn live_street_photos() {
        let key = std::env::var("MAPILLARY_TOKEN").unwrap_or_default();
        let folder = std::env::temp_dir().join("sanggar_street_live");
        let _ = std::fs::create_dir_all(&folder);
        let got = find_street_photos(&key, (-7.790594, 110.365867), &folder, 4);
        assert!(
            got.as_ref().is_ok_and(|g| !g.is_empty()),
            "no street photographs: {:?}",
            got.map(|g| g.len())
        );
    }

    #[test]
    fn photographs_of_one_stretch_of_one_drive_count_as_one_view() {
        let m = 1.0 / 111_320.0;
        let shot = |id: &str, east: f64, north: f64, turned: f64| {
            json!({"id": id, "compass_angle": turned, "is_pano": false,
                "geometry": {"coordinates": [east * m, north * m]}, "thumb_1024_url": format!("https://x/{id}.jpg")})
        };
        let answer = json!({"data": [
            shot("a", 0.0, -40.0, 0.0),
            shot("a2", 2.0, -41.0, 3.0),   // the next frame of the same drive
            shot("a3", 1.0, -43.0, 5.0),
            shot("b", 30.0, -40.0, 335.0), // another place, another view
            shot("c", 0.0, -41.0, 40.0),   // the same place turned another way
        ]});
        let pages: Vec<String> = street_found(&answer, 0.0, 0.0)
            .iter()
            .map(|f| f.page.rsplit('=').next().unwrap_or("").to_owned())
            .collect();
        assert_eq!(pages.len(), 3, "{pages:?}");
        assert!(
            pages.contains(&"a".to_owned())
                && pages.contains(&"b".to_owned())
                && pages.contains(&"c".to_owned())
        );
    }

    #[test]
    fn street_photographs_are_kept_when_they_face_the_building_from_nearby() {
        // The building is at (0, 0) of this little world; one degree is about 111 km.
        let m = 1.0 / 111_320.0;
        let shot = |id: &str, east: f64, north: f64, turned: f64, pano: bool| {
            json!({"id": id, "compass_angle": turned, "is_pano": pano,
                "geometry": {"coordinates": [east * m, north * m]}, "thumb_1024_url": format!("https://x/{id}.jpg")})
        };
        let answer = json!({"data": [
            shot("side", -30.0, 20.0, 110.0, false),   // looks roughly at it, from the side
            shot("front", 0.0, -20.0, 0.0, false),     // south of it, looking north: square on
            shot("away", 0.0, -20.0, 180.0, false),    // same place, looking away
            shot("far", 0.0, -300.0, 0.0, false),      // too far
            shot("under", 0.0, -2.0, 0.0, false),      // too near to see it
            shot("round", 0.0, -20.0, 0.0, true),      // a panorama is not a front view
        ]});
        let found = street_found(&answer, 0.0, 0.0);
        let pages: Vec<&str> = found
            .iter()
            .map(|f| f.page.rsplit('=').next().unwrap_or(""))
            .collect();
        assert_eq!(
            pages,
            ["front", "side"],
            "the squarest first, the rest left out"
        );
        assert!(found.iter().all(|f| f.licence.contains("CC BY-SA")));
        assert!(street_found(&json!({}), 0.0, 0.0).is_empty());
    }

    #[test]
    fn a_found_picture_is_used_only_when_it_scores_well_enough() {
        assert_eq!(
            passing(&json!({"best": 1, "score": 75, "why": ""}), 3),
            Some(1)
        );
        assert_eq!(
            passing(&json!({"best": 1, "score": 40, "why": ""}), 3),
            Some(1),
            "a partial view of the real thing is still used"
        );
        assert_eq!(
            passing(&json!({"best": 1, "score": 20, "why": ""}), 3),
            None,
            "below the bar"
        );
        assert_eq!(
            passing(&json!({"best": -1, "score": 0, "why": ""}), 3),
            None
        );
        assert_eq!(
            passing(&json!({"best": 5, "score": 90, "why": ""}), 3),
            None,
            "no such picture"
        );
    }

    #[test]
    fn the_reference_is_asked_as_one_whole_object_on_a_plain_ground() {
        let p = reference_prompt(" a becak ");
        assert!(p.contains("a becak") && p.contains("whole object") && p.contains("plain"));
    }
}
