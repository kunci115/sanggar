//! The programs an ad needs beside the engine: a cutter for photos and `ffmpeg` for video.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use sanggar_ad::raster::Picture;

use crate::room::Room;
use serde_json::{Value, json};

/// Where encoded frames go.
pub trait Encoder {
    /// Adds one RGBA frame.
    ///
    /// # Complexity
    /// O(p) pixels.
    fn frame(&mut self, rgba: &[u8]) -> Result<(), String>;
    /// Finishes the file.
    ///
    /// # Complexity
    /// O(1) calls; the encoder flushes what it holds.
    fn finish(self: Box<Self>) -> Result<(), String>;
}

/// The outside programs, behind a trait so that ads can be tested without them.
pub trait Tools: Send + Sync {
    /// Cuts the product out of `photo` into the PNG `out`.
    ///
    /// # Complexity
    /// O(p) pixels of the photo.
    fn cut(&self, photo: &Path, out: &Path) -> Result<(), String>;
    /// The frames of a video, each scaled to cover `size`.
    ///
    /// # Complexity
    /// O(f p) for f frames of p pixels.
    fn clip(&self, video: &Path, size: (u32, u32)) -> Result<Vec<Picture>, String>;
    /// Starts an MP4 at `out` with the sound of `sound`.
    ///
    /// # Complexity
    /// O(1) to start.
    fn encoder(
        &self,
        size: (u32, u32),
        fps: u32,
        sound: &Path,
        out: &Path,
    ) -> Result<Box<dyn Encoder>, String>;
    /// Writes `source` as an MP4 at `out` whose shorter side is `short` pixels.
    ///
    /// # Complexity
    /// O(f p) for f frames of p pixels.
    fn resize(&self, source: &Path, short: u32, smooth: bool, out: &Path) -> Result<(), String>;
    /// Whether things can be made into 3D meshes here: the shape program and its model are
    /// installed.
    ///
    /// # Complexity
    /// O(f) in the files of the model.
    fn can_shape(&self) -> bool {
        false
    }
    /// Makes a 3D mesh (a PLY file at `out`) of the one thing standing alone on a plain
    /// background in `picture`. Fails when the shape program is not installed.
    ///
    /// # Complexity
    /// O(1) in the picture: the model works on a fixed grid.
    fn shape(&self, _picture: &Path, _out: &Path) -> Result<(), String> {
        Err("making shapes is not available here".to_owned())
    }
    /// Speaks `text` the way `manner` describes, over `music`, into the sound file `out`.
    ///
    /// A text whose every line is `@seconds words` is spoken line by line, each starting at its
    /// second; when each line ends is written beside `out`, in the file `out.times`.
    ///
    /// # Complexity
    /// O(n) in the length of the speech.
    fn narrate(&self, text: &str, manner: &str, music: &Path, out: &Path) -> Result<(), String>;
    /// Who reads the narration, in words that change when the choice does; empty for the voice
    /// of this machine. A sound made by one narrator is not kept for a film that asks for
    /// another.
    ///
    /// # Complexity
    /// O(1).
    fn narrator_tag(&self) -> String {
        String::new()
    }
    /// Makes `out` a clip of exactly the usual length: from a still picture (nothing moves)
    /// or from the start of a longer clip. Studios that cannot do it say so.
    ///
    /// # Complexity
    /// O(f p) for f frames of p pixels.
    fn fit_clip(&self, _source: &Path, _still: bool, _out: &Path) -> Result<(), String> {
        Err("this studio cannot cut clips".to_owned())
    }
    /// Joins `clips` into the MP4 `out`, each fading into the next, over `sound`.
    ///
    /// # Complexity
    /// O(f p) for f frames of p pixels.
    fn join(&self, clips: &[PathBuf], sound: &Path, out: &Path) -> Result<(), String>;
    /// Burns captions into `video`, writing `out`: each is words, and the seconds it shows
    /// from and until. Fails when captions cannot be drawn here.
    ///
    /// # Complexity
    /// O(f p) for f frames of p pixels, and c captions.
    fn caption(
        &self,
        _video: &Path,
        _cards: &[(String, f64, f64)],
        _out: &Path,
    ) -> Result<(), String> {
        Err("no captions here".to_owned())
    }
    /// Lays a short whoosh over the film's sound at each of the seconds in `cuts`, writing `out`.
    ///
    /// # Complexity
    /// O(f p) for f frames of p pixels, and c cuts.
    fn whoosh(&self, _film: &Path, _cuts: &[f64], _out: &Path) -> Result<(), String> {
        Err("no sound effects here".to_owned())
    }
    /// Sets `words` as an animated end card after `film`, writing `out`. Fails when Chrome or Node
    /// is missing.
    ///
    /// # Complexity
    /// O(f p) for f frames of p pixels.
    fn end_card(&self, _film: &Path, _words: &str, _out: &Path) -> Result<(), String> {
        Err("no end card here".to_owned())
    }
    /// What `ffmpeg` says when it watches `video` for dead stretches, cuts and loudness.
    ///
    /// # Complexity
    /// O(f p) for f frames of p pixels.
    fn inspect(&self, _video: &Path) -> Result<String, String> {
        Err("no film check here".to_owned())
    }
    /// Draws a contact sheet of about twelve moments of `video` into the PNG `out`.
    ///
    /// # Complexity
    /// O(f p) for f frames of p pixels.
    fn sheet(&self, _video: &Path, _seconds: f64, _out: &Path) -> Result<(), String> {
        Err("no contact sheet here".to_owned())
    }
    /// Speaks `lines` one after another into `out`; when each starts and ends in it.
    ///
    /// # Complexity
    /// O(n) in the length of the speech.
    fn speak_lines(
        &self,
        _lines: &[String],
        _manner: &str,
        _out: &Path,
    ) -> Result<Vec<(f64, f64)>, String> {
        Err("no voice here".to_owned())
    }
    /// Renders the 3D frames `job` asks for into `folder`, handing each to `frame` as it
    /// is ready. `frame` takes the file away once it has used it.
    ///
    /// # Complexity
    /// O(f p) for f frames of p pixels.
    fn stage(
        &self,
        _job: &str,
        _folder: &Path,
        _frame: &mut dyn FnMut(&Path) -> Result<(), String>,
    ) -> Result<(), String> {
        Err("no 3D here".to_owned())
    }
    /// Asks a language model on this machine, told `skill`, about `topic`; its answer is
    /// JSON of the shape `schema`.
    ///
    /// # Complexity
    /// O(n) in the sizes of request and answer; the model dominates.
    fn write(&self, _skill: &str, _topic: &str, _schema: &Value) -> Result<String, String> {
        Err("no writer here".to_owned())
    }
    /// Whether the agent is a capable one on the internet, worth the long way of planning,
    /// drafting and reviewing; a small local model gets the short way.
    ///
    /// # Complexity
    /// O(1).
    fn deep(&self) -> bool {
        false
    }

    /// Runs a model's Blender script and writes the object it makes as a coloured PLY.
    ///
    /// # Complexity
    /// O(1) in the script: it is bounded in size and time.
    fn sculpt(&self, _script: &str, _out: &Path) -> Result<(), String> {
        Err("no 3D program here".to_owned())
    }

    /// Makes a coloured PLY at `out` from a folder of photographs taken around one object.
    ///
    /// # Complexity
    /// O(p) in the photographs.
    fn scan(&self, _photos: &Path, _out: &Path) -> Result<(), String> {
        Err("no photogrammetry here".to_owned())
    }

    /// Makes a light textured PLY at `out` (with its pictures beside it) from one picture of an
    /// object on a plain background.
    ///
    /// # Complexity
    /// O(w·h + n log n): the model dominates.
    fn photo(&self, _picture: &Path, _out: &Path) -> Result<(), String> {
        Err("no picture-to-3D model here".to_owned())
    }

    /// Writes about `count` sharp, evenly spaced pictures of `video` into `folder`. How many.
    ///
    /// # Complexity
    /// O(f) in the frames of the video.
    fn frames(&self, _video: &Path, _folder: &Path, _count: usize) -> Result<usize, String> {
        Err("no video program here".to_owned())
    }

    /// Fits the meshes of `manifest` (see `assemble_with`) together into one PLY at `out`.
    ///
    /// # Complexity
    /// O(v) in the vertices.
    fn assemble(&self, _manifest: &Path, _out: &Path) -> Result<(), String> {
        Err("no shape program here".to_owned())
    }

    /// Four pictures of a mesh in `folder`, for judging it. Without a 3D program, none.
    ///
    /// # Complexity
    /// O(1) in the mesh.
    fn views(&self, _mesh: &Path, _folder: &Path) -> Result<Vec<PathBuf>, String> {
        Err("no views here".to_owned())
    }

