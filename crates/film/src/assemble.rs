//! The final cut: per shot the frames, the title bar, the timed subtitles and the voice go
//! through ffmpeg, then all shots are joined and the loudness is set.

use std::fs;
use std::path::Path;
use std::process::Command;

use serde_json::Value;

use crate::{beats, overlay};

/// Loudness target (LUFS), true-peak ceiling (dBFS) and loudness range for the whole film.
const TARGET: &str = "I=-14:TP=-1.5:LRA=11";

/// How loud the music bed sits before it is ducked under the voice.
const MUSIC_GAIN: f64 = 0.5;

/// When each beat shows: `(start, end)` seconds, in proportion to its length, inside the
/// shot's `secs`: the voice starts at once and the shot ends [`narrate::GAP`] after it.
///
/// # Complexity
/// O(b) for b beats.
pub fn beat_times(beats: &[String], secs: f64) -> Vec<(f64, f64)> {
    let total = beats
        .iter()
        .map(|b| b.chars().count())
        .sum::<usize>()
        .max(1) as f64;
    let span = (secs - crate::narrate::GAP).max(0.5);
    let mut at = 0.0;
    beats
        .iter()
        .map(|b| {
            let share = span * b.chars().count() as f64 / total;
            let slot = (at, at + share);
            at += share;
            slot
        })
        .collect()
}

/// The `-filter_complex` graph of one shot: frames, title, a subtitle per beat shown only in
/// its time slot, and the voice from the first frame, padded to the shot. Returns the graph and the
/// label of the finished video.
///
/// # Complexity
/// O(b) for b beats.
pub fn filter_graph(beats: &[String], secs: f64, has_audio: bool, grade: &str) -> (String, String) {
    // The grade is on the 3D picture only, so the title and the subtitles keep their colours.
    let graded = if grade.is_empty() {
        String::new()
    } else {
        format!("{grade},")
    };
    let mut graph = format!(
        "[0:v]{graded}scale=out_color_matrix=bt709:out_range=tv,format=yuv420p[a0];[a0][1:v]overlay[v1]"
    );
    let mut last = "v1".to_owned();
    for (k, (from, to)) in beat_times(beats, secs).into_iter().enumerate() {
        let idx = k + 2;
        graph.push_str(&format!(
            ";[{last}][{idx}:v]overlay=enable='between(t,{from:.2},{to:.2})'[v{idx}]"
        ));
        last = format!("v{idx}");
    }
    let audio_idx = beats.len() + 2;
    if has_audio {
        graph.push_str(&format!(";[{audio_idx}:a]apad,atrim=duration={secs}[aud]"));
    } else {
        graph.push_str(&format!(
            ";anullsrc=r=44100:cl=stereo,atrim=duration={secs}[aud]"
        ));
    }
    (graph, last)
}

/// The ffmpeg arguments that make one shot's clip. `images` are the title PNG then one PNG per
/// beat, in order.
///
/// # Complexity
/// O(b) for b beats.
pub fn shot_args(
    frames: &Path,
    images: &[String],
    audio: Option<&str>,
    beats: &[String],
    secs: f64,
    (fps, grade): (u32, &str),
    out: &Path,
) -> Vec<String> {
    let mut args: Vec<String> = ["-v", "error", "-y", "-framerate"]
        .map(String::from)
        .to_vec();
    args.push(fps.to_string());
    args.extend(["-i".into(), format!("{}/f_%04d.png", frames.display())]);
    for image in images {
        args.extend(["-i".into(), image.clone()]);
    }
    if let Some(a) = audio {
        args.extend(["-i".into(), a.to_owned()]);
    }
    let (graph, last) = filter_graph(beats, secs, audio.is_some(), grade);
    args.extend([
        "-filter_complex".into(),
        graph,
        "-map".into(),
        format!("[{last}]"),
        "-map".into(),
        "[aud]".into(),
    ]);
    args.extend(["-t".into(), secs.to_string(), "-r".into(), "30".into()]);
    args.extend(
        [
            "-c:v",
            "libx264",
            "-crf",
            "20",
            "-pix_fmt",
            "yuv420p",
            "-colorspace",
            "bt709",
            "-color_primaries",
            "bt709",
            "-color_trc",
            "bt709",
            "-movflags",
            "+faststart",
            "-c:a",
            "aac",
            "-b:a",
            "160k",
        ]
        .map(String::from),
    );
    args.push(out.display().to_string());
    args
}

