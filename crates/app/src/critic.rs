//! The writer looks at its own pictures: each scene is drawn small, an agent that can see looks
//! at them all, and it may mend what is wrong in two ways only: another kind of shot, or a
//! new drawing of an object it drew itself. One round, a few mends, all through the same
//! safety checks as the first draft.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use sanggar_core::comic::{HEIGHT, Shot, WIDTH, safe_drawing, scene_svg_with};
use serde_json::{Value, json};

use crate::comic::{Comic, painted};
use crate::tools::Tools;

/// The most mends made in one round.
const MOST_MENDS: usize = 4;

/// What the critic is told.
///
/// # Complexity
/// O(1).
#[must_use]
pub fn instructions() -> String {
    "You see the pictures of a short vertical motion comic, in order, each with the narration \
     the viewer hears. Look for what is wrong: a thing the narration names that is not in the \
     picture, an object drawn too small or too plain to read, two pictures that look the same, \
     a figure whose body looks wrong. Answer with JSON only: 'fixes' holds at most 4 mends. \
     A mend has 'scene' (the number, from 1), 'why' (short), and 'action': 'shot' with \
     'shot' set to crowd, close, lone or empty, to show the scene another way; or 'redraw' with \
     'object' (the name of an object the writer drew) and 'svg' (its new drawing: flat shapes \
     in a box of 100 by 100 using only rect, circle, ellipse, line, polygon, polyline, path \
     and g, hex colours, no text, large and simple). When the pictures are fine, 'fixes' is \
     empty. Never invent a mend to look busy."
        .to_owned()
}

/// The shape of the critic's answer.
///
/// # Complexity
/// O(1).
#[must_use]
pub fn schema() -> Value {
    json!({
        "type": "object", "required": ["fixes"],
        "properties": { "fixes": { "type": "array", "maxItems": MOST_MENDS, "items": {
            "type": "object", "required": ["scene", "action", "why"],
            "properties": {
                "scene": { "type": "integer", "minimum": 1, "maximum": 16 },
                "why": { "type": "string", "maxLength": 120 },
                "action": { "enum": ["shot", "redraw"] },
                "shot": { "enum": ["crowd", "close", "lone", "empty"] },
                "object": { "type": "string", "maxLength": 30 },
                "svg": { "type": "string", "maxLength": 1400 }
            } } } },
    })
}

/// Makes the mends in `answer` to `comic` and says what was done, one line each. A mend that
/// asks for something not allowed, or for a drawing that is not safe, is left out.
///
/// # Complexity
/// O(m n) for m mends and n scenes.
pub fn mend(comic: &mut Comic, answer: &str) -> Vec<String> {
    let fixes = serde_json::from_str::<Value>(answer)
        .ok()
        .and_then(|v| v.get("fixes").and_then(Value::as_array).cloned())
        .unwrap_or_default();
    let mut done = Vec::new();
    for fix in fixes.iter().take(MOST_MENDS) {
        let scene = fix
            .get("scene")
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
            .and_then(|n| n.checked_sub(1));
        let why = fix.get("why").and_then(Value::as_str).unwrap_or("").trim();
        match (fix.get("action").and_then(Value::as_str), scene) {
            (Some("shot"), Some(at)) => {
                let shot = match fix.get("shot").and_then(Value::as_str) {
                    Some("crowd") => Shot::Crowd { rows: 5 },
                    Some("close") => Shot::Close,
                    Some("lone") => Shot::Lone { melting: false },
                    Some("empty") => Shot::Empty,
                    _ => continue,
                };
                if let Some(one) = comic.scenes.get_mut(at) {
                    one.shot = shot;
                    done.push(format!("scene {}: another shot ({why})", at + 1));
                }
            }
            (Some("redraw"), Some(at)) => {
                let name = fix.get("object").and_then(Value::as_str).unwrap_or("");
                let art = fix
                    .get("svg")
                    .and_then(Value::as_str)
                    .and_then(safe_drawing);
                if at < comic.scenes.len()
                    && let (Some(art), Some(one)) = (
                        art,
                        comic
                            .objects
                            .iter_mut()
                            .find(|o| o.name.eq_ignore_ascii_case(name)),
                    )
                {
                    one.art = art;
                    done.push(format!("scene {}: {name} drawn again ({why})", at + 1));
                }
            }
            _ => {}
        }
    }
    done
}

