//! Makes one clip at ElevenLabs to compare with the local one, and costs credits there:
//! `elevenclip <prompt> <out.mp4> [model] [seconds]`, the key in `ELEVENLABS_API_KEY`.
use std::path::Path;

use sanggar_app::elevenclip::Clip;

/// Makes the clip and saves it.
///
/// # Complexity
/// O(t) in the waiting time; the service dominates.
fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let prompt = args
        .next()
        .ok_or("usage: elevenclip <prompt> <out.mp4> [model] [seconds]")?;
    let out = args
        .next()
        .ok_or("usage: elevenclip <prompt> <out.mp4> [model] [seconds]")?;
    let mut clip = Clip::default();
    if let Some(model) = args.next() {
        clip.model = model;
    }
    if let Some(seconds) = args.next() {
        clip.seconds = seconds.parse().map_err(|_| "seconds must be a number")?;
    }
    let key = std::env::var("ELEVENLABS_API_KEY").map_err(|_| "ELEVENLABS_API_KEY is not set")?;
    clip.make(key.trim(), &prompt, None, Path::new(&out))
}