/// What loudnorm measured in a first pass: input loudness, true peak, range, threshold and offset.
#[derive(Debug, Clone, PartialEq)]
pub struct Measured {
    /// Integrated loudness of the input (LUFS).
    pub input_i: String,
    /// True peak of the input (dBTP).
    pub input_tp: String,
    /// Loudness range of the input (LU).
    pub input_lra: String,
    /// Gating threshold of the input (LUFS).
    pub input_thresh: String,
    /// Offset loudnorm suggests.
    pub target_offset: String,
}

/// Which loudness pass a join is.
#[derive(Debug, Clone, PartialEq)]
pub enum Pass {
    /// Measure only: print the numbers and write nothing.
    Measure,
    /// Normalise with the measured numbers, as a straight gain (no pumping).
    Final(Measured),
    /// Normalise in one pass (when no measurement could be read).
    Single,
}

/// Reads the JSON block loudnorm prints at the end of a measuring pass.
///
/// # Complexity
/// O(n) in the text.
pub fn parse_loudnorm(stderr: &str) -> Option<Measured> {
    let start = stderr.rfind('{')?;
    let end = stderr.get(start..)?.find('}')? + start;
    let v: Value = serde_json::from_str(stderr.get(start..=end)?).ok()?;
    let field = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
    Some(Measured {
        input_i: field("input_i")?,
        input_tp: field("input_tp")?,
        input_lra: field("input_lra")?,
        input_thresh: field("input_thresh")?,
        target_offset: field("target_offset")?,
    })
}

/// The loudnorm filter for a pass.
///
/// # Complexity
/// O(1).
fn loudnorm(pass: &Pass) -> String {
    match pass {
        Pass::Measure => format!("loudnorm={TARGET}:print_format=json"),
        Pass::Single => format!("loudnorm={TARGET}"),
        Pass::Final(m) => format!(
            "loudnorm={TARGET}:measured_I={}:measured_TP={}:measured_LRA={}:measured_thresh={}:offset={}:linear=true",
            m.input_i, m.input_tp, m.input_lra, m.input_thresh, m.target_offset
        ),
    }
}

/// The audio graph of the join: with a music bed, the bed is lowered and ducked under the voice
/// (the voice drives the compressor), then both are mixed and normalised.
///
/// # Complexity
/// O(1).
pub fn join_filter(music: bool, pass: &Pass) -> String {
    let norm = loudnorm(pass);
    if music {
        format!(
            "[0:a]asplit=2[v1][v2];[1:a]volume={MUSIC_GAIN}[m];[m][v2]sidechaincompress=threshold=0.02:ratio=10:attack=20:release=500[d];[v1][d]amix=inputs=2:duration=first:normalize=0[mix];[mix]{norm}[a]"
        )
    } else {
        format!("[0:a]{norm}[a]")
    }
}

/// The ffmpeg arguments that join the clips listed in `list`, mix the music bed in (when
/// given) and set the loudness for this pass.
///
/// # Complexity
/// O(1).
pub fn join_args(list: &Path, music: Option<&Path>, pass: &Pass, out: &Path) -> Vec<String> {
    let mut args: Vec<String> = ["-v", "info", "-y", "-f", "concat", "-safe", "0", "-i"]
        .map(String::from)
        .to_vec();
    args.push(list.display().to_string());
    if let Some(m) = music {
        args.extend(["-i".into(), m.display().to_string()]);
    }
    args.extend([
        "-filter_complex".into(),
        join_filter(music.is_some(), pass),
        "-map".into(),
        "0:v".into(),
        "-map".into(),
        "[a]".into(),
    ]);
    args.extend(["-shortest".into()]);
    if *pass == Pass::Measure {
        args.extend(["-f", "null", "-"].map(String::from));
    } else {
        args.extend(
            [
                "-c:v",
                "copy",
                "-c:a",
                "aac",
                "-b:a",
                "192k",
                "-movflags",
                "+faststart",
            ]
            .map(String::from),
        );
        args.push(out.display().to_string());
    }
    args
}

