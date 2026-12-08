//! The programs an ad needs beside the engine: a cutter for photos and `ffmpeg` for video.

use std::path::{Path, PathBuf};

use sanggar_ad::raster::Picture;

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
}

/// The arguments that make `ffmpeg` turn raw frames and a sound into an MP4.
///
/// # Complexity
/// O(1).
pub fn encode_args(size: (u32, u32), fps: u32, sound: &Path, out: &Path) -> Vec<String> {
    let _ = (size, fps, sound, out);
    Vec::new()
}

/// The first of `candidates` that is a file.
///
/// # Complexity
/// O(n) candidates.
pub fn first_file(candidates: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    let _ = candidates.into_iter();
    None
}

#[cfg(test)]
mod tests {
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
}
