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
    // The same ask as the local one: the first picture, the seed and the ratio, with no rewriting.
    clip.seed = std::env::var("ELEVEN_SEED")
        .ok()
        .and_then(|v| v.parse().ok());
    clip.enhance = std::env::var("ELEVEN_ENHANCE").is_ok_and(|v| v == "1");
    if let Ok(aspect) = std::env::var("ELEVEN_ASPECT") {
        clip.aspect = aspect;
    }
    let first = std::env::var("ELEVEN_FIRST")
        .ok()
        .map(|path| {
            use base64::Engine as _;
            std::fs::read(path).map(|b| base64::engine::general_purpose::STANDARD.encode(b))
        })
        .transpose()
        .map_err(|e| e.to_string())?;
    let key = std::env::var("ELEVENLABS_API_KEY").map_err(|_| "ELEVENLABS_API_KEY is not set")?;
    clip.make(
        key.trim(),
        &prompt,
        first.as_deref().map(|data| ("image/png", data)),
        Path::new(&out),
    )
}
