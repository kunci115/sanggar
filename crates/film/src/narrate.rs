//! The narrator: one ElevenLabs recording per shot, kept by the text and voice so a shot that
//! did not change is never paid for twice, and each shot's length set by its recording.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

use crate::sha1::sha1_hex;

/// The stock voice used when a spec names none.
pub const USUAL_VOICE: &str = "21m00Tcm4TlvDq8ikWAM";

/// The model that speaks Indonesian well enough for these films.
const MODEL: &str = "eleven_multilingual_v2";

/// The name a recording is cached under: the same digest the first (Python) tool used.
///
/// # Complexity
/// O(n) in the text.
pub fn cache_name(voice: &str, text: &str) -> String {
    sha1_hex(format!("{voice}|{text}").as_bytes())
        .chars()
        .take(16)
        .collect()
}

/// The URL and JSON body that ask ElevenLabs to read `text`.
///
/// # Complexity
/// O(n) in the text.
pub fn request(voice: &str, text: &str) -> (String, Value) {
    let url =
        format!("https://api.elevenlabs.io/v1/text-to-speech/{voice}?output_format=mp3_44100_128");
    (url, json!({"text": text, "model_id": MODEL}))
}

/// The ElevenLabs key: the environment first, then `cloud.env` in the studio's folder.
///
/// # Complexity
/// O(l) for l lines of the file.
pub fn api_key() -> Result<String, String> {
    if let Ok(k) = std::env::var("ELEVENLABS_API_KEY")
        && !k.trim().is_empty()
    {
        return Ok(k.trim().to_owned());
    }
    let home = std::env::var("SANGGAR_HOME").unwrap_or_default();
    let text = fs::read_to_string(Path::new(&home).join("cloud.env")).unwrap_or_default();
    text.lines()
        .find_map(|l| l.strip_prefix("ELEVENLABS_API_KEY="))
        .map(|k| k.trim().to_owned())
        .filter(|k| !k.is_empty())
        .ok_or_else(|| "ELEVENLABS_API_KEY is not set".to_owned())
}

/// Reads `text` aloud through ElevenLabs and returns the MP3 bytes.
///
/// # Complexity
/// O(n) in the text and the audio; the service dominates.
pub fn speak(key: &str, voice: &str, text: &str) -> Result<Vec<u8>, String> {
    let (url, body) = request(voice, text);
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(180)))
        .http_status_as_error(false)
        .build()
        .into();
    let mut response = agent
        .post(&url)
        .header("xi-api-key", key)
        .header("Content-Type", "application/json")
        .send(body.to_string())
        .map_err(|e| format!("ElevenLabs could not answer: {e}"))?;
    let status = response.status().as_u16();
    let bytes = response
        .body_mut()
        .read_to_vec()
        .map_err(|e| format!("ElevenLabs could not answer: {e}"))?;
    if status >= 400 {
        return Err(format!("ElevenLabs refused with status {status}"));
    }
    Ok(bytes)
}

/// The length of an audio file in seconds, through `ffprobe`.
///
/// # Complexity
/// O(n) in the file.
pub fn probe_seconds(file: &Path) -> Result<f64, String> {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "csv=p=0",
        ])
        .arg(file)
        .output()
        .map_err(|e| format!("ffprobe: {e}"))?;
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse()
        .map_err(|_| format!("no duration for {}", file.display()))
}

/// Makes a recording of a text in a voice.
pub type Say<'a> = dyn FnMut(&str, &str) -> Result<Vec<u8>, String> + 'a;

/// The silence kept between one shot's voice and the next, in seconds.
pub const GAP: f64 = 0.1;

/// Writes `to` as `from` without silence at its start and end (ElevenLabs pads both), through ffmpeg.
///
/// # Complexity
/// O(n) in the audio.
pub fn trim_silence(from: &Path, to: &Path) -> Result<(), String> {
    let cut = "silenceremove=start_periods=1:start_threshold=-45dB:start_silence=0.03";
    let filter = format!("{cut},areverse,{cut},areverse");
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-i"])
        .arg(from)
        .args(["-af", &filter])
        .arg(to)
        .output()
        .map_err(|e| format!("ffmpeg: {e}"))?;
    out.status
        .success()
        .then_some(())
        .ok_or_else(|| "ffmpeg could not trim the voice".to_owned())
}