    /// Asks an agent that can see: `topic` and the `pictures`, answered as JSON by `schema`.
    ///
    /// # Complexity
    /// O(p) in the size of the pictures; the model dominates.
    fn look(
        &self,
        _skill: &str,
        _topic: &str,
        _pictures: &[PathBuf],
        _schema: &Value,
    ) -> Result<String, String> {
        Err("no agent that can see here".to_owned())
    }
    /// Lays `voice` over `music` into `out`, the voice starting [`VOICE_DELAY`] seconds in.
    ///
    /// # Complexity
    /// O(n) in the length of the sound.
    fn mix(&self, _music: &Path, _voice: &Path, _out: &Path) -> Result<(), String> {
        Err("no mixer here".to_owned())
    }
}

/// How far into a mix the voice starts, in seconds.
pub const VOICE_DELAY: f64 = 0.5;

/// Whether a 3D job asks for a single frame.
///
/// # Complexity
/// O(n) in the length of the job.
fn one_picture(job: &str) -> bool {
    serde_json::from_str::<Value>(job)
        .ok()
        .and_then(|j| Some(j.get("frames")?.as_array()?.len() <= 1))
        .unwrap_or(false)
}

/// Where Ollama listens.
pub(crate) const OLLAMA: &str = "http://127.0.0.1:11434";

/// The model that writes: the largest installed one that still leaves the machine room,
/// passing over those that only turn text into numbers.
///
/// # Complexity
/// O(m) for m installed models.
pub fn writer_model(listed: &str) -> Option<String> {
    let listed: Value = serde_json::from_str(listed).ok()?;
    listed
        .get("models")?
        .as_array()?
        .iter()
        .filter_map(|m| Some((m.get("name")?.as_str()?, m.get("size")?.as_u64()?)))
        .filter(|(name, size)| {
            !name.contains("embed") && !name.contains("bge") && *size <= 12_000_000_000
        })
        .max_by_key(|(_, size)| *size)
        .map(|(name, _)| name.to_owned())
}

/// Gives `frame` the file of every "FRAME <path>" line; the last other line said.
///
/// # Complexity
/// O(n) in the output, plus what `frame` costs.
fn hand_on(
    output: impl BufRead,
    frame: &mut dyn FnMut(&Path) -> Result<(), String>,
) -> Result<String, String> {
    let mut said = String::new();
    for line in output.split(b'\n') {
        let line = line.map_err(|e| e.to_string())?;
        let line = String::from_utf8_lossy(&line);
        match line.strip_prefix("FRAME ") {
            Some(path) => frame(Path::new(path.trim_end()))?,
            None if line.trim().is_empty() => {}
            None => said = line.chars().take(300).collect(),
        }
    }
    Ok(said)
}

/// What the voice program heard of each line: the "second:share" pairs after its times.
///
/// # Complexity
/// O(n) in the length of the text.
pub fn read_marks(text: &str) -> Vec<Vec<(f64, f64)>> {
    let mark = |pair: &str| {
        let (second, share) = pair.split_once(':')?;
        let (second, share): (f64, f64) = (second.parse().ok()?, share.parse().ok()?);
        ((0.0..3600.0).contains(&second) && (0.0..=1.0).contains(&share)).then_some((second, share))
    };
    text.lines()
        .map(|line| line.split_whitespace().skip(2).filter_map(mark).collect())
        .collect()
}

/// The "start end" lines the voice program writes beside its sound.
///
/// # Complexity
/// O(n) in the length of the text.
pub fn read_times(text: &str) -> Option<Vec<(f64, f64)>> {
    let times: Option<Vec<(f64, f64)>> = text
        .lines()
        .map(|line| {
            let mut fields = line.split_whitespace();
            let (start, end) = (fields.next()?, fields.next()?);
            let (start, end) = (start.parse().ok()?, end.parse().ok()?);
            (0.0 <= start && start < end && end < 3600.0).then_some((start, end))
        })
        .collect();
    times.filter(|times| !times.is_empty())
}

/// The emotion tag a spoken style is acted with when ElevenLabs reads it.
///
/// # Complexity
/// O(n) in the length of the description.
pub fn feeling_of(manner: &str) -> &'static str {
    let manner = manner.to_lowercase();
    if manner.contains("energetic") {
        "[excited]"
    } else if manner.contains("serious") {
        "[serious]"
    } else {
        ""
    }
}

/// How many samples of `rate` a line of text takes to read: 0.35 s a word, at least a second.
///
/// # Complexity
/// O(n) in the length of the line.
pub fn reading_samples(line: &str, rate: u32) -> usize {
    let seconds = (line.split_whitespace().count() as f64 * 0.35).max(1.0);
    (seconds * f64::from(rate)) as usize
}

/// Lines of speech laid one after another with `gap` seconds between them: the whole sound
/// and when each line starts and ends.
///
/// # Complexity
/// O(n) samples.
pub fn join_spoken(rate: u32, lines: &[Vec<i16>], gap: f64) -> (Vec<i16>, Vec<(f64, f64)>) {
    let silence = vec![0i16; (gap * f64::from(rate)) as usize];
    let (mut sound, mut times) = (Vec::new(), Vec::new());
    for line in lines {
        let start = sound.len() as f64 / f64::from(rate);
        sound.extend_from_slice(line);
        times.push((start, sound.len() as f64 / f64::from(rate)));
        sound.extend_from_slice(&silence);
    }
    (sound, times)
}

/// The quiet kept between two spoken lines, in seconds.
const BREATH: f64 = 0.08;

/// The most a line is sped up to fit its scene; faster than this it stops sounding like a
/// person.
const FASTEST: f64 = 1.3;

/// The sample rate the lines of a voice-over are put together at.
const SPEECH_RATE: u32 = 24_000;

/// The second and the words of every line of `script`, when each line is `@seconds words` as
/// the voice program of this machine reads it; `None` for any other text.
///
/// # Complexity
/// O(n) in the length of the script.
pub fn timed_lines(script: &str) -> Option<Vec<(f64, &str)>> {
    let lines: Vec<(f64, &str)> = script
        .lines()
        .map(|line| {
            let (second, words) = line.strip_prefix('@')?.split_once(' ')?;
            let plain =
                !second.is_empty() && second.chars().all(|c| c.is_ascii_digit() || c == '.');
            let words = words.trim();
            (plain && !words.is_empty()).then_some((second.parse().ok()?, words))
        })
        .collect::<Option<_>>()?;
    (!lines.is_empty()).then_some(lines)
}

/// Where in the sound that is laid under a film a line wanted at `at` seconds of the film
/// starts: the mix holds the voice back, so it comes that much earlier, but not before the start.
///
/// # Complexity
/// O(1).
pub fn voice_start(at: f64) -> f64 {
    (at - VOICE_DELAY).max(0.0)
}

/// The seconds a line starting at `wanted` has to be said in before `until`, when the line
/// before it leaves the sound free only from `free`.
///
/// # Complexity
/// O(1).
pub fn room_to_speak(wanted: f64, free: f64, until: f64) -> f64 {
    until - wanted.max(free) - BREATH
}

/// Lines of speech laid each at its own second, as the voice program of this machine lays
/// them: a line that comes while the one before is still being said waits for it and for
/// `breath` seconds of quiet. The whole sound and when each line starts and ends.
///
/// # Complexity
/// O(n) samples.
pub fn place_spoken(
    rate: u32,
    lines: &[(f64, Vec<i16>)],
    breath: f64,
) -> (Vec<i16>, Vec<(f64, f64)>) {
    let rate = f64::from(rate);
    let (mut sound, mut times) = (Vec::new(), Vec::new());
    let mut free = 0;
    for (at, line) in lines {
        let start = ((at * rate) as usize).max(free);
        sound.resize(start, 0);
        sound.extend_from_slice(line);
        times.push((start as f64 / rate, sound.len() as f64 / rate));
        free = sound.len() + (breath * rate) as usize;
    }
    (sound, times)
}

/// `sound` without the quiet at either end, but for a breath of 40 ms: what a voice service
/// puts around every line it says.
///
/// # Complexity
/// O(n) samples.
pub fn trimmed(sound: &[i16], rate: u32) -> &[i16] {
    const QUIET: u16 = 300;
    let loud = |sample: &i16| sample.unsigned_abs() > QUIET;
    let Some(first) = sound.iter().position(loud) else {
        return &[];
    };
    let last = sound.iter().rposition(loud).unwrap_or(first);
    let breath = (0.04 * f64::from(rate)) as usize;
    sound
        .get(first.saturating_sub(breath)..(last + 1 + breath).min(sound.len()))
        .unwrap_or_default()
}

