//! The prompt director for video: a short idea of what moves becomes a brief with the camera,
//! the action in time order, and what stays still. The cloud service does this to every prompt
//! and cannot be told not to; this is the same step, done by whichever agent the person chose.

use std::path::Path;

use serde_json::{Value, json};

use crate::tools::Tools;

/// The longest brief kept, in characters: the video model reads a few sentences, not an essay.
const MOST: usize = 700;

/// How to write the brief.
///
/// # Complexity
/// O(1).
#[must_use]
pub fn instructions() -> String {
    "You rewrite a short idea of motion into one brief for an image-to-video model. The first \
     picture already exists and shows the subject, so never describe or change what it looks \
     like and never add people, animals or things that are not in the idea. Write 2 to 4 plain \
     sentences in English, under 70 words: first the camera (say 'locked-off static camera, no \
     camera movement' unless the idea asks for a move), then the action in the order it \
     happens with its speed (slow, small, steady), then what stays perfectly still (the \
     background, the buildings, the furniture). Name the one or two things that move and make \
     their motion visible: steam rises and curls, leaves sway, hair moves in the breeze. Answer \
     with JSON only. The video models read only English: write the brief in English even when \
     the idea is in another language such as Indonesian."
        .to_owned()
}

/// The shape the agent's answer must have.
///
/// # Complexity
/// O(1).
#[must_use]
pub fn schema() -> Value {
    json!({
        "type": "object",
        "properties": { "brief": { "type": "string" } },
        "required": ["brief"],
    })
}

/// The brief in the agent's `answer`, or `idea` itself when the answer is empty or not JSON, so
/// a clip is never made worse by a failed rewrite.
///
/// # Complexity
/// O(n) in the answer.
#[must_use]
pub fn read_brief(answer: &str, idea: &str) -> String {
    let found = serde_json::from_str::<Value>(answer)
        .ok()
        .and_then(|v| v.get("brief").and_then(Value::as_str).map(str::to_owned))
        .map(|b| b.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|b| b.chars().count() >= 20)
        .map(|b| b.chars().take(MOST).collect::<String>());
    found.unwrap_or_else(|| idea.to_owned())
}

/// Asks the chosen agent to turn `idea` into a brief for a picture that shows `picture`.
///
/// # Complexity
/// O(n) in the sizes; the agent dominates.
pub fn brief(tools: &dyn Tools, picture: &str, idea: &str) -> Result<String, String> {
    let ask = format!("The first picture shows: {picture}\nThe idea of the motion: {idea}");
    let answer = tools.write(&instructions(), &ask, &schema())?;
    Ok(read_brief(&answer, idea))
}

/// How to write the per-second timeline when the agent can see the first picture.
///
/// # Complexity
/// O(1).
#[must_use]
pub fn seeing_instructions(seconds: u32) -> String {
    format!(
        "You see the first picture of a video and are given the idea of its motion. Write what \
         happens second by second for {seconds} seconds, as seconds 0 to {seconds}: one entry \
         per second with 'second' and 'text'. Each text is one dense comma-separated visual \
         description in English of what is really in the picture (shot type, light, the subject \
         and the things around it as you see them, the camera, the action at that moment). Start \
         from exactly what the picture shows and never add people, animals or things that are \
         not in it. Say 'locked-off static camera, camera completely still' unless the idea asks \
         for a camera move, name the one or two things that move and how, and say that everything \
         else stays perfectly still. No commentary. The video models read only English: write every text in English even when \
         the idea is in another language such as Indonesian. Answer with JSON only."
    )
}

/// The shape of the answer: an entry for each second.
///
/// # Complexity
/// O(1).
#[must_use]
pub fn seeing_schema() -> Value {
    json!({
        "type": "object", "required": ["moments"],
        "properties": { "moments": { "type": "array", "minItems": 2, "maxItems": 9, "items": {
            "type": "object", "required": ["second", "text"],
            "properties": { "second": { "type": "integer", "minimum": 0, "maximum": 8 },
                            "text": { "type": "string", "maxLength": 400 } } } } },
    })
}