/// Runs ffmpeg with `args` and returns what it printed on stderr (loudnorm prints its numbers there).
///
/// # Complexity
/// O(n) in the media; ffmpeg dominates.
pub fn ffmpeg(args: &[String]) -> Result<String, String> {
    let out = Command::new("ffmpeg")
        .args(args)
        .output()
        .map_err(|e| format!("ffmpeg: {e}"))?;
    let text = String::from_utf8_lossy(&out.stderr).into_owned();
    if out.status.success() {
        Ok(text)
    } else {
        Err(format!(
            "ffmpeg failed: {}",
            text.lines().rev().take(3).collect::<Vec<_>>().join(" | ")
        ))
    }
}

/// What a runner returns: ffmpeg's stderr.
pub type Runner<'a> = dyn FnMut(&[String]) -> Result<String, String> + 'a;

/// Builds `out/film.mp4` from `out/frames/<id>/f_%04d.png` and the resolved spec. `only`
/// limits it to some shots. `run` executes ffmpeg.
///
/// # Complexity
/// O(S * b) for S shots and b beats each, plus ffmpeg.
pub fn assemble(
    spec: &Value,
    out: &Path,
    only: &[String],
    run: &mut Runner,
) -> Result<String, String> {
    let parts = out.join("parts");
    fs::create_dir_all(&parts).map_err(|e| e.to_string())?;
    // A grade kept by `film grade` is applied to every shot.
    let grade = fs::read_to_string(out.join("grade.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .map_or_else(String::new, |v| {
            crate::grade::filter(&crate::grade::clean_grade(&v))
        });
    let fps = spec["fps"].as_u64().unwrap_or(20) as u32;
    let usual_title: Vec<String> = text_lines(&spec["title"]);
    let mut list = String::new();
    let mut total = 0.0;
    for shot in spec["shots"].as_array().ok_or("the spec has no shots")? {
        let id = shot["id"].as_str().ok_or("a shot has no id")?;
        if !only.is_empty() && !only.iter().any(|o| o == id) {
            continue;
        }
        let secs = shot["seconds"]
            .as_f64()
            .ok_or_else(|| format!("shot {id} has no length: narrate first"))?;
        let bt = beats::split_beats(shot["narration"].as_str().unwrap_or(""), beats::MAX_WORDS);
        let title = if shot["title"].is_array() {
            text_lines(&shot["title"])
        } else {
            usual_title.clone()
        };
        let mut images = Vec::new();
        let title_png = parts.join(format!("{id}_title.png"));
        let credit = spec.get("credit").and_then(Value::as_str).unwrap_or("");
        let tag = shot.get("tag").and_then(Value::as_str).unwrap_or("");
        let titled = overlay::with_tag(
            &overlay::with_credit(&overlay::title_svg(&title), credit),
            tag,
        );
        fs::write(&title_png, overlay::png(&titled)?).map_err(|e| e.to_string())?;
        images.push(title_png.display().to_string());
        for (k, beat) in bt.iter().enumerate() {
            let p = parts.join(format!("{id}_{}.png", k + 2));
            fs::write(&p, overlay::png(&overlay::subtitle_svg(beat))?)
                .map_err(|e| e.to_string())?;
            images.push(p.display().to_string());
        }
        let clip = parts.join(format!("{id}.mp4"));
        run(&shot_args(
            &out.join("frames").join(id),
            &images,
            shot["_audio"].as_str(),
            &bt,
            secs,
            (fps, &grade),
            &clip,
        ))?;
        total += secs;
        list.push_str(&format!("file '{}'\n", clip.display()));
    }
    let list_file = parts.join("list.txt");
    fs::write(&list_file, list).map_err(|e| e.to_string())?;
    let film = out.join("film.mp4");
    let music = if spec["music"] == false {
        None
    } else {
        let file = parts.join("music.wav");
        fs::write(
            &file,
            crate::music::wav(&crate::music::ambient(total + 2.0)),
        )
        .map_err(|e| e.to_string())?;
        Some(file)
    };
    let measured = parse_loudnorm(&run(&join_args(
        &list_file,
        music.as_deref(),
        &Pass::Measure,
        &film,
    ))?);
    let pass = measured.map_or(Pass::Single, Pass::Final);
    run(&join_args(&list_file, music.as_deref(), &pass, &film))?;
    Ok(film.display().to_string())
}