/// How much faster than it was said a line of `seconds` must be played to fit in `room`
/// seconds: not at all when it fits, and never more than people can follow.
///
/// # Complexity
/// O(1).
pub fn speed_to_fit(seconds: f64, room: f64) -> f64 {
    if seconds <= room || room <= 0.0 {
        1.0
    } else {
        (seconds / room).min(FASTEST)
    }
}

/// How long a WAV file made by `sanggar_media::wav::mono` plays, from its header and its size.
///
/// # Complexity
/// O(1).
pub fn wav_seconds(file: &Path) -> Option<f64> {
    let size = std::fs::metadata(file).ok()?.len();
    let mut header = [0u8; 44];
    std::io::Read::read_exact(&mut std::fs::File::open(file).ok()?, &mut header).ok()?;
    let bytes_a_second = u32::from_le_bytes(header[28..32].try_into().ok()?);
    (bytes_a_second > 0).then(|| size.saturating_sub(44) as f64 / f64::from(bytes_a_second))
}

/// The arguments that make `ffmpeg` cut `source` to a clip of the usual length at 24 frames a
/// second without sound: a still picture is shown for that long, a longer clip keeps its start.
///
/// # Complexity
/// O(1).
pub fn fit_args(source: &Path, still: bool, out: &Path) -> Vec<String> {
    let mut args: Vec<String> = ["-v", "error", "-y"].map(str::to_owned).to_vec();
    if still {
        args.extend(["-loop", "1"].map(str::to_owned));
    }
    args.extend([
        "-i".to_owned(),
        source.display().to_string(),
        "-t".to_owned(),
        format!("{CLIP_SECONDS:.4}"),
        "-vf".to_owned(),
        "fps=24,scale=trunc(iw/2)*2:trunc(ih/2)*2,setsar=1,format=yuv420p".to_owned(),
        "-an".to_owned(),
        "-f".to_owned(),
        "mp4".to_owned(),
        out.display().to_string(),
    ]);
    args
}

/// The arguments that make `ffmpeg` join clips over a sound.
///
/// # Complexity
/// O(c) for c clips.
pub fn join_args(clips: &[PathBuf], sound: &Path, out: &Path) -> Vec<String> {
    let mut args: Vec<String> = ["-v", "error", "-y"].map(str::to_owned).to_vec();
    for input in clips.iter().map(PathBuf::as_path).chain([sound]) {
        args.push("-i".to_owned());
        args.push(input.display().to_string());
    }
    // Every clip is brought to the first one's size and pace before they are laid together.
    let mut graph: Vec<String> = (0..clips.len())
        .map(|i| format!("[{i}:v]fps=24,setsar=1,format=yuv420p,setpts=PTS-STARTPTS[c{i}]"))
        .collect();
    let mut last = "c0".to_owned();
    for i in 1..clips.len() {
        let offset = i as f64 * (CLIP_SECONDS - FADE);
        graph.push(format!(
            "[{last}][c{i}]xfade=transition=fade:duration={FADE}:offset={offset:.4}[x{i}]"
        ));
        last = format!("x{i}");
    }
    args.extend(["-filter_complex".to_owned(), graph.join(";")]);
    args.extend(["-map".to_owned(), format!("[{last}]")]);
    args.extend(["-map".to_owned(), format!("{}:a", clips.len())]);
    let rest = "-c:v libx264 -crf 18 -preset medium -pix_fmt yuv420p \
                -af loudnorm=I=-15:TP=-1.5 -ar 44100 -c:a aac -b:a 160k \
                -movflags +faststart -shortest -f mp4";
    args.extend(rest.split_whitespace().map(str::to_owned));
    args.push(out.display().to_string());
    args
}

/// The arguments that make `ffmpeg` lay caption pictures over a video, each for its seconds.
/// `pictures` are transparent PNGs as large as the video.
///
/// # Complexity
/// O(c) for c captions in the arguments; the video itself is O(f p).
pub fn caption_args(video: &Path, pictures: &[(PathBuf, f64, f64)], out: &Path) -> Vec<String> {
    let mut args: Vec<String> = ["-v", "error", "-y", "-i"].map(str::to_owned).to_vec();
    args.push(video.display().to_string());
    for (picture, ..) in pictures {
        args.push("-i".to_owned());
        args.push(picture.display().to_string());
    }
    let mut last = "0:v".to_owned();
    let mut graph = Vec::new();
    for (i, (_, from, until)) in pictures.iter().enumerate() {
        graph.push(format!(
            "[{last}][{n}:v]overlay=0:0:enable='between(t,{from:.3},{until:.3})'[o{n}]",
            n = i + 1
        ));
        last = format!("o{}", i + 1);
    }
    args.extend(["-filter_complex".to_owned(), graph.join(";")]);
    args.extend([
        "-map".to_owned(),
        format!("[{last}]"),
        "-map".to_owned(),
        "0:a?".to_owned(),
    ]);
    let rest = "-c:v libx264 -crf 18 -preset medium -pix_fmt yuv420p -c:a copy \
                -movflags +faststart -f mp4";
    args.extend(rest.split_whitespace().map(str::to_owned));
    args.push(out.display().to_string());
    args
}

/// The width and height of the first video stream in what `ffmpeg -i` printed.
///
/// # Complexity
/// O(n) in the length of the text.
pub fn frame_size(report: &str) -> Option<(u32, u32)> {
    let line = report.lines().find(|l| l.contains("Video:"))?;
    line.split([',', ' ']).find_map(|word| {
        let (w, h) = word.split_once('x')?;
        let (w, h) = (w.parse::<u32>().ok()?, h.parse::<u32>().ok()?);
        (w >= 16 && h >= 16).then_some((w, h))
    })
}

/// How early a whoosh starts before its cut, so the sweep lands on the cut.
pub const WHOOSH_LEAD: f64 = 0.12;

/// The arguments that make `ffmpeg` lay a filtered-noise whoosh over the film's sound at each cut.
/// The picture is copied, not drawn again.
///
/// # Complexity
/// O(c) for c cuts.
pub fn whoosh_args(film: &Path, cuts: &[f64], out: &Path) -> Vec<String> {
    let count = cuts.len();
    let names: String = (0..count).map(|i| format!("[n{i}]")).collect();
    let mut graph = format!("[1:a]asplit={count}{names};");
    let mut mixed = String::from("[0:a]");
    for (i, cut) in cuts.iter().enumerate() {
        let at = ((cut - WHOOSH_LEAD).max(0.0) * 1000.0).round() as u64;
        graph.push_str(&format!(
            "[n{i}]afade=t=in:d=0.1,afade=t=out:st=0.14:d=0.26,highpass=f=500,lowpass=f=7000,\
             volume=1.5,adelay={at}:all=1[w{i}];"
        ));
        mixed.push_str(&format!("[w{i}]"));
    }
    graph.push_str(&format!(
        "{mixed}amix=inputs={}:duration=first:normalize=0,alimiter=limit=0.95[out]",
        count + 1
    ));
    let mut args: Vec<String> = ["-v", "error", "-y", "-i"].map(str::to_owned).to_vec();
    args.push(film.display().to_string());
    args.extend(["-f", "lavfi", "-i", "anoisesrc=d=0.4:c=pink:r=44100:a=0.7"].map(str::to_owned));
    args.extend(["-filter_complex".to_owned(), graph]);
    args.extend(
        [
            "-map", "0:v", "-map", "[out]", "-c:v", "copy", "-c:a", "aac", "-f", "mp4",
        ]
        .map(str::to_owned),
    );
    args.push(out.display().to_string());
    args
}

/// How long an end card shows, in seconds.
pub const CARD_SECONDS: f64 = 2.4;

/// The card page with `words` put in, safe to sit inside a script.
///
/// # Complexity
/// O(n) in the length of the text.
pub fn card_page(template: &str, words: &str) -> String {
    let list: Vec<&str> = words.split_whitespace().collect();
    let json = serde_json::to_string(&list).unwrap_or_else(|_| "[]".to_owned());
    template.replace("__WORDS__", &json.replace('<', "\\u003c"))
}

/// The arguments that make `ffmpeg` turn the frames of a card into a silent-sounding MP4.
///
/// # Complexity
/// O(1).
pub fn card_encode_args(frames: &Path, fps: u32, out: &Path) -> Vec<String> {
    let line = format!(
        "-v error -y -framerate {fps} -i {}/f%04d.png -f lavfi -i anullsrc=r=44100:cl=stereo \
         -shortest -c:v libx264 -pix_fmt yuv420p -c:a aac {}",
        frames.display(),
        out.display()
    );
    line.split_whitespace().map(str::to_owned).collect()
}

