//! The composition gate: before a film is rendered in full, one still of every shot is shown to
//! an agent that can see, and it says whether the shot shows what its narration names: the
//! subject in frame, not hidden behind something, not cut off, not seen from behind. What is
//! wrong is answered as a camera move, a few numbers that are held to what a real camera can
//! do and applied to the shot, and the shot is shot again until it is right or the rounds are
//! spent. A shot the moves cannot mend is reported, never passed.

use serde_json::{Value, json};

/// A camera move, in metres and degrees.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Move {
    /// Toward the point looked at (positive) or away from it.
    pub dolly: f64,
    /// Up (positive) or down, camera and point looked at together.
    pub lift: f64,
    /// To the right (positive) or the left, camera and point looked at together.
    pub slide: f64,
    /// Around the point looked at, to the right (positive) or the left, in degrees.
    pub orbit: f64,
}

/// The lowest the camera may go (m): the height of a pedestrian's chest is about 1.3.
const LOWEST: f64 = 0.2;

/// A number of `v` between `low` and `high`, or 0 when it is missing or not a number.
///
/// # Complexity
/// O(1).
fn held(v: Option<&Value>, low: f64, high: f64) -> f64 {
    v.and_then(Value::as_f64)
        .filter(|n| n.is_finite())
        .map_or(0.0, |n| n.clamp(low, high))
}

/// The move an agent answered, every number held to a move that stays inside the street.
///
/// # Complexity
/// O(1).
pub fn clean_move(v: &Value) -> Move {
    Move {
        dolly: held(v.get("dolly"), -3.0, 3.0),
        lift: held(v.get("lift"), -1.5, 1.5),
        slide: held(v.get("slide"), -2.5, 2.5),
        orbit: held(v.get("orbit"), -25.0, 25.0),
    }
}

/// Reads three numbers.
///
/// # Complexity
/// O(1).
fn point(v: Option<&Value>) -> Option<[f64; 3]> {
    let list = v?.as_array()?;
    Some([
        list.first()?.as_f64()?,
        list.get(1)?.as_f64()?,
        list.get(2)?.as_f64()?,
    ])
}

/// Writes three numbers into `camera[key]`.
///
/// # Complexity
/// O(1).
fn put(camera: &mut Value, key: &str, p: [f64; 3]) {
    if let Some(fields) = camera.as_object_mut() {
        fields.insert(key.to_owned(), json!(p));
    }
}

/// Moves a camera (`from`, `to`, `look`, `look_to`) by `m`. The camera never goes below
/// [`LOWEST`], and a dolly never passes the point looked at. Returns whether it was moved.
///
/// # Complexity
/// O(1).
pub fn apply(camera: &mut Value, m: &Move) -> bool {
    let (Some(from), Some(look)) = (point(camera.get("from")), point(camera.get("look"))) else {
        return false;
    };
    let to = point(camera.get("to")).unwrap_or(from);
    let look_to = point(camera.get("look_to")).unwrap_or(look);
    let flat = [look[0] - from[0], look[1] - from[1]];
    let reach = flat[0].hypot(flat[1]);
    if reach < 1e-6 {
        return false;
    }
    let ahead = [flat[0] / reach, flat[1] / reach];
    let right = [ahead[1], -ahead[0]];
    // The camera comes no closer than a metre to what it looks at.
    let dolly = m.dolly.min(reach - 1.0);
    let turn = m.orbit.to_radians();
    let (sin, cos) = turn.sin_cos();
    let orbit = |p: [f64; 3], about: [f64; 3]| {
        let (dx, dy) = (p[0] - about[0], p[1] - about[1]);
        [
            about[0] + dx * cos - dy * sin,
            about[1] + dx * sin + dy * cos,
            p[2],
        ]
    };
    let shift = |p: [f64; 3], toward: f64, side: f64, up: f64| {
        [
            p[0] + ahead[0] * toward + right[0] * side,
            p[1] + ahead[1] * toward + right[1] * side,
            (p[2] + up).max(LOWEST),
        ]
    };
    // A turn to the right swings the camera to its own right, round what it looks at.
    let eye = |p: [f64; 3]| shift(orbit(p, look), dolly, m.slide, m.lift);
    let aim = |p: [f64; 3]| shift(p, 0.0, m.slide, m.lift);
    put(camera, "from", eye(from));
    put(camera, "to", eye(to));
    put(camera, "look", aim(look));
    put(camera, "look_to", aim(look_to));
    true
}

/// The words that tell the agent what a good shot is and what to answer.
pub const SHOOT_SKILL: &str = "You are the director of photography of a short vertical \
film made of 3D shots. You are given the still of one shot, with its id, \
its view (aerial, street or landmark), the subject it must show and the narration spoken over \
it. Judge only the composition: is the subject of the narration plainly in the picture; is it \
hidden behind a wall, roof or vehicle; is it cut off by the frame; is it seen from behind \
when its front should show; is it too small or too far to read; is a thing in the foreground \
covering the lower part of the picture; is the shot empty of what the narration names (a \
crowd, a shop, a vehicle). First write in `problem` one or two sentences on what the picture shows against the narration (also when it is good). Then give `score` 0 to 100: how well a viewer who hears the narration sees what it says (80 or more is a shot to keep as it is). Set `camera_can_help` to true only when a camera move alone could raise the score; a missing crowd or object is not such a case. A shot is `ok` only when a viewer who hears the narration sees what \
it says. For a shot that is not ok give a camera move in metres and degrees: `dolly` toward \
the subject (positive) or away (negative), 0 to 3 either way; `lift` up or down, up to 1.5; \
`slide` right or left, up to 2.5; `orbit` around the subject to the right or left, up to 25 \
degrees. Small steps: the street is narrow and a big move puts the camera inside a wall. Move only as much as needed, and give 0 for what needs no move. Put in `fix_in_scene` \
what no camera move can mend (a missing object, an empty street, a wrong building).";

