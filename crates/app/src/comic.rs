//! Making a motion comic into a video: each scene is painted once, the camera pushes slowly
//! into it, the words of the narration light up one by one, and a narrator reads it.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use sanggar_ad::raster::Picture;
use sanggar_ad::storyboard::Area;
use sanggar_core::comic::{
    HEIGHT, Mood, Scene, Shot, WIDTH, caption_svg, end_svg, place_svg, push_in, scene_svg,
    word_times,
};
use sanggar_core::story::caption_chunks;

use crate::paint::pixels;
use crate::speech::Speech;

/// Frames a second.
const FPS: u32 = 30;

/// Seconds the closing card stays.
const END_SECONDS: f64 = 3.0;

/// Seconds the place card stays at the start.
const PLACE_SECONDS: f64 = 4.0;

/// The shortest a scene is shown, however short its line.
const LEAST: f64 = 2.0;

/// Quiet kept after the narrator before the next scene, in seconds.
const BREATH: f64 = 0.45;

/// Everything a motion comic needs.
#[derive(Clone, Debug)]
pub struct Comic {
    /// Where it happens, for the card in the corner.
    pub place: String,
    /// Which episode, for the same card.
    pub episode: String,
    /// The question the closing card asks.
    pub question: String,
    /// What the red button on the closing card says.
    pub next: String,
    /// The scenes, in order.
    pub scenes: Vec<Scene>,
}

/// The most scenes a comic has.
const MOST_SCENES: usize = 16;

/// How to write a motion comic: a story told in flat pictures read by a narrator.
///
/// # Complexity
/// O(1).
pub fn instructions() -> String {
    "You write a short vertical motion comic: a serial episode told in flat vector pictures \
     that a narrator reads, one short line per picture. Answer with JSON only. 'place' is the \
     name of where it happens, at most three words; 'episode' names the series and episode, \
     such as 'Penantian Hujan - Musim 1 Episode 1'; 'scenes' is 8 to 14 items; 'question' is \
     the cliffhanger the closing card asks, a sentence of at most 12 words; 'next' is what the \
     button to the next episode says. Each scene has 'line', the narration: one emotion and \
     at most 8 words, in exactly the language of the request. Each scene also picks 'shot': \
     'crowd' (many people seen from the front, set 'rows' from 3 to 10 for how many), 'close' \
     (one big face; set 'flag' true if it cries), 'lone' (one small figure far away on an empty \
     plain; set 'flag' true if it is melting away) or 'empty' (only land and sky). And it picks \
     'mood': 'dusk' (warm orange evening), 'storm' (grey rain) or 'night' (violet). Begin with \
     a hook, alternate wide pictures (crowd, lone, empty) with close ones, let the mood change \
     as the tension changes, and end on the moment that makes the viewer want the next episode. \
     Invent your own characters and events; keep the story respectful and never show a real \
     person."
        .to_owned()
}

/// The shape the agent's answer must have.
///
/// # Complexity
/// O(1).
pub fn schema() -> serde_json::Value {
    let text = |most: u32| serde_json::json!({ "type": "string", "maxLength": most });
    serde_json::json!({
        "type": "object",
        "required": ["place", "episode", "question", "next", "scenes"],
        "properties": {
            "place": text(30), "episode": text(60), "question": text(90), "next": text(30),
            "scenes": {
                "type": "array", "minItems": 4, "maxItems": MOST_SCENES,
                "items": {
                    "type": "object",
                    "required": ["line", "shot", "mood"],
                    "properties": {
                        "line": text(90),
                        "shot": { "enum": ["crowd", "close", "lone", "empty"] },
                        "mood": { "enum": ["dusk", "storm", "night"] },
                        "rows": { "type": "integer", "minimum": 1, "maximum": 12 },
                        "flag": { "type": "boolean" }
                    }
                }
            }
        }
    })
}