/// The arguments that make `ffmpeg` play `card` straight after `film`.
///
/// # Complexity
/// O(1).
pub fn append_args(film: &Path, card: &Path, out: &Path) -> Vec<String> {
    let graph = "[0:v]fps=24,setsar=1,format=yuv420p[a];[1:v]fps=24,setsar=1,format=yuv420p[b];\
                 [0:a]aresample=44100[x];[1:a]aresample=44100[y];\
                 [a][x][b][y]concat=n=2:v=1:a=1[v][o]";
    let mut args: Vec<String> = ["-v", "error", "-y", "-i"].map(str::to_owned).to_vec();
    args.push(film.display().to_string());
    args.push("-i".to_owned());
    args.push(card.display().to_string());
    args.extend(["-filter_complex", graph, "-map", "[v]", "-map", "[o]"].map(str::to_owned));
    args.extend(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac"].map(str::to_owned));
    // The output is named for what it is, not as an MP4, so say what it is.
    args.extend(["-f", "mp4"].map(str::to_owned));
    args.push(out.display().to_string());
    args
}

/// How long a clip from a picture lasts: 49 frames at 24 a second.
pub const CLIP_SECONDS: f64 = 49.0 / 24.0;

/// How long one clip takes to give way to the next.
pub const FADE: f64 = 0.08;

/// The arguments that make `ffmpeg` turn raw frames and a sound into an MP4.
///
/// # Complexity
/// O(1).
pub fn encode_args(size: (u32, u32), fps: u32, sound: &Path, out: &Path) -> Vec<String> {
    let line = format!(
        "-v error -y -f rawvideo -pix_fmt rgba -s {}x{} -r {fps} -i - -i",
        size.0, size.1
    );
    let mut args: Vec<String> = line.split(' ').map(str::to_owned).collect();
    args.push(sound.display().to_string());
    let rest = "-c:v libx264 -crf 18 -preset medium -pix_fmt yuv420p \
                -af loudnorm=I=-15:TP=-1.5 -ar 44100 -c:a aac -b:a 192k \
                -movflags +faststart -shortest -f mp4";
    args.extend(rest.split_whitespace().map(str::to_owned));
    args.push(out.display().to_string());
    args
}

/// The arguments that make `ffmpeg` write a video as an MP4 whose shorter side is `short`.
///
/// # Complexity
/// O(1).
pub fn export_args(source: &Path, short: u32, smooth: bool, out: &Path) -> Vec<String> {
    // The longer side follows the shape, kept even as H.264 requires.
    let scale = format!(
        "scale=w='if(lt(iw,ih),{short},-2)':h='if(lt(iw,ih),-2,{short})':flags=lanczos,\
         unsharp=5:5:0.5"
    );
    let mut args: Vec<String> = ["-v", "error", "-y", "-i"].map(str::to_owned).to_vec();
    args.push(source.display().to_string());
    args.push("-vf".to_owned());
    args.push(if smooth {
        // The frames in between are drawn from the movement of what is in them.
        format!("minterpolate=fps=48:mi_mode=mci:mc_mode=aobmc:me_mode=bidir:vsbmc=1,{scale}")
    } else {
        scale
    });
    let rest = "-c:v libx264 -crf 18 -preset medium -pix_fmt yuv420p -c:a aac \
                -movflags +faststart -f mp4";
    args.extend(rest.split_whitespace().map(str::to_owned));
    args.push(out.display().to_string());
    args
}

/// The arguments that make `ffmpeg` lay a voice over music, the music giving way to it.
///
/// # Complexity
/// O(1).
pub fn mix_args(music: &Path, voice: &Path, out: &Path) -> Vec<String> {
    // The voice starts a little in; while it speaks it also holds the music down.
    let delay = (VOICE_DELAY * 1000.0) as u32;
    let graph = format!(
        "[1:a]aresample=44100,loudnorm=I=-15:TP=-1.5,aresample=44100,adelay={delay}:all=1,\
         apad,asplit[over][key];[0:a]aresample=44100,volume=0.8[music];\
         [music][key]sidechaincompress=threshold=0.02:ratio=10:attack=20:release=400[low];\
         [low][over]amix=inputs=2:duration=first:normalize=0[out]"
    );
    let mut args: Vec<String> = ["-v", "error", "-y", "-i"].map(str::to_owned).to_vec();
    args.push(music.display().to_string());
    args.push("-i".to_owned());
    args.push(voice.display().to_string());
    args.extend(["-filter_complex", &graph, "-map", "[out]"].map(str::to_owned));
    args.push(out.display().to_string());
    args
}

/// The first of `candidates` that is a file.
///
/// # Complexity
/// O(n) candidates.
pub fn first_file(candidates: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    candidates.into_iter().find(|path| path.is_file())
}

/// The programs found on this machine.
#[derive(Debug, Clone, Default)]
pub struct SystemTools {
    /// The photo cutter, `sanggar-vision`.
    pub vision: Option<PathBuf>,
    /// `ffmpeg`.
    pub ffmpeg: Option<PathBuf>,
    /// The speech program, `sanggar-tts`.
    pub voice: Option<PathBuf>,
    /// The 3D program, `sanggar-stage`.
    pub stage: Option<PathBuf>,
    /// The studio's data folder.
    pub home: PathBuf,
    /// The memory shared with the picture engine.
    pub room: Arc<Room>,
}

impl SystemTools {
    /// Looks in the environment, beside this program, in `home/engine` and in the usual
    /// places for `ffmpeg`.
    ///
    /// # Complexity
    /// O(1).
    pub fn find(home: &Path) -> Self {
        let near = |name: &str| {
            let beside = std::env::current_exe()
                .ok()
                .and_then(|exe| exe.parent().map(|dir| dir.join(name)));
            [beside, Some(home.join("engine").join(name))]
        };
        let named = |variable: &str| std::env::var_os(variable).map(PathBuf::from);
        let vision = [named("SANGGAR_VISION")]
            .into_iter()
            .chain(near("sanggar-vision"));
        let usual = ["/opt/homebrew/bin/ffmpeg", "/usr/local/bin/ffmpeg"];
        let ffmpeg = [named("SANGGAR_FFMPEG")]
            .into_iter()
            .chain(near("ffmpeg"))
            .chain(usual.map(|path| Some(PathBuf::from(path))));
        let voice = [named("SANGGAR_TTS")]
            .into_iter()
            .chain(near("sanggar-tts"));
        Self {
            home: home.to_owned(),
            room: Arc::default(),
            voice: first_file(voice.flatten()),
            stage: first_file(near("sanggar-stage").into_iter().flatten()),
            vision: first_file(vision.flatten()),
            ffmpeg: first_file(ffmpeg.flatten()),
        }
    }

    /// `ffmpeg`, or why a video cannot be made.
    ///
    /// # Complexity
    /// O(1).
    fn video_tool(&self) -> Result<PathBuf, String> {
        self.ffmpeg_path()
            .ok_or_else(|| "ffmpeg is not installed (brew install ffmpeg)".into())
    }
}

/// What a finished program said when it failed.
///
/// # Complexity
/// O(n) in what it said.
fn complaint(name: &str, output: &std::process::Output) -> String {
    let said = String::from_utf8_lossy(&output.stderr);
    let last = said.lines().rev().find(|l| !l.trim().is_empty());
    format!("{name} failed: {}", last.unwrap_or("no message"))
}

impl SystemTools {
    /// The narrator the person chose; the voice program of this machine unless they chose
    /// ElevenLabs.
    ///
    /// # Complexity
    /// O(1).
    fn narrator(&self) -> crate::speech::Speech {
        crate::speech::Speech::load(&self.home.join("speech.json"))
    }

    /// Has ElevenLabs read `text` acted in `manner` into the MP3 file `out`.
    ///
    /// # Complexity
    /// O(n) in the text; the service dominates.
    fn speak_cloud(
        &self,
        speech: &crate::speech::Speech,
        text: &str,
        manner: &str,
        out: &Path,
    ) -> Result<(), String> {
        speech.speak(&speech.with_feeling(feeling_of(manner), text), out)
    }

    /// What ElevenLabs said in `file`, without the quiet around it, and sped up when it is longer
    /// than `room` seconds (but never past what people can follow).
    ///
    /// # Complexity
    /// O(n) in the length of the sound.
    fn fitted(&self, file: &Path, room: f64) -> Result<Vec<i16>, String> {
        let said = self.samples(file)?;
        let line = trimmed(&said, SPEECH_RATE);
        let tempo = speed_to_fit(line.len() as f64 / f64::from(SPEECH_RATE), room);
        if tempo <= 1.0 {
            return Ok(line.to_vec());
        }
        let quicker = self.samples_at(file, tempo)?;
        Ok(trimmed(&quicker, SPEECH_RATE).to_vec())
    }

    /// Has ElevenLabs say each line of `lines` on its own, and lays each at its second of the
    /// film in the WAV file `out`, which the mix holds back by [`VOICE_DELAY`]; a line that would
    /// run into the next is sped up to fit. When each line starts and ends, in seconds of `out`.
    ///
    /// # Complexity
    /// O(n) in the text and the audio; the service dominates.
    fn speak_placed(
        &self,
        speech: &crate::speech::Speech,
        lines: &[(f64, &str)],
        manner: &str,
        end: f64,
        out: &Path,
    ) -> Result<Vec<(f64, f64)>, String> {
        let mut heard = Vec::with_capacity(lines.len());
        let mut free = 0.0;
        for (n, (at, words)) in lines.iter().enumerate() {
            let wanted = voice_start(*at);
            // Until the next line is wanted, or the film ends; less when this one comes late
            // because the one before ran over.
            let until = lines.get(n + 1).map_or(end, |next| voice_start(next.0));
            let file = out.with_extension(format!("line{n}.mp3"));
            let made = self
                .speak_cloud(speech, words, manner, &file)
                .and_then(|()| self.fitted(&file, room_to_speak(wanted, free, until)));
            let _ = std::fs::remove_file(&file);
            let line = made?;
            free = wanted.max(free) + line.len() as f64 / f64::from(SPEECH_RATE) + BREATH;
            heard.push((wanted, line));
        }
        let (sound, times) = place_spoken(SPEECH_RATE, &heard, BREATH);
        std::fs::write(out, sanggar_media::wav::mono(SPEECH_RATE, &sound))
            .map_err(|e| e.to_string())?;
        Ok(times)
    }

    /// The samples of a sound file, as mono 24 kHz.
    ///
    /// # Complexity
    /// O(n) in the length of the sound.
    fn samples(&self, file: &Path) -> Result<Vec<i16>, String> {
        self.samples_at(file, 1.0)
    }

    /// The samples of a sound file as mono 24 kHz, played `tempo` times as fast with its pitch
    /// kept.
    ///
    /// # Complexity
    /// O(n) in the length of the sound.
    fn samples_at(&self, file: &Path, tempo: f64) -> Result<Vec<i16>, String> {
        let mut command = Command::new(self.video_tool()?);
        command.args(["-v", "error", "-i"]).arg(file);
        if (tempo - 1.0).abs() > 0.01 {
            command.args(["-af", &format!("atempo={tempo:.3}")]);
        }
        let decoded = command
            .args(["-f", "s16le", "-ar", "24000", "-ac", "1", "-"])
            .output()
            .map_err(|e| format!("ffmpeg did not start: {e}"))?;
        if !decoded.status.success() {
            return Err(complaint("ffmpeg", &decoded));
        }
        Ok(decoded
            .stdout
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| i16::from_le_bytes(*b))
            .collect())
    }

    /// Has the voice program say `text` into `out`.
    ///
    /// # Complexity
    /// O(n) in the length of the speech.
    fn say(&self, text: &str, manner: &str, out: &Path) -> Result<(), String> {
        let mut program = self
            .voice_command()
            .ok_or("the voice is not installed yet: open Setup")?;
        let _turn = self.room.take("Loading the voice model and speaking");
        // The words go in through standard input, so none of them can pass for an option.
        let mut child = program
            .arg(manner)
            .arg(out)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("the voice program did not start: {e}"))?;
        child
            .stdin
            .take()
            .ok_or("the voice program takes no input")?
            .write_all(text.as_bytes())
            .map_err(|e| e.to_string())?;
        let spoke = child.wait_with_output().map_err(|e| e.to_string())?;
        if spoke.status.success() {
            Ok(())
        } else {
            Err(complaint("the voice program", &spoke))
        }
    }
}

