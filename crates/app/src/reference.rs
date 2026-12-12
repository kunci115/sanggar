//! Reading a reference video: where it cuts, how long each shot lasts, what colours it has and
//! how loud it is, so that a new story can follow its rhythm and look. Nothing of the video
//! itself is kept or copied: only these numbers.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

use serde::Serialize;

/// Frames a second the reference is read at.
const FPS: f64 = 8.0;

/// Width and height every frame is shrunk to.
const SIZE: (usize, usize) = (64, 36);

/// The least a mean change of a pixel (out of 255) must be to count as a cut.
const JUMP: f64 = 24.0;

/// How many times larger than its neighbours a change must be to count as a cut.
const RATIO: f64 = 3.0;

/// The longest reference read, in seconds.
const LONGEST: f64 = 600.0;

/// One shot of the reference.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Shot {
    /// Where it starts, in seconds.
    pub start: f64,
    /// How long it lasts, in seconds.
    pub seconds: f64,
    /// Its average colour as `#rrggbb`.
    pub colour: String,
    /// How bright it is, 0 to 255.
    pub brightness: f64,
}

/// What was read from a reference video.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Reference {
    /// The whole length, in seconds.
    pub seconds: f64,
    /// Its shots, in order.
    pub shots: Vec<Shot>,
    /// How loud it is in LUFS, if it has sound.
    pub loudness: Option<f64>,
}

/// The mean change of a pixel between two frames of `SIZE`, out of 255.
///
/// # Complexity
/// O(p) for p pixels of a frame.
fn change(before: &[u8], after: &[u8]) -> f64 {
    let total: u64 = before
        .iter()
        .zip(after)
        .map(|(a, b)| u64::from(a.abs_diff(*b)))
        .sum();
    total as f64 / before.len().max(1) as f64
}

/// The frame numbers at which a new shot starts, in frames of `size` bytes each: a change
/// that is both large and several times what lies around it, so a pan or a fade is not a cut.
///
/// # Complexity
/// O(f p) for f frames of p bytes.
pub fn cuts(frames: &[u8], size: usize) -> Vec<usize> {
    let size = size.max(1);
    let changes: Vec<f64> = frames
        .chunks_exact(size)
        .zip(frames.chunks_exact(size).skip(1))
        .map(|(a, b)| change(a, b))
        .collect();
    let mut found = Vec::new();
    for (n, jump) in changes.iter().enumerate() {
        let around = |range: std::ops::Range<usize>| -> f64 {
            let near: Vec<f64> = range
                .filter(|&m| m != n)
                .filter_map(|m| changes.get(m).copied())
                .collect();
            near.iter().sum::<f64>() / near.len().max(1) as f64
        };
        let usual = around(n.saturating_sub(3)..n + 4);
        if *jump >= JUMP && *jump >= RATIO * usual.max(1.0) {
            found.push(n + 1);
        }
    }
    found
}

/// The shots between the `cuts` of `frames` read at `fps`.
///
/// # Complexity
/// O(f p) for f frames of p bytes.
pub fn shots(frames: &[u8], size: usize, fps: f64, cuts: &[usize]) -> Vec<Shot> {
    let size = size.max(1);
    let total = frames.len() / size;
    let mut edges = vec![0];
    edges.extend_from_slice(cuts);
    edges.push(total);
    edges
        .windows(2)
        .filter_map(|pair| {
            let (from, to) = (*pair.first()?, *pair.get(1)?);
            if to <= from {
                return None;
            }
            let part = frames.get(from * size..to * size)?;
            let mut sums = [0u64; 3];
            for pixel in part.as_chunks::<3>().0 {
                for (sum, value) in sums.iter_mut().zip(pixel) {
                    *sum += u64::from(*value);
                }
            }
            let count = (part.len() / 3).max(1) as u64;
            let [r, g, b] = sums.map(|sum| (sum / count) as u8);
            Some(Shot {
                start: from as f64 / fps,
                seconds: (to - from) as f64 / fps,
                colour: format!("#{r:02x}{g:02x}{b:02x}"),
                brightness: (0.299 * f64::from(r) + 0.587 * f64::from(g) + 0.114 * f64::from(b)),
            })
        })
        .collect()
}

