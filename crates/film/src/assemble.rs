//! The final cut: per shot the frames, the title bar, the timed subtitles and the voice go
//! through ffmpeg, then all shots are joined and the loudness is set.

use std::fs;
use std::path::Path;
use std::process::Command;

use serde_json::Value;

use crate::{beats, overlay};

/// Loudness target and a limiter that keeps the peak under -1 dBFS.
const LOUDNESS: &str = "loudnorm=I=-14:TP=-1.5:LRA=11,alimiter=limit=0.7:level=false";

/// When each beat shows: `(start, end)` seconds, in proportion to its length, inside the
/// shot's `secs` with 0.3 s of lead-in and 0.3 s of tail.
///
/// # Complexity
/// O(b) for b beats.
pub fn beat_times(beats: &[String], secs: f64) -> Vec<(f64, f64)> {
    let total = beats
        .iter()
        .map(|b| b.chars().count())
        .sum::<usize>()
        .max(1) as f64;
    let span = (secs - 0.6).max(0.5);
    let mut at = 0.3;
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
/// its time slot, and the voice delayed 0.3 s and padded to the shot. Returns the graph and the
/// label of the finished video.
///
/// # Complexity
/// O(b) for b beats.
pub fn filter_graph(beats: &[String], secs: f64, has_audio: bool) -> (String, String) {
    let mut graph = String::from("[0:v]format=yuv420p[a0];[a0][1:v]overlay[v1]");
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
        graph.push_str(&format!(
            ";[{audio_idx}:a]adelay=300|300,apad,atrim=duration={secs}[aud]"
        ));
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
    fps: u32,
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
    let (graph, last) = filter_graph(beats, secs, audio.is_some());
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
            "-c:v", "libx264", "-crf", "20", "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "160k",
        ]
        .map(String::from),
    );
    args.push(out.display().to_string());
    args
}

/// The ffmpeg arguments that join the clips listed in `list` and set the loudness.
///
/// # Complexity
/// O(1).
pub fn join_args(list: &Path, out: &Path) -> Vec<String> {
    let mut args: Vec<String> = ["-v", "error", "-y", "-f", "concat", "-safe", "0", "-i"]
        .map(String::from)
        .to_vec();
    args.push(list.display().to_string());
    args.extend(
        [
            "-af", LOUDNESS, "-c:v", "libx264", "-crf", "20", "-c:a", "aac",
        ]
        .map(String::from),
    );
    args.push(out.display().to_string());
    args
}

/// Runs ffmpeg with `args`.
///
/// # Complexity
/// O(n) in the media; ffmpeg dominates.
pub fn ffmpeg(args: &[String]) -> Result<(), String> {
    let status = Command::new("ffmpeg")
        .args(args)
        .status()
        .map_err(|e| format!("ffmpeg: {e}"))?;
    status
        .success()
        .then_some(())
        .ok_or_else(|| "ffmpeg failed".to_owned())
}

/// Builds `out/film.mp4` from `out/frames/<id>/f_%04d.png` and the resolved spec. `only`
/// limits it to some shots. `run` executes ffmpeg.
///
/// # Complexity
/// O(S * b) for S shots and b beats each, plus ffmpeg.
pub fn assemble(
    spec: &Value,
    out: &Path,
    only: &[String],
    run: &mut dyn FnMut(&[String]) -> Result<(), String>,
) -> Result<String, String> {
    let parts = out.join("parts");
    fs::create_dir_all(&parts).map_err(|e| e.to_string())?;
    let fps = spec["fps"].as_u64().unwrap_or(20) as u32;
    let usual_title: Vec<String> = text_lines(&spec["title"]);
    let mut list = String::new();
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
        fs::write(&title_png, overlay::png(&overlay::title_svg(&title))?)
            .map_err(|e| e.to_string())?;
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
            fps,
            &clip,
        ))?;
        list.push_str(&format!("file '{}'\n", clip.display()));
    }
    let list_file = parts.join("list.txt");
    fs::write(&list_file, list).map_err(|e| e.to_string())?;
    let film = out.join("film.mp4");
    run(&join_args(&list_file, &film))?;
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
        let slots = beat_times(&bt, 6.6);
        assert!((slots[0].0 - 0.3).abs() < 1e-9);
        assert!((slots[0].1 - 4.3).abs() < 1e-9);
        assert!((slots[1].1 - 6.3).abs() < 1e-9);
        assert!((slots[0].1 - slots[1].0).abs() < 1e-9);
    }

    #[test]
    fn the_graph_shows_each_subtitle_only_in_its_slot_and_the_voice_last() {
        let bt = vec!["satu".to_owned(), "dua".to_owned()];
        let (graph, last) = filter_graph(&bt, 5.0, true);
        assert_eq!(last, "v3");
        assert!(graph.contains("[v1][2:v]overlay=enable='between(t,0.30,"));
        assert!(graph.contains("[4:a]adelay=300|300,apad,atrim=duration=5[aud]"));
        assert!(filter_graph(&bt, 5.0, false).0.contains("anullsrc"));
    }

    #[test]
    fn the_join_sets_loudness_and_a_peak_limit() {
        let args = join_args(Path::new("l.txt"), Path::new("f.mp4"));
        assert!(
            args.iter()
                .any(|a| a.contains("loudnorm=I=-14") && a.contains("alimiter=limit=0.7"))
        );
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
            Ok(())
        })
        .unwrap();
        assert_eq!(runs.len(), 3);
        assert!(film.ends_with("film.mp4"));
        assert!(out.join("parts/s1_title.png").exists() && out.join("parts/s1_2.png").exists());
        let only = assemble(&spec, &out, &["s2".to_owned()], &mut |_| Ok(())).unwrap();
        assert!(only.ends_with("film.mp4"));
        let unready = json!({"shots": [{"id": "x", "narration": "a"}]});
        assert!(assemble(&unready, &out, &[], &mut |_| Ok(())).is_err());
        fs::remove_dir_all(&out).unwrap();
    }
}