/// The timeline in `answer` as lines `(at N seconds: ...)`, in time order, or `idea` when the
/// answer holds fewer than two usable moments.
///
/// # Complexity
/// O(n log n) in the moments.
#[must_use]
pub fn read_timeline(answer: &str, idea: &str) -> String {
    let mut moments: Vec<(u64, String)> = serde_json::from_str::<Value>(answer)
        .ok()
        .and_then(|v| v.get("moments").and_then(Value::as_array).cloned())
        .into_iter()
        .flatten()
        .filter_map(|m| {
            let text = m.get("text")?.as_str()?;
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            let second = m.get("second")?.as_u64()?;
            (text.chars().count() >= 10).then_some((second, text))
        })
        .collect();
    moments.sort_by_key(|(second, _)| *second);
    moments.dedup_by_key(|(second, _)| *second);
    if moments.len() < 2 {
        return idea.to_owned();
    }
    moments
        .iter()
        .map(|(second, text)| format!("(at {second} seconds: {text})"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The brief for a clip of `seconds`: a per-second timeline written by an agent that looks at
/// `picture` when it can (a cloud agent), else the text brief of an agent that only reads.
///
/// # Complexity
/// O(n) in the sizes; the agent dominates.
pub fn timeline(
    tools: &dyn Tools,
    picture: &Path,
    described: &str,
    idea: &str,
    seconds: u32,
) -> Result<String, String> {
    let ask = format!("The idea of the motion: {idea}");
    match tools.look(
        &seeing_instructions(seconds),
        &ask,
        &[picture.to_path_buf()],
        &seeing_schema(),
    ) {
        Ok(answer) => Ok(read_timeline(&answer, idea)),
        Err(_) => brief(tools, described, idea),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_good_brief_is_kept_tidy_and_a_bad_answer_falls_back_to_the_idea() {
        let idea = "steam rises";
        let said = r#"{"brief":"Locked-off static camera.   Steam rises and curls from the cup, slowly."}"#;
        assert_eq!(
            read_brief(said, idea),
            "Locked-off static camera. Steam rises and curls from the cup, slowly."
        );
        assert_eq!(read_brief("not json", idea), idea);
        assert_eq!(read_brief(r#"{"brief":"short"}"#, idea), idea);
        assert_eq!(read_brief(r#"{"other":1}"#, idea), idea);
        let long = format!(r#"{{"brief":"{}"}}"#, "word ".repeat(400));
        assert_eq!(read_brief(&long, idea).chars().count(), MOST);
    }

    #[test]
    fn the_instructions_keep_the_picture_and_the_camera_still() {
        let text = instructions();
        assert!(text.contains("never describe or change"));
        assert!(text.contains("locked-off static camera"));
    }

    #[test]
    fn a_seen_timeline_is_ordered_per_second_and_a_thin_answer_falls_back() {
        let said = r#"{"moments":[{"second":2,"text":"same shot, steam drifts right, all else still"},
            {"second":0,"text":"medium shot, locked-off camera, a red scooter by a cafe"},
            {"second":0,"text":"a duplicate second that is dropped"},
            {"second":1,"text":"x"}]}"#;
        assert_eq!(
            read_timeline(said, "idea"),
            "(at 0 seconds: medium shot, locked-off camera, a red scooter by a cafe)\n(at 2 seconds: same shot, steam drifts right, all else still)"
        );
        assert_eq!(read_timeline(r#"{"moments":[]}"#, "idea"), "idea");
        assert_eq!(read_timeline("nope", "idea"), "idea");
        assert!(seeing_instructions(2).contains("seconds 0 to 2"));
        assert!(seeing_instructions(2).contains("write every text in English"));
        assert!(instructions().contains("in English even when"));
    }
}