/// The comic in the agent's answer, every text cut to what a card allows.
///
/// # Complexity
/// O(n) in the length of the answer.
pub fn read_draft(answer: &str) -> Result<Comic, String> {
    let found: serde_json::Value =
        serde_json::from_str(answer).map_err(|_| "the agent did not answer with JSON")?;
    let tidy = |value: Option<&serde_json::Value>, most: usize| -> String {
        let words = value.and_then(serde_json::Value::as_str).unwrap_or("");
        words
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(most)
            .collect()
    };
    let scenes: Vec<Scene> = found
        .get("scenes")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|one| {
            let line = tidy(one.get("line"), 90);
            let flag = one.get("flag").and_then(serde_json::Value::as_bool) == Some(true);
            let rows = one
                .get("rows")
                .and_then(serde_json::Value::as_u64)
                .map_or(5, |n| n.clamp(1, 12) as u32);
            let shot = match one.get("shot").and_then(serde_json::Value::as_str)? {
                "crowd" => Shot::Crowd { rows },
                "close" => Shot::Close { tears: flag },
                "lone" => Shot::Lone { melting: flag },
                "empty" => Shot::Empty,
                _ => return None,
            };
            let mood = match one.get("mood").and_then(serde_json::Value::as_str) {
                Some("storm") => Mood::Storm,
                Some("night") => Mood::Night,
                _ => Mood::Dusk,
            };
            (!line.is_empty()).then_some(Scene { mood, shot, line })
        })
        .take(MOST_SCENES)
        .collect();
    if scenes.len() < 3 {
        return Err("the agent wrote too little; try describing the story again".to_owned());
    }
    Ok(Comic {
        place: tidy(found.get("place"), 30),
        episode: tidy(found.get("episode"), 60),
        question: tidy(found.get("question"), 90),
        next: tidy(found.get("next"), 30),
        scenes,
    })
}

/// How long a scene stays: the narration and a breath, but never under `LEAST`.
///
/// # Complexity
/// O(1).
pub fn scene_seconds(spoken: f64) -> f64 {
    (spoken + BREATH).max(LEAST)
}

/// The word lit at `second` of a scene whose words are timed as `times`, as (chunk, word
/// within the chunk). The last word stays lit after it is said, and the first before.
///
/// # Complexity
/// O(w) in the number of words.
pub fn lit_at(times: &[(String, f64, f64)], chunks: &[Vec<String>], second: f64) -> (usize, usize) {
    let word = times
        .iter()
        .position(|(_, start, end)| second >= *start && second < *end)
        .unwrap_or(if second <= 0.0 {
            0
        } else {
            times.len().saturating_sub(1)
        });
    let mut before = 0;
    for (n, chunk) in chunks.iter().enumerate() {
        if word < before + chunk.len() {
            return (n, word - before);
        }
        before += chunk.len();
    }
    (chunks.len().saturating_sub(1), 0)
}

/// The chunks of a line as lists of words.
///
/// # Complexity
/// O(n) in the length of the line.
fn chunked(line: &str) -> Vec<Vec<String>> {
    caption_chunks(line)
        .iter()
        .map(|chunk| chunk.split_whitespace().map(str::to_owned).collect())
        .collect()
}

/// A picture of `svg` at the size of every frame.
///
/// # Complexity
/// O(s + p) for an SVG of s bytes and p pixels.
fn painted(svg: &str) -> Result<Picture, String> {
    let (w, h) = (WIDTH as u32, HEIGHT as u32);
    Picture::new(w, h, pixels(svg, (w, h))?).ok_or_else(|| "a picture of the wrong size".to_owned())
}