/// The strings of a JSON array.
///
/// # Complexity
/// O(n) in the array.
fn text_lines(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn beat_slots_follow_length_and_fit_inside_the_shot() {
        let bt = vec!["aaaa".to_owned(), "bb".to_owned()];
        let slots = beat_times(&bt, 6.1);
        assert!(slots[0].0.abs() < 1e-9);
        assert!((slots[0].1 - 4.0).abs() < 1e-9);
        assert!((slots[1].1 - 6.0).abs() < 1e-9);
        assert!((slots[0].1 - slots[1].0).abs() < 1e-9);
    }

    #[test]
    fn a_grade_is_on_the_picture_before_the_title_is_laid_over_it() {
        let (graph, _) = filter_graph(&[], 3.0, false, "eq=contrast=1.100");
        assert!(
            graph.starts_with("[0:v]eq=contrast=1.100,scale=out_color_matrix=bt709:out_range=tv,format=yuv420p[a0];[a0][1:v]overlay"),
            "{graph}"
        );
        assert!(
            filter_graph(&[], 3.0, false, "")
                .0
                .starts_with("[0:v]scale=out_color_matrix=bt709:out_range=tv,format=yuv420p")
        );
    }

    #[test]
    fn the_graph_shows_each_subtitle_only_in_its_slot_and_the_voice_last() {
        let bt = vec!["satu".to_owned(), "dua".to_owned()];
        let (graph, last) = filter_graph(&bt, 5.0, true, "");
        assert_eq!(last, "v3");
        assert!(graph.contains("[v1][2:v]overlay=enable='between(t,0.00,"));
        assert!(graph.contains("[4:a]apad,atrim=duration=5[aud]"));
        assert!(filter_graph(&bt, 5.0, false, "").0.contains("anullsrc"));
    }

    #[test]
    fn the_join_ducks_the_music_under_the_voice_and_sets_loudness() {
        let with = join_filter(true, &Pass::Single);
        assert!(with.contains("sidechaincompress") && with.contains("loudnorm=I=-14"));
        assert!(!join_filter(false, &Pass::Single).contains("sidechaincompress"));
        let measured = Measured {
            input_i: "-20.1".into(),
            input_tp: "-3.0".into(),
            input_lra: "5.0".into(),
            input_thresh: "-30.0".into(),
            target_offset: "0.2".into(),
        };
        let last = join_filter(true, &Pass::Final(measured));
        assert!(last.contains("measured_I=-20.1") && last.contains("linear=true"));
        let args = join_args(Path::new("l.txt"), None, &Pass::Measure, Path::new("f.mp4"));
        assert!(args.ends_with(&["-f".to_owned(), "null".to_owned(), "-".to_owned()]));
    }

    #[test]
    fn loudnorm_numbers_are_read_from_the_end_of_the_log() {
        let log = "frame= 1\n{\n\"input_i\" : \"-21.30\",\n\"input_tp\" : \"-4.10\",\n\"input_lra\" : \"7.20\",\n\"input_thresh\" : \"-31.80\",\n\"target_offset\" : \"0.10\"\n}\n";
        let m = parse_loudnorm(log).unwrap();
        assert_eq!(
            (m.input_i.as_str(), m.target_offset.as_str()),
            ("-21.30", "0.10")
        );
        assert_eq!(parse_loudnorm("no numbers here"), None);
    }

    #[test]
    fn assembling_runs_one_clip_per_shot_then_the_join_and_needs_narration_first() {
        let out = std::env::temp_dir().join(format!("sanggar-film-asm-{}", std::process::id()));
        let _ = fs::remove_dir_all(&out);
        let spec = json!({"title": ["A", "B", "C"], "shots": [
            {"id": "s1", "narration": "Halo dunia.", "seconds": 4.0},
            {"id": "s2", "narration": "", "seconds": 3.0}]});
        let mut runs = Vec::new();
        let film = assemble(&spec, &out, &[], &mut |a| {
            runs.push(a.to_vec());
            Ok(String::new())
        })
        .unwrap();
        assert_eq!(
            runs.len(),
            4,
            "two clips, a loudness measurement and the final join"
        );
        assert!(out.join("parts/music.wav").exists());
        assert!(film.ends_with("film.mp4"));
        assert!(out.join("parts/s1_title.png").exists() && out.join("parts/s1_2.png").exists());
        let only = assemble(&spec, &out, &["s2".to_owned()], &mut |_| Ok(String::new())).unwrap();
        assert!(only.ends_with("film.mp4"));
        let unready = json!({"shots": [{"id": "x", "narration": "a"}]});
        assert!(assemble(&unready, &out, &[], &mut |_| Ok(String::new())).is_err());
        fs::remove_dir_all(&out).unwrap();
    }
}
