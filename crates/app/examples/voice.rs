//! Tries the shared narrator: `voice <home> <out-folder>`.
use std::path::PathBuf;

use sanggar_app::tools::{SystemTools, Tools};

/// Speaks two lines and one narration with the narrator the person chose.
///
/// # Complexity
/// O(n) in the length of the speech; the service dominates.
fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let home = PathBuf::from(args.next().ok_or("home")?);
    let out = PathBuf::from(args.next().ok_or("folder")?);
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let tools = SystemTools::find(&home);
    let lines = vec![
        "Tiga bulan tanpa setetes hujan.".to_owned(),
        "Lalu seorang asing datang.".to_owned(),
    ];
    let times = tools.speak_lines(
        &lines,
        "A young man, energetic and excited advertising voice",
        &out.join("lines.wav"),
    )?;
    println!("times {times:?}");
    let music = out.join("music.wav");
    let quiet = sanggar_media::wav::mono(24_000, &vec![0i16; 24_000 * 4]);
    std::fs::write(&music, quiet).map_err(|e| e.to_string())?;
    tools.narrate(
        "Hujan akhirnya turun.",
        "A middle-aged man, deep serious voice",
        &music,
        &out.join("mixed.wav"),
    )?;
    println!("mixed ok");
    Ok(())
}