impl Tools for SystemTools {
    /// Runs `ffmpeg`.
    ///
    /// # Complexity
    /// O(f p) for f frames of p pixels.
    fn fit_clip(&self, source: &Path, still: bool, out: &Path) -> Result<(), String> {
        let output = Command::new(self.video_tool()?)
            .args(fit_args(source, still, out))
            .output()
            .map_err(|e| e.to_string())?;
        if output.status.success() {
            Ok(())
        } else {
            Err(complaint("ffmpeg", &output))
        }
    }

    /// Runs `ffmpeg`.
    ///
    /// # Complexity
    /// O(f p) for f frames of p pixels.
    fn join(&self, clips: &[PathBuf], sound: &Path, out: &Path) -> Result<(), String> {
        let output = Command::new(self.video_tool()?)
            .args(join_args(clips, sound, out))
            .output()
            .map_err(|e| e.to_string())?;
        if output.status.success() {
            Ok(())
        } else {
            Err(complaint("ffmpeg", &output))
        }
    }

    /// Mixes a whoosh into the film's sound at each cut.
    ///
    /// # Complexity
    /// O(f p) for f frames of p pixels.
    fn whoosh(&self, film: &Path, cuts: &[f64], out: &Path) -> Result<(), String> {
        if cuts.is_empty() {
            return Err("no cuts to sound".to_owned());
        }
        let output = Command::new(self.video_tool()?)
            .args(whoosh_args(film, cuts, out))
            .output()
            .map_err(|e| e.to_string())?;
        if output.status.success() {
            Ok(())
        } else {
            Err(complaint("ffmpeg", &output))
        }
    }

    /// Draws the card in Chrome, one screenshot a frame, and joins it to the end of the film.
    ///
    /// # Complexity
    /// O(f p) for f frames of p pixels.
    fn end_card(&self, film: &Path, words: &str, out: &Path) -> Result<(), String> {
        let ffmpeg = self.video_tool()?;
        let node = self.node_path().ok_or("Node is needed for the end card")?;
        let chrome = self
            .chrome_path()
            .ok_or("Chrome is needed for the end card")?;
        let probe = Command::new(&ffmpeg)
            .arg("-i")
            .arg(film)
            .output()
            .map_err(|e| e.to_string())?;
        let (w, h) =
            frame_size(&String::from_utf8_lossy(&probe.stderr)).ok_or("the film has no size")?;
        let work = out.with_extension("card");
        std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
        let template = include_str!("../../../helpers/html/card.html");
        let page = work.join("card.html");
        std::fs::write(&page, card_page(template, words)).map_err(|e| e.to_string())?;
        let script = self.home.join("helpers/html/card.mjs");
        let frames = work.join("frames");
        let shot = Command::new(node)
            .arg(script)
            .args([&page, &frames])
            .args([
                &CARD_SECONDS.to_string(),
                "24",
                &w.to_string(),
                &h.to_string(),
            ])
            .env("CHROME", chrome)
            .output()
            .map_err(|e| e.to_string());
        let made = shot.and_then(|o| {
            if o.status.success() {
                let card = work.join("card.mp4");
                let encoded = Command::new(&ffmpeg)
                    .args(card_encode_args(&frames, 24, &card))
                    .output()
                    .map_err(|e| e.to_string())?;
                if !encoded.status.success() {
                    return Err(complaint("ffmpeg", &encoded));
                }
                let joined = Command::new(&ffmpeg)
                    .args(append_args(film, &card, out))
                    .output()
                    .map_err(|e| e.to_string())?;
                if joined.status.success() {
                    Ok(())
                } else {
                    Err(complaint("ffmpeg", &joined))
                }
            } else {
                Err(complaint("node", &o))
            }
        });
        let _ = std::fs::remove_dir_all(&work);
        made
    }

    /// Runs `ffmpeg` over the film and returns everything it printed.
    ///
    /// # Complexity
    /// O(f p) for f frames of p pixels.
    fn inspect(&self, video: &Path) -> Result<String, String> {
        let output = Command::new(self.video_tool()?)
            .args(crate::review::inspect_args(video))
            .output()
            .map_err(|e| e.to_string())?;
        Ok(String::from_utf8_lossy(&output.stderr).into_owned())
    }

    /// Lets `ffmpeg` tile evenly spread frames into one picture.
    ///
    /// # Complexity
    /// O(f p) for f frames of p pixels.
    fn sheet(&self, video: &Path, seconds: f64, out: &Path) -> Result<(), String> {
        let output = Command::new(self.video_tool()?)
            .args(crate::review::sheet_args(video, seconds, out))
            .output()
            .map_err(|e| e.to_string())?;
        if output.status.success() && out.is_file() {
            Ok(())
        } else {
            Err(complaint("ffmpeg", &output))
        }
    }