/// The JSON schema of the answer about one shot.
///
/// # Complexity
/// O(1).
pub fn review_schema() -> Value {
    let number = json!({"type": "number"});
    // The agent writes its fields in this order, so it looks and judges before it moves.
    json!({"type": "object", "additionalProperties": false,
        "required": ["problem", "score", "camera_can_help", "ok", "dolly", "lift", "slide", "orbit", "fix_in_scene"],
        "properties": {"problem": {"type": "string"}, "score": number,
            "camera_can_help": {"type": "boolean"}, "ok": {"type": "boolean"},
            "dolly": number, "lift": number, "slide": number, "orbit": number,
            "fix_in_scene": {"type": "string"}}})
}

/// What shot `shot` must show, for the agent to read beside its still.
///
/// # Complexity
/// O(1).
pub fn brief(shot: &Value) -> String {
    let text = |key: &str| {
        shot.get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    format!(
        "id {}, view {}, subject in focus: {}, narration: {}",
        text("id"),
        text("view_used"),
        text("landmark"),
        text("narration")
    )
}

/// The score at which a shot is kept as it is.
pub const GOOD: i64 = 80;

/// The score of a shot's answer, 0 to 100.
///
/// # Complexity
/// O(1).
pub fn score_of(answer: &Value) -> i64 {
    answer
        .get("score")
        .and_then(Value::as_f64)
        .filter(|n| n.is_finite())
        .map_or(0, |n| n.round() as i64)
        .clamp(0, 100)
}

/// The move a shot's answer asks for, or none when the shot is good enough or no camera move
/// could help it (the scene lacks something).
///
/// # Complexity
/// O(1).
pub fn move_for(answer: &Value) -> Option<Move> {
    let helps = answer.get("camera_can_help") == Some(&Value::Bool(true));
    (score_of(answer) < GOOD && helps).then(|| clean_move(answer))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camera() -> Value {
        json!({"from": [0.0, 0.0, 1.5], "to": [0.0, 1.0, 1.5], "look": [0.0, 10.0, 1.5], "look_to": [0.0, 11.0, 1.5]})
    }

    #[test]
    fn a_wild_move_is_held_inside_what_a_camera_can_do() {
        let m = clean_move(&json!({"dolly": 99, "lift": -50, "slide": "x", "orbit": 400}));
        assert_eq!((m.dolly, m.lift, m.slide, m.orbit), (3.0, -1.5, 0.0, 25.0));
    }

    #[test]
    fn a_dolly_goes_toward_the_subject_and_stops_a_metre_short_of_it() {
        let mut c = camera();
        assert!(apply(
            &mut c,
            &Move {
                dolly: 3.0,
                ..Move::default()
            }
        ));
        assert_eq!(point(c.get("from")), Some([0.0, 3.0, 1.5]));
        assert_eq!(point(c.get("look")), Some([0.0, 10.0, 1.5]));
        let mut near = json!({"from": [0.0, 0.0, 1.5], "look": [0.0, 2.5, 1.5]});
        apply(
            &mut near,
            &Move {
                dolly: 3.0,
                ..Move::default()
            },
        );
        assert_eq!(point(near.get("from")), Some([0.0, 1.5, 1.5]));
    }

    #[test]
    fn a_slide_moves_the_camera_and_what_it_looks_at_together_and_never_below_the_ground() {
        let mut c = camera();
        apply(
            &mut c,
            &Move {
                slide: 2.0,
                lift: -5.0,
                ..Move::default()
            },
        );
        assert_eq!(point(c.get("from")), Some([2.0, 0.0, LOWEST]));
        assert_eq!(point(c.get("look")), Some([2.0, 10.0, LOWEST]));
    }

    #[test]
    fn an_orbit_swings_the_camera_round_the_subject_at_the_same_distance() {
        let mut c = camera();
        apply(
            &mut c,
            &Move {
                orbit: 90.0,
                ..Move::default()
            },
        );
        let from = point(c.get("from")).unwrap_or_default();
        assert!(
            (from[0] - 10.0).abs() < 1e-9 && (from[1] - 10.0).abs() < 1e-9,
            "{from:?}"
        );
        assert_eq!(point(c.get("look")), Some([0.0, 10.0, 1.5]));
    }

    #[test]
    fn a_camera_without_a_point_to_look_at_is_left_alone() {
        let mut c = json!({"from": [0, 0, 1]});
        assert!(!apply(
            &mut c,
            &Move {
                dolly: 1.0,
                ..Move::default()
            }
        ));
    }

    #[test]
    fn only_a_shot_that_is_not_ok_is_moved_and_the_brief_names_what_it_must_show() {
        assert_eq!(
            move_for(&json!({"score": 90, "camera_can_help": true, "dolly": 3})),
            None
        );
        assert_eq!(
            move_for(&json!({"score": 20, "camera_can_help": false, "dolly": 3})),
            None
        );
        let m = move_for(&json!({"score": 40, "camera_can_help": true, "dolly": 3, "orbit": 20}));
        assert_eq!(m.map(|m| (m.dolly, m.orbit)), Some((3.0, 20.0)));
        let said = brief(&json!({"id": "a", "narration": "Halo", "landmark": "Plaza"}));
        assert!(said.contains("id a") && said.contains("Plaza") && said.contains("Halo"));
        assert!(review_schema().get("required").is_some());
    }
}
