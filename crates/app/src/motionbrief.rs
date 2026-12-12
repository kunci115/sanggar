//! The prompt director for video: a short idea of what moves becomes a brief with the camera,
//! the action in time order, and what stays still. The cloud service does this to every prompt
//! and cannot be told not to; this is the same step, done by whichever agent the person chose.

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
     with JSON only."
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
}