    /// Draws each caption with the fonts of this machine and lays them over the video.
    ///
    /// # Complexity
    /// O(f p) for f frames of p pixels, and c captions.
    fn caption(
        &self,
        video: &Path,
        cards: &[(String, f64, f64)],
        out: &Path,
    ) -> Result<(), String> {
        let ffmpeg = self.video_tool()?;
        let probe = Command::new(&ffmpeg)
            .arg("-i")
            .arg(video)
            .output()
            .map_err(|e| e.to_string())?;
        let size =
            frame_size(&String::from_utf8_lossy(&probe.stderr)).ok_or("the video has no size")?;
        let mut pictures = Vec::new();
        for (i, (words, from, until)) in cards.iter().enumerate() {
            let file = out.with_extension(format!("cap{i}.png"));
            let png = crate::paint::caption(words, size)?;
            std::fs::write(&file, png).map_err(|e| e.to_string())?;
            pictures.push((file, *from, *until));
        }
        let output = Command::new(ffmpeg)
            .args(caption_args(video, &pictures, out))
            .output()
            .map_err(|e| e.to_string());
        for (file, ..) in &pictures {
            let _ = std::fs::remove_file(file);
        }
        let output = output?;
        if output.status.success() {
            Ok(())
        } else {
            Err(complaint("ffmpeg", &output))
        }
    }

    /// The narrator in the settings, as [`crate::speech::Speech::tag`] names it.
    ///
    /// # Complexity
    /// O(1).
    fn narrator_tag(&self) -> String {
        self.narrator().tag()
    }

    /// Runs the voice program and mixes what it says.
    ///
    /// # Complexity
    /// O(n) in the length of the speech.
    fn narrate(&self, text: &str, manner: &str, music: &Path, out: &Path) -> Result<(), String> {
        let speech = self.narrator();
        // What was said before says nothing of what is said now.
        let noted = out.with_extension("times");
        let _ = std::fs::remove_file(&noted);
        if speech.is_off() {
            // No voice: the music alone is the sound.
            return std::fs::copy(music, out)
                .map(|_| ())
                .map_err(|e| e.to_string());
        }
        if speech.is_cloud() {
            if let Some(lines) = timed_lines(text) {
                // Lines meant for a program that places them: each is said alone, at its second.
                let end = wav_seconds(music).map_or(f64::INFINITY, |all| all - VOICE_DELAY);
                let said = out.with_extension("voice.wav");
                let times = self.speak_placed(&speech, &lines, manner, end, &said)?;
                let listed: String = times
                    .iter()
                    .map(|(a, b)| format!("{a:.3} {b:.3}\n"))
                    .collect();
                std::fs::write(&noted, listed).map_err(|e| e.to_string())?;
                return self.mix(music, &said, out);
            }
            let said = out.with_extension("voice.mp3");
            self.speak_cloud(&speech, text, manner, &said)?;
            return self.mix(music, &said, out);
        }
        let said = out.with_extension("voice.wav");
        self.say(text, manner, &said)?;
        self.mix(music, &said, out)
    }

    /// Runs the voice program, which writes the time of each line beside its sound.
    ///
    /// # Complexity
    /// O(n) in the length of the speech.
    fn speak_lines(
        &self,
        lines: &[String],
        manner: &str,
        out: &Path,
    ) -> Result<Vec<(f64, f64)>, String> {
        let speech = self.narrator();
        if speech.is_off() {
            // Silence as long as each line takes to read, so the captions keep their time.
            let quiet: Vec<Vec<i16>> = lines
                .iter()
                .map(|line| vec![0i16; reading_samples(line, 24_000)])
                .collect();
            let (sound, times) = join_spoken(24_000, &quiet, 0.25);
            std::fs::write(out, sanggar_media::wav::mono(24_000, &sound))
                .map_err(|e| e.to_string())?;
            let noted: String = times.iter().map(|(a, b)| format!("{a} {b}\n")).collect();
            std::fs::write(out.with_extension("times"), noted).map_err(|e| e.to_string())?;
            return Ok(times);
        }
        if speech.is_cloud() {
            let mut spoken = Vec::new();
            for (n, line) in lines.iter().enumerate() {
                let file = out.with_extension(format!("line{n}.mp3"));
                self.speak_cloud(&speech, line, manner, &file)?;
                spoken.push(self.samples(&file)?);
                let _ = std::fs::remove_file(&file);
            }
            let (sound, times) = join_spoken(24_000, &spoken, 0.25);
            std::fs::write(out, sanggar_media::wav::mono(24_000, &sound))
                .map_err(|e| e.to_string())?;
            let noted: String = times.iter().map(|(a, b)| format!("{a} {b}\n")).collect();
            std::fs::write(out.with_extension("times"), noted).map_err(|e| e.to_string())?;
            return Ok(times);
        }
        let marked: Vec<String> = lines.iter().map(|line| format!("> {line}")).collect();
        self.say(&marked.join("\n"), manner, out)?;
        let noted = std::fs::read_to_string(out.with_extension("times"))
            .map_err(|_| "the voice program noted no times (run scripts/tts.sh again)")?;
        read_times(&noted)
            .filter(|times| times.len() == lines.len())
            .ok_or_else(|| "the voice program's times do not fit the lines".to_owned())
    }