/// Makes the trimmed copy of a recording.
pub type Trim<'a> = dyn Fn(&Path, &Path) -> Result<(), String> + 'a;

/// Records every shot's narration into `out/audio`, trims its silence, sets `_audio` and `seconds`
/// (the voice's length plus [`GAP`]) on the shot,
/// and writes `out/resolved.json`. A recording that exists is reused. `say(voice, text)` makes
/// a new recording; `length(file)` measures one.
///
/// # Complexity
/// O(S) for S shots, plus one recording per shot whose text is new.
pub fn narrate(
    spec: &mut Value,
    out: &Path,
    say: &mut Say,
    trim: &Trim,
    length: &dyn Fn(&Path) -> Result<f64, String>,
) -> Result<(), String> {
    let audio = out.join("audio");
    fs::create_dir_all(&audio).map_err(|e| e.to_string())?;
    let voice = spec["voice"].as_str().unwrap_or(USUAL_VOICE).to_owned();
    for shot in spec["shots"]
        .as_array_mut()
        .ok_or("the spec has no shots")?
    {
        let text = shot["narration"].as_str().unwrap_or("").trim().to_owned();
        if text.is_empty() {
            continue;
        }
        let file: PathBuf = audio.join(format!("{}.mp3", cache_name(&voice, &text)));
        if !file.exists() {
            fs::write(&file, say(&voice, &text)?).map_err(|e| e.to_string())?;
        }
        let tight = audio.join(format!("{}.trim.mp3", cache_name(&voice, &text)));
        if !tight.exists() {
            trim(&file, &tight)?;
        }
        shot["seconds"] = json!(length(&tight)? + GAP);
        shot["_audio"] = json!(tight.to_string_lossy());
    }
    let text = serde_json::to_string_pretty(spec).map_err(|e| e.to_string())?;
    fs::write(out.join("resolved.json"), text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cache_name_is_the_one_the_python_tool_used() {
        assert_eq!(
            cache_name("21m00Tcm4TlvDq8ikWAM", "Halo dunia"),
            "5282985d00d5628b"
        );
    }

    #[test]
    fn a_recording_is_made_once_and_the_shot_is_its_trimmed_voice_plus_a_tenth() {
        let out = std::env::temp_dir().join(format!("sanggar-film-narrate-{}", std::process::id()));
        let _ = fs::remove_dir_all(&out);
        let mut spec = json!({"shots": [
            {"id": "a", "narration": "Halo dunia"},
            {"id": "b", "narration": ""},
            {"id": "c", "narration": "Panjang sekali"}]});
        let mut calls = 0;
        let trims = std::cell::Cell::new(0);
        let trim =
            |from: &Path, to: &Path| fs::copy(from, to).map(|_| ()).map_err(|e| e.to_string());
        narrate(
            &mut spec,
            &out,
            &mut |_, _| {
                calls += 1;
                Ok(vec![1, 2, 3])
            },
            &|a, b| {
                trims.set(trims.get() + 1);
                trim(a, b)
            },
            &|_| Ok(5.0),
        )
        .unwrap();
        assert_eq!((calls, trims.get()), (2, 2));
        assert_eq!(spec["shots"][0]["seconds"], 5.1);
        assert!(spec["shots"][1]["seconds"].is_null());
        assert!(
            spec["shots"][0]["_audio"]
                .as_str()
                .unwrap()
                .ends_with(".trim.mp3")
        );
        narrate(
            &mut spec,
            &out,
            &mut |_, _| Err("cached, must not be called".into()),
            &|_, _| Err("already trimmed".into()),
            &|_| Ok(5.0),
        )
        .unwrap();
        assert!(out.join("resolved.json").exists());
        fs::remove_dir_all(&out).unwrap();
    }

    #[test]
    fn the_request_names_the_voice_and_never_holds_the_key() {
        let (url, body) = request("V1", "Halo");
        assert!(url.contains("/text-to-speech/V1?"));
        assert_eq!(body["text"], "Halo");
        assert!(!body.to_string().contains("xi-api-key"));
    }
}