impl Reference {
    /// What to tell the story writer about the reference, in words.
    ///
    /// # Complexity
    /// O(s) for s shots.
    #[must_use]
    pub fn describe(&self) -> String {
        let count = self.shots.len().max(1);
        let each = self.seconds / count as f64;
        let lengths: Vec<String> = self
            .shots
            .iter()
            .take(40)
            .map(|s| format!("{:.1}", s.seconds))
            .collect();
        let dark = self.shots.iter().filter(|s| s.brightness < 90.0).count();
        let mood = if dark * 2 > self.shots.len() {
            "mostly dark"
        } else {
            "mostly bright"
        };
        let colours: Vec<&str> = self
            .shots
            .iter()
            .take(8)
            .map(|s| s.colour.as_str())
            .collect();
        format!(
            "The reference video runs {:.0} seconds in {} shots, {:.1} seconds a shot on average \
             (shot lengths in seconds: {}). It looks {}; its shots' average colours begin {}. \
             Follow this rhythm and mood with your own story: about as many scenes as it has \
             shots, wide and close pictures in a similar order, and a similar feeling. Do not \
             copy its story, characters or words.",
            self.seconds,
            self.shots.len(),
            each,
            lengths.join(", "),
            mood,
            colours.join(" "),
        )
    }
}

/// Reads the reference video `video` with the `ffmpeg` at that path.
///
/// # Complexity
/// O(f p) for f frames of p pixels, which `ffmpeg` decodes.
pub fn analyze(ffmpeg: &Path, video: &Path) -> Result<Reference, String> {
    let (w, h) = SIZE;
    let mut child = Command::new(ffmpeg)
        .args(["-v", "error", "-t", &LONGEST.to_string(), "-i"])
        .arg(video)
        .args(["-an", "-vf", &format!("fps={FPS},scale={w}:{h}")])
        .args(["-pix_fmt", "rgb24", "-f", "rawvideo", "-"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut frames = Vec::new();
    child
        .stdout
        .take()
        .ok_or("no pipe from ffmpeg")?
        .read_to_end(&mut frames)
        .map_err(|e| e.to_string())?;
    child.wait().map_err(|e| e.to_string())?;
    let size = w * h * 3;
    if frames.len() < size * 2 {
        return Err("that is not a video with at least two frames".to_owned());
    }
    let cuts = cuts(&frames, size);
    Ok(Reference {
        seconds: (frames.len() / size) as f64 / FPS,
        shots: shots(&frames, size, FPS, &cuts),
        loudness: crate::comic::loudness_of(ffmpeg, video),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `n` frames of three-byte pixels, each a flat colour from `colours`.
    fn flat(colours: &[u8]) -> Vec<u8> {
        colours.iter().flat_map(|c| vec![*c; 12]).collect()
    }

    #[test]
    fn a_sudden_change_is_a_cut_but_a_slow_fade_is_not() {
        let hard = flat(&[10, 10, 10, 10, 200, 200, 200, 200]);
        assert_eq!(cuts(&hard, 12), vec![4]);
        let fade = flat(&[10, 40, 70, 100, 130, 160, 190, 220]);
        assert!(cuts(&fade, 12).is_empty());
    }

    #[test]
    fn shots_have_lengths_and_colours() {
        let frames = flat(&[10, 10, 10, 10, 200, 200]);
        let found = shots(&frames, 12, 2.0, &[4]);
        assert_eq!(found.len(), 2);
        assert!((found[0].seconds - 2.0).abs() < 1e-9 && (found[1].seconds - 1.0).abs() < 1e-9);
        assert_eq!(found[0].colour, "#0a0a0a");
        assert!(found[1].brightness > found[0].brightness);
    }

    #[test]
    fn the_description_tells_the_writer_the_rhythm_and_not_to_copy() {
        let reference = Reference {
            seconds: 12.0,
            shots: vec![
                Shot {
                    start: 0.0,
                    seconds: 4.0,
                    colour: "#101010".into(),
                    brightness: 16.0,
                },
                Shot {
                    start: 4.0,
                    seconds: 8.0,
                    colour: "#202020".into(),
                    brightness: 32.0,
                },
            ],
            loudness: Some(-18.0),
        };
        let words = reference.describe();
        assert!(words.contains("12 seconds in 2 shots") && words.contains("4.0, 8.0"));
        assert!(words.contains("mostly dark") && words.contains("Do not copy"));
    }
}