    /// Runs the 3D program, which names each frame on its output as it saves it.
    ///
    /// # Complexity
    /// O(f p) for f frames of p pixels.
    fn stage(
        &self,
        job: &str,
        folder: &Path,
        frame: &mut dyn FnMut(&Path) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut program = self.stage_command().ok_or("3D needs Blender: see Setup")?;
        // One picture for a preview is small and must not wait behind a long job.
        let _turn = (!one_picture(job)).then(|| self.room.take("Drawing 3D frames"));
        let asked = folder.join("job.json");
        std::fs::write(&asked, job).map_err(|e| e.to_string())?;
        let mut child = program
            .arg(&asked)
            .arg(folder)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("the 3D program did not start: {e}"))?;
        let output = child.stdout.take().ok_or("the 3D program says nothing")?;
        let handed = hand_on(BufReader::new(output), frame);
        if handed.is_err() {
            // Nothing more of it is wanted; it may have ended by itself already.
            let _ = child.kill();
        }
        let status = child.wait().map_err(|e| e.to_string())?;
        let said = handed?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("the 3D program failed: {said}"))
        }
    }

    /// Whether a picture-to-3D model is installed: TRELLIS.2, or the older TripoSR.
    ///
    /// # Complexity
    /// O(f) in the files of the model.
    fn can_shape(&self) -> bool {
        self.trellis_installed() || self.shape_installed()
    }

    /// Makes a shape from a picture, holding the room while it does: with TRELLIS.2 when it is
    /// installed, otherwise with the older TripoSR.
    ///
    /// # Complexity
    /// O(1) in the picture.
    fn shape(&self, picture: &Path, out: &Path) -> Result<(), String> {
        let _turn = self.room.take("Making a 3D shape from a picture");
        if self.trellis_installed() {
            self.photo_with(picture, out)
        } else {
            self.mesh_from(picture, out)
        }
    }

    /// Asks Ollama, which unloads the model again once it has answered.
    ///
    /// # Complexity
    /// O(n) in the sizes of request and answer; the model dominates.
    fn deep(&self) -> bool {
        crate::cloud::Agent::load(&self.home.join("agent.json")).is_cloud()
    }

    /// Photogrammetry, holding the room while it works.
    ///
    /// # Complexity
    /// O(p) in the photographs.
    fn scan(&self, photos: &Path, out: &Path) -> Result<(), String> {
        let _turn = self.room.take("Making a 3D model from photographs");
        self.scan_with(photos, out)
    }

    /// One picture to a 3D model, holding the room while it works.
    ///
    /// # Complexity
    /// O(w·h + n log n): the model dominates.
    fn photo(&self, picture: &Path, out: &Path) -> Result<(), String> {
        let _turn = self.room.take("Making a 3D model from one picture");
        self.photo_with(picture, out)
    }

    /// Pictures from a video, with `ffmpeg`.
    ///
    /// # Complexity
    /// O(f) in the frames of the video.
    fn frames(&self, video: &Path, folder: &Path, count: usize) -> Result<usize, String> {
        self.frames_with(video, folder, count)
    }

    /// Fits meshes together with the shape program's Python.
    ///
    /// # Complexity
    /// O(v) in the vertices.
    fn assemble(&self, manifest: &Path, out: &Path) -> Result<(), String> {
        self.assemble_with(manifest, out)
    }

    /// Runs the script in Blender, after checking it, with a time limit.
    ///
    /// # Complexity
    /// O(n) in the script; Blender dominates.
    fn sculpt(&self, script: &str, out: &Path) -> Result<(), String> {
        let _turn = self.room.take("Building a 3D object from a script");
        self.sculpt_with(script, out)
    }

    /// Four pictures of the mesh, drawn by Blender.
    ///
    /// # Complexity
    /// O(1) in the mesh.
    fn views(&self, mesh: &Path, folder: &Path) -> Result<Vec<PathBuf>, String> {
        let _turn = self.room.take("Looking at a 3D shape from four sides");
        self.views_of(mesh, folder)
    }

    /// Asks the cloud agent with pictures; never a local model, which cannot see them.
    ///
    /// # Complexity
    /// O(p) in the size of the pictures; the model dominates.
    fn look(
        &self,
        skill: &str,
        topic: &str,
        pictures: &[PathBuf],
        schema: &Value,
    ) -> Result<String, String> {
        let chosen = crate::cloud::Agent::load(&self.home.join("agent.json"));
        if !chosen.is_cloud() {
            return Err("only a cloud agent looks at pictures".to_owned());
        }
        let bytes = pictures
            .iter()
            .map(|p| std::fs::read(p).map_err(|e| e.to_string()))
            .collect::<Result<Vec<_>, _>>()?;
        chosen.ask_with(skill, topic, &bytes, schema)
    }

    /// Asks the chosen agent.
    ///
    /// # Complexity
    /// O(n) in the sizes of request and answer; the model dominates.
    fn write(&self, skill: &str, topic: &str, schema: &Value) -> Result<String, String> {
        // Only when the person switched a cloud agent on (agent.json); never as a fallback.
        let chosen = crate::cloud::Agent::load(&self.home.join("agent.json"));
        if chosen.is_cloud() {
            return chosen.ask(skill, topic, schema);
        }
        let absent = "the agent needs Ollama running on this machine with a model pulled";
        let _turn = self.room.take("The agent is loading its model and writing");
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(600)))
            .proxy(None)
            .build()
            .into();
        let model = if let Ok(named) = std::env::var("SANGGAR_DIRECTOR_MODEL") {
            named
        } else {
            let listed = agent
                .get(format!("{OLLAMA}/api/tags"))
                .call()
                .and_then(|mut r| r.body_mut().read_to_string())
                .map_err(|_| absent)?;
            writer_model(&listed).ok_or(absent)?
        };
        let request = json!({
            "model": model, "stream": false, "think": false, "keep_alive": 0, "format": schema,
            "options": { "temperature": 0.4, "num_ctx": 8192 },
            "messages": [
                { "role": "system", "content": skill },
                { "role": "user", "content": topic },
            ],
        });
        let answer = agent
            .post(format!("{OLLAMA}/api/chat"))
            .header("Content-Type", "application/json")
            .send(request.to_string())
            .and_then(|mut r| r.body_mut().read_to_string())
            .map_err(|e| format!("the agent could not answer: {e}"))?;
        let answer: Value = serde_json::from_str(&answer).map_err(|e| e.to_string())?;
        answer
            .pointer("/message/content")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| "the agent answered nothing".to_owned())
    }

    /// Lays the voice over the music with `ffmpeg`.
    ///
    /// # Complexity
    /// O(n) in the length of the sound.
    fn mix(&self, music: &Path, voice: &Path, out: &Path) -> Result<(), String> {
        let mixed = Command::new(self.video_tool()?)
            .args(mix_args(music, voice, out))
            .output()
            .map_err(|e| format!("ffmpeg did not start: {e}"))?;
        if mixed.status.success() {
            Ok(())
        } else {
            Err(complaint("ffmpeg", &mixed))
        }
    }

    /// Runs `ffmpeg`.
    ///
    /// # Complexity
    /// O(f p) for f frames of p pixels.
    fn resize(&self, source: &Path, short: u32, smooth: bool, out: &Path) -> Result<(), String> {
        let output = Command::new(self.video_tool()?)
            .args(export_args(source, short, smooth, out))
            .output()
            .map_err(|e| format!("ffmpeg did not start: {e}"))?;
        if output.status.success() {
            Ok(())
        } else {
            Err(complaint("ffmpeg", &output))
        }
    }

    /// Runs the cutter.
    ///
    /// # Complexity
    /// O(p) pixels of the photo.
    fn cut(&self, photo: &Path, out: &Path) -> Result<(), String> {
        let program = self
            .vision_path()
            .ok_or("the photo cutter is not built yet: open Setup")?;
        let output = Command::new(program)
            .arg("cut")
            .args([photo, out])
            .output()
            .map_err(|e| e.to_string())?;
        if output.status.success() {
            Ok(())
        } else {
            Err(complaint("the cutter", &output))
        }
    }

    /// Decodes a whole short video into memory.
    ///
    /// # Complexity
    /// O(f p) for f frames of p pixels.
    fn clip(&self, video: &Path, size: (u32, u32)) -> Result<Vec<Picture>, String> {
        let (width, height) = size;
        let cover = format!(
            "scale={width}:{height}:force_original_aspect_ratio=increase,crop={width}:{height}"
        );
        let output = Command::new(self.video_tool()?)
            .args(["-v", "error", "-i"])
            .arg(video)
            .args(["-vf", &cover, "-frames:v", "240"])
            .args(["-f", "rawvideo", "-pix_fmt", "rgba", "-"])
            .output()
            .map_err(|e| e.to_string())?;
        if !output.status.success() {
            return Err(complaint("ffmpeg", &output));
        }
        let each = width as usize * height as usize * 4;
        Ok(output
            .stdout
            .chunks_exact(each.max(1))
            .filter_map(|frame| Picture::new(width, height, frame.to_vec()))
            .collect())
    }

    /// Starts `ffmpeg` waiting for frames.
    ///
    /// # Complexity
    /// O(1).
    fn encoder(
        &self,
        size: (u32, u32),
        fps: u32,
        sound: &Path,
        out: &Path,
    ) -> Result<Box<dyn Encoder>, String> {
        let child = Command::new(self.video_tool()?)
            .args(encode_args(size, fps, sound, out))
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(Box::new(Ffmpeg(Some(child))))
    }
}

/// A running `ffmpeg`; ended if dropped before finishing.
struct Ffmpeg(Option<Child>);

impl Encoder for Ffmpeg {
    /// Writes one frame to its input.
    ///
    /// # Complexity
    /// O(p) pixels.
    fn frame(&mut self, rgba: &[u8]) -> Result<(), String> {
        let input = self.0.as_mut().and_then(|child| child.stdin.as_mut());
        input
            .ok_or("ffmpeg has stopped")?
            .write_all(rgba)
            .map_err(|e| format!("ffmpeg stopped taking frames: {e}"))
    }

    /// Closes the input and waits for the file.
    ///
    /// # Complexity
    /// O(1) calls.
    fn finish(mut self: Box<Self>) -> Result<(), String> {
        let child = self.0.take().ok_or("ffmpeg has stopped")?;
        // Waiting closes the input first, which is how it learns there is no more.
        let output = child.wait_with_output().map_err(|e| e.to_string())?;
        if output.status.success() {
            Ok(())
        } else {
            Err(complaint("ffmpeg", &output))
        }
    }
}

impl Drop for Ffmpeg {
    /// Ends the process.
    ///
    /// # Complexity
    /// O(1).
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_spoken_style_becomes_an_emotion_tag_only_when_it_has_one() {
        assert_eq!(
            feeling_of("A young man, energetic and excited advertising voice"),
            "[excited]"
        );
        assert_eq!(
            feeling_of("A middle-aged man, deep serious voice"),
            "[serious]"
        );
        assert_eq!(feeling_of("A young woman, friendly and warm voice"), "");
    }

    #[test]
    fn a_silent_line_lasts_as_long_as_it_takes_to_read() {
        assert_eq!(reading_samples("satu", 100), 100);
        assert_eq!(reading_samples("a b c d e f g h i j", 100), 350);
    }

    #[test]
    fn a_script_is_timed_only_when_every_line_says_its_second() {
        let script = "@0.00 Gatotkaca, ksatria penjaga Kahyangan.\n@1.96 Tetuka lahir.";
        assert_eq!(
            timed_lines(script),
            Some(vec![
                (0.0, "Gatotkaca, ksatria penjaga Kahyangan."),
                (1.96, "Tetuka lahir.")
            ])
        );
        for plain in [
            "",
            "Just words",
            "@x words",
            "@1.0",
            "@ words",
            "@-1 words",
            "@inf words",
            "@1.0 words\nand more",
        ] {
            assert_eq!(timed_lines(plain), None, "{plain:?}");
        }
    }