/// Draws each scene small, to files in `folder`, for the critic to look at.
///
/// # Complexity
/// O(s p) for s scenes of p pixels.
fn pictures(comic: &Comic, ffmpeg: &Path, folder: &Path) -> Result<Vec<PathBuf>, String> {
    use std::io::Write as _;
    let mut files = Vec::new();
    for (n, scene) in comic.scenes.iter().enumerate() {
        let picture = painted(&scene_svg_with(scene, &comic.cast, &comic.objects, n))?;
        let out = folder.join(format!("look{n}.png"));
        let mut child = Command::new(ffmpeg)
            .args(["-y", "-v", "error", "-f", "rawvideo", "-pix_fmt", "rgba"])
            .args(["-s", &format!("{}x{}", WIDTH as u32, HEIGHT as u32)])
            .args(["-i", "-", "-frames:v", "1", "-vf", "scale=270:480"])
            .arg(&out)
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        {
            let mut pipe = child.stdin.take().ok_or("no pipe to ffmpeg")?;
            pipe.write_all(picture.data()).map_err(|e| e.to_string())?;
        }
        if !child.wait().map_err(|e| e.to_string())?.success() {
            return Err("ffmpeg could not draw a picture to look at".to_owned());
        }
        files.push(out);
    }
    Ok(files)
}

/// One round of the writer looking at its pictures. Returns what was mended; an agent that
/// cannot see (a local one) mends nothing and the comic stays as written.
///
/// # Complexity
/// O(s p) for s scenes of p pixels; the agent dominates.
pub fn review(tools: &dyn Tools, comic: &mut Comic, ffmpeg: &Path, folder: &Path) -> Vec<String> {
    let Ok(files) = pictures(comic, ffmpeg, folder) else {
        return Vec::new();
    };
    let told: String = comic
        .scenes
        .iter()
        .enumerate()
        .map(|(n, s)| format!("{}. {}\n", n + 1, s.line))
        .collect();
    let Ok(answer) = tools.look(&instructions(), &told, &files, &schema()) else {
        return Vec::new();
    };
    let _ = std::fs::write(folder.join("critique.json"), &answer);
    mend(comic, &answer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::comic::read_draft;

    #[test]
    fn the_critic_may_change_a_shot_or_redraw_its_own_object_and_nothing_else() {
        let draft = r##"{"world":{"entities":["kerbau"],"relations":[]},
          "objects":[{"name":"kerbau","words":["kerbau"],"place":"ground","on_land":true,
            "svg":"<circle cx=\"50\" cy=\"50\" r=\"10\" fill=\"#111111\"/>"}],
          "place":"S","episode":"E","question":"?","next":"n",
          "cast":[{"name":"A","skin":1,"hair":"short","shirt":1}],
          "scenes":[{"line":"Satu","shot":"empty","mood":"noon","setting":"paddy"},
                    {"line":"Dua","shot":"lone","mood":"noon","setting":"paddy"},
                    {"line":"Tiga","shot":"close","mood":"noon","setting":"paddy"}]}"##;
        let mut comic = read_draft(draft).unwrap_or_else(|e| panic!("{e}"));
        let answer = r##"{"fixes":[
          {"scene":1,"action":"shot","shot":"lone","why":"empty again"},
          {"scene":2,"action":"redraw","object":"Kerbau","why":"too small",
           "svg":"<ellipse cx=\"50\" cy=\"60\" rx=\"40\" ry=\"24\" fill=\"#222233\"/>"},
          {"scene":2,"action":"redraw","object":"kerbau","why":"trick","svg":"<script>x</script>"},
          {"scene":3,"action":"redraw","object":"ghost","why":"none","svg":"<circle cx=\"5\" cy=\"5\" r=\"2\" fill=\"#fff\"/>"},
          {"scene":9,"action":"shot","shot":"crowd","why":"no such scene"},
          {"scene":2,"action":"shot","shot":"dragon","why":"unknown"}]}"##;
        let done = mend(&mut comic, answer);
        assert_eq!(done.len(), 2, "{done:?}");
        assert_eq!(
            comic.scenes.first().map(|s| s.shot),
            Some(Shot::Lone { melting: false })
        );
        assert!(
            comic
                .objects
                .first()
                .is_some_and(|o| o.art.contains("#222233"))
        );
        assert!(mend(&mut comic, "not json").is_empty());
        assert!(instructions().contains("Never invent a mend"));
    }
}
