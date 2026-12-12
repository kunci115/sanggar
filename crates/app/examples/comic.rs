//! Makes a motion comic from a script the agent wrote:
//! `cargo run --release --example comic -- <script.json> <out.mp4>`.

use std::path::{Path, PathBuf};

use sanggar_app::comic::{read_draft, render};
use sanggar_app::speech::Speech;

/// Renders the script named on the command line to the video named after it.
///
/// # Complexity
/// O(f p) for f frames of p pixels.
fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let (script, out) = (
        args.next().ok_or("usage: comic <script.json> <out.mp4>")?,
        args.next().ok_or("usage: comic <script.json> <out.mp4>")?,
    );
    let ffmpeg = ["/opt/homebrew/bin/ffmpeg", "/usr/local/bin/ffmpeg"]
        .iter()
        .map(Path::new)
        .find(|p| p.is_file())
        .ok_or("ffmpeg is not installed")?;
    let comic = read_draft(&std::fs::read_to_string(script).map_err(|e| e.to_string())?)?;
    let folder: PathBuf = std::env::temp_dir().join("sanggar-comic");
    render(
        &comic,
        &Speech::default(),
        ffmpeg,
        &folder,
        Path::new(&out),
        &mut |_| {},
    )
}