    #[test]
    fn a_line_comes_at_its_second_or_when_the_one_before_is_done() {
        // Ten samples a second: one line of 1 s at 0 s, one of 3 s asked for at 0.5 s, one of 1 s
        // asked for at 9 s.
        let (sound, times) = place_spoken(
            10,
            &[(0.0, vec![1; 10]), (0.5, vec![2; 30]), (9.0, vec![3; 10])],
            0.1,
        );
        assert_eq!(times, vec![(0.0, 1.0), (1.1, 4.1), (9.0, 10.0)]);
        assert_eq!(sound.len(), 100);
        assert_eq!((sound[0], sound[10], sound[11], sound[90]), (1, 0, 2, 3));
    }

    #[test]
    fn a_line_is_wanted_early_enough_for_the_mix_to_bring_it_in_at_its_second() {
        assert!((voice_start(1.96) - (1.96 - VOICE_DELAY)).abs() < 1e-9);
        assert!(
            voice_start(0.0).abs() < f64::EPSILON,
            "never before the start"
        );
        assert!(voice_start(0.2).abs() < f64::EPSILON);
    }

    #[test]
    fn a_line_that_comes_late_has_less_room_than_one_that_is_on_time() {
        // Wanted at 1.46 s, the next at 3.42 s: on time it has what is between, less a breath.
        assert!((room_to_speak(1.46, 0.0, 3.42) - (1.96 - BREATH)).abs() < 1e-9);
        // The line before left the sound free only at 2.0 s.
        assert!((room_to_speak(1.46, 2.0, 3.42) - (1.42 - BREATH)).abs() < 1e-9);
    }

    #[test]
    fn what_a_voice_service_puts_around_a_line_is_cut_but_for_a_breath() {
        let mut said = vec![0i16; 2_000];
        said.extend(vec![5_000i16; 1_000]);
        said.extend(vec![0i16; 3_000]);
        // 24 kHz: a breath is 960 samples on either side of the 1 000 that are said.
        assert_eq!(trimmed(&said, 24_000).len(), 960 + 1_000 + 960);
        assert!(trimmed(&[0, 12, -9, 0], 24_000).is_empty(), "only quiet");
        assert!(trimmed(&[], 24_000).is_empty());
    }

    #[test]
    fn a_line_is_sped_up_only_as_much_as_it_must_and_never_past_the_limit() {
        assert!(
            (speed_to_fit(1.5, 1.9) - 1.0).abs() < f64::EPSILON,
            "it fits"
        );
        assert!((speed_to_fit(2.28, 1.9) - 1.2).abs() < 1e-9);
        assert!(
            (speed_to_fit(4.0, 1.9) - FASTEST).abs() < f64::EPSILON,
            "no faster"
        );
        assert!(
            (speed_to_fit(2.0, 0.0) - 1.0).abs() < f64::EPSILON,
            "no room to fit in"
        );
    }

    #[test]
    fn the_length_of_a_wav_file_is_read_from_its_header() {
        let file = std::env::temp_dir().join(format!("sanggar-wav-{}.wav", std::process::id()));
        std::fs::write(&file, sanggar_media::wav::mono(100, &[7; 250])).unwrap();
        let seconds = wav_seconds(&file);
        let _ = std::fs::remove_file(&file);
        assert_eq!(seconds, Some(2.5));
        assert_eq!(wav_seconds(Path::new("/nowhere/at/all.wav")), None);
    }

    #[test]
    fn the_voice_comes_into_the_mix_where_the_captions_are_told_it_does() {
        let line = mix_args(Path::new("m.wav"), Path::new("v.wav"), Path::new("o.wav")).join(" ");
        assert!(
            line.contains(&format!("adelay={}:all=1", (VOICE_DELAY * 1000.0) as u32)),
            "{line}"
        );
    }

    #[test]
    fn spoken_lines_are_joined_with_a_gap_and_timed() {
        let (sound, times) = join_spoken(10, &[vec![1; 20], vec![2; 10]], 0.5);
        assert_eq!(times, vec![(0.0, 2.0), (2.5, 3.5)]);
        assert_eq!(sound.len(), 20 + 5 + 10 + 5);
    }

    use super::*;

    #[test]
    fn frames_come_raw_and_the_file_plays_while_loading() {
        let args = encode_args((1080, 1920), 24, Path::new("m.wav"), Path::new("v.part"));
        let line = args.join(" ");
        for part in [
            "-f rawvideo -pix_fmt rgba -s 1080x1920 -r 24 -i -",
            "-i m.wav",
            "-c:v libx264",
            "-pix_fmt yuv420p",
            "-movflags +faststart",
            "-shortest -f mp4 v.part",
        ] {
            assert!(line.contains(part), "missing `{part}` in {line}");
        }
    }

    #[test]
    fn finds_the_first_that_exists() {
        let here = std::env::current_exe().unwrap();
        let found = first_file([PathBuf::from("/no/such"), here.clone(), PathBuf::from("/")]);
        assert_eq!(found, Some(here));
        assert_eq!(first_file([PathBuf::from("/")]), None);
    }

    #[test]
    fn the_largest_model_that_fits_writes() {
        let listed = r#"{"models":[
            {"name":"tiny:1b","size":500000000},
            {"name":"mid:12b","size":7600000000},
            {"name":"huge:70b","size":40000000000},
            {"name":"nomic-embed-text","size":9000000000}]}"#;
        assert_eq!(writer_model(listed).as_deref(), Some("mid:12b"));
        assert_eq!(writer_model(r#"{"models":[]}"#), None);
        assert_eq!(writer_model("nonsense"), None);
    }

    #[test]
    fn captions_are_laid_over_the_video_each_for_its_own_seconds() {
        let pictures = vec![
            (PathBuf::from("a.png"), 0.0, 1.0),
            (PathBuf::from("b.png"), 1.0, 2.5),
        ];
        let args = caption_args(Path::new("in.mp4"), &pictures, Path::new("out.mp4")).join(" ");
        assert!(args.contains("-i in.mp4 -i a.png -i b.png"), "{args}");
        assert!(
            args.contains("[0:v][1:v]overlay=0:0:enable='between(t,0.000,1.000)'[o1]"),
            "{args}"
        );
        assert!(
            args.contains("[o1][2:v]overlay=0:0:enable='between(t,1.000,2.500)'[o2]"),
            "{args}"
        );
        assert!(args.contains("-map [o2] -map 0:a?"), "{args}");
    }

    #[test]
    fn the_size_of_a_video_is_read_from_what_ffmpeg_reports() {
        let report =
            "  Stream #0:0: Video: h264 (High), yuv420p(progressive), 480x832 [SAR 1:1], 24 fps\n";
        assert_eq!(frame_size(report), Some((480, 832)));
        assert_eq!(frame_size("no video here"), None);
    }

    #[test]
    fn card_words_go_into_the_page_without_breaking_out_of_the_script() {
        let page = card_page("const words = __WORDS__;", "No act </script> of kindness");
        assert_eq!(
            page,
            r#"const words = ["No","act","\u003c/script>","of","kindness"];"#
        );
    }

    #[test]
    fn a_card_is_encoded_with_a_silent_track_and_joined_after_the_film() {
        let frames = card_encode_args(Path::new("/w/frames"), 24, Path::new("/w/card.mp4"));
        let line = frames.join(" ");
        assert!(
            line.contains("-framerate 24 -i /w/frames/f%04d.png"),
            "{line}"
        );
        assert!(
            line.contains("anullsrc") && line.contains("-shortest"),
            "{line}"
        );
        let joined = append_args(Path::new("f.mp4"), Path::new("c.mp4"), Path::new("o.mp4"));
        assert!(joined.join(" ").contains("concat=n=2:v=1:a=1"));
        assert!(joined.join(" ").contains("-f mp4"));
        assert_eq!(joined.last().map(String::as_str), Some("o.mp4"));
    }

    #[test]
    fn the_card_page_sizes_its_letters_by_its_longest_word_so_none_runs_off_the_frame() {
        let page = include_str!("../../../helpers/html/card.html");
        assert!(page.contains("byWidth") && page.contains("longest"));
    }

    #[test]
    fn a_whoosh_is_laid_a_little_before_each_cut_and_the_picture_is_copied() {
        let line = whoosh_args(Path::new("f.mp4"), &[1.96, 3.92], Path::new("o.mp4")).join(" ");
        assert!(line.contains("asplit=2"), "{line}");
        assert!(line.contains("adelay=1840:all=1"), "{line}");
        assert!(line.contains("adelay=3800:all=1"), "{line}");
        assert!(line.contains("amix=inputs=3"), "{line}");
        assert!(line.contains("-c:v copy"), "{line}");
        // Measured on a real film: 0.45 changed the sound by under 1 dB, 1.5 by 3 to 6 dB.
        assert!(
            line.contains("volume=1.5") && line.contains("alimiter"),
            "{line}"
        );
    }
}