/// What reads a line aloud: an audio file and its length in seconds. ElevenLabs when the
/// person chose it, with an error if it fails; otherwise the voice of this Mac, with `None`
/// (a silent scene) if that is missing.
///
/// # Complexity
/// O(n) in the length of the line, plus the time the voice takes.
fn narrate(
    speech: &Speech,
    ffmpeg: &Path,
    folder: &Path,
    n: usize,
    line: &str,
) -> Result<Option<(PathBuf, f64)>, String> {
    let file = if speech.is_cloud() {
        let file = folder.join(format!("voice{n}.mp3"));
        speech.speak(line, &file)?;
        file
    } else {
        let file = folder.join(format!("voice{n}.aiff"));
        let said = Command::new("say")
            .args(["-v", "Damayanti", "-r", "150", "-o"])
            .arg(&file)
            .arg("--")
            .arg(line)
            .status();
        if !said.is_ok_and(|status| status.success()) {
            return Ok(None);
        }
        file
    };
    let out = Command::new(ffmpeg.with_file_name("ffprobe"))
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "csv=p=0",
        ])
        .arg(&file)
        .output()
        .map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse()
        .ok()
        .map(|seconds| (file, seconds)))
}

/// Makes `comic` into the video `out`, in a vertical 720 by 1280, working in `folder`.
///
/// # Complexity
/// O(f p) for f frames of p pixels; the voice and `ffmpeg` dominate.
pub fn render(
    comic: &Comic,
    speech: &Speech,
    ffmpeg: &Path,
    folder: &Path,
    out: &Path,
) -> Result<(), String> {
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let silent = folder.join("silent.mp4");
    let mut video = Command::new(ffmpeg)
        .args(["-y", "-v", "error", "-f", "rawvideo", "-pix_fmt", "rgba"])
        .args(["-s", &format!("{}x{}", WIDTH as u32, HEIGHT as u32)])
        .args(["-r", &FPS.to_string(), "-i", "-"])
        .args(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "20"])
        .arg(&silent)
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut sink = video.stdin.take().ok_or("no pipe to ffmpeg")?;
    let place = painted(&place_svg(&comic.place, &comic.episode))?;
    let mut lengths = Vec::new();
    let mut voices = Vec::new();
    let mut elapsed = 0.0;
    for (n, scene) in comic.scenes.iter().enumerate() {
        let heard = narrate(speech, ffmpeg, folder, n, &scene.line)?;
        let spoken = heard.as_ref().map_or_else(
            || 0.4 * scene.line.split_whitespace().count() as f64,
            |(_, seconds)| *seconds,
        );
        let seconds = scene_seconds(spoken);
        let master = painted(&scene_svg(scene))?;
        let times = word_times(&scene.line, spoken.max(0.5));
        let chunks = chunked(&scene.line);
        let mut captions: HashMap<(usize, usize), Picture> = HashMap::new();
        let frames = (seconds * f64::from(FPS)).round() as u32;
        for frame in 0..frames {
            let second = f64::from(frame) / f64::from(FPS);
            let share = push_in(second, seconds) as f32;
            let (w, h) = (WIDTH as f32, HEIGHT as f32);
            let area = Area {
                x: w * (1.0 - share) / 2.0,
                y: h * (1.0 - share) / 2.0,
                width: w * share,
                height: h * share,
            };
            let mut picture = master.resample(area, WIDTH as u32, HEIGHT as u32);
            if elapsed + second < PLACE_SECONDS {
                picture.over(&place, 0, 0);
            }
            if second < spoken + 0.2 {
                let key = lit_at(&times, &chunks, second);
                if let Entry::Vacant(slot) = captions.entry(key) {
                    let words = chunks.get(key.0).cloned().unwrap_or_default();
                    slot.insert(painted(&caption_svg(&words, key.1))?);
                }
                if let Some(caption) = captions.get(&key) {
                    picture.over(caption, 0, 0);
                }
            }
            sink.write_all(picture.data()).map_err(|e| e.to_string())?;
        }
        elapsed += seconds;
        lengths.push(seconds);
        voices.push(heard.map(|(file, _)| file));
    }
    let ending = painted(&end_svg(&comic.question, &comic.next))?;
    for _ in 0..(END_SECONDS * f64::from(FPS)) as u32 {
        sink.write_all(ending.data()).map_err(|e| e.to_string())?;
    }
    drop(sink);
    let done = video.wait().map_err(|e| e.to_string())?;
    if !done.success() {
        return Err("ffmpeg could not make the pictures into a video".to_owned());
    }
    lengths.push(END_SECONDS);
    voices.push(None);
    mix(ffmpeg, folder, &silent, &voices, &lengths, out)
}

/// Lays the narration, each line padded to the length of its scene, under the silent video.
///
/// # Complexity
/// O(s) for s scenes, plus the time `ffmpeg` takes.
fn mix(
    ffmpeg: &Path,
    folder: &Path,
    silent: &Path,
    voices: &[Option<PathBuf>],
    lengths: &[f64],
    out: &Path,
) -> Result<(), String> {
    let mut command = Command::new(ffmpeg);
    command.args(["-y", "-v", "error", "-i"]).arg(silent);
    let mut graph = String::new();
    for (n, (voice, seconds)) in voices.iter().zip(lengths).enumerate() {
        match voice {
            Some(file) => {
                command.arg("-i").arg(file);
            }
            None => {
                command.args([
                    "-f",
                    "lavfi",
                    "-t",
                    &format!("{seconds:.3}"),
                    "-i",
                    "anullsrc=r=22050:cl=mono",
                ]);
            }
        }
        graph.push_str(&format!(
            "[{}:a]aresample=22050,aformat=channel_layouts=mono,apad=whole_dur={seconds:.3},atrim=0:{seconds:.3}[a{n}];",
            n + 1
        ));
    }
    for n in 0..voices.len() {
        graph.push_str(&format!("[a{n}]"));
    }
    graph.push_str(&format!("concat=n={}:v=0:a=1[voice]", voices.len()));
    let _ = folder;
    let done = command
        .args(["-filter_complex", &graph, "-map", "0:v", "-map", "[voice]"])
        .args(["-c:v", "copy", "-c:a", "aac", "-b:a", "128k", "-shortest"])
        .arg(out)
        .status()
        .map_err(|e| e.to_string())?;
    if done.success() {
        Ok(())
    } else {
        Err("ffmpeg could not lay the voice under the pictures".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_agents_answer_becomes_scenes_and_bad_ones_are_dropped() {
        let answer = r#"{"place":"Gurun","episode":"Ep 1","question":"Siapa?","next":"Lanjut",
            "scenes":[{"line":"Satu","shot":"crowd","mood":"storm","rows":99},
                      {"line":"Dua","shot":"close","mood":"night","flag":true},
                      {"line":"Tiga","shot":"lone","mood":"dusk","flag":true},
                      {"line":"","shot":"empty","mood":"dusk"},
                      {"line":"Lima","shot":"dragon","mood":"dusk"}]}"#;
        let comic = read_draft(answer).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(comic.scenes.len(), 3);
        assert_eq!(
            comic.scenes.first().map(|s| s.shot),
            Some(Shot::Crowd { rows: 12 })
        );
        assert_eq!(
            comic.scenes.get(1).map(|s| (s.mood, s.shot)),
            Some((Mood::Night, Shot::Close { tears: true }))
        );
        assert!(read_draft("not json").is_err());
        assert!(read_draft(r#"{"scenes":[]}"#).is_err());
    }

    #[test]
    fn a_short_line_still_gets_its_two_seconds() {
        assert!((scene_seconds(0.3) - LEAST).abs() < 1e-9);
        assert!((scene_seconds(3.0) - 3.45).abs() < 1e-9);
    }

    #[test]
    fn the_lit_word_follows_the_voice_across_chunks() {
        let line = "air matamu jatuh di atas sumur";
        let times = word_times(line, 3.0);
        let chunks = chunked(line);
        assert_eq!(lit_at(&times, &chunks, 0.0), (0, 0));
        let last = lit_at(&times, &chunks, 99.0);
        assert_eq!(last.0, chunks.len() - 1);
        let (chunk, word) = lit_at(&times, &chunks, 1.5);
        assert!(chunks.get(chunk).is_some_and(|c| word < c.len()));
    }
}
