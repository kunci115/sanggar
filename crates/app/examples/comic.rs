//! Makes a short motion comic: `cargo run --release --example comic -- <out.mp4>`.

use std::path::{Path, PathBuf};

use sanggar_app::comic::{Comic, render};
use sanggar_core::comic::{Mood, Scene, Shot};

/// One scene.
///
/// # Complexity
/// O(n) in the length of the line.
fn scene(mood: Mood, shot: Shot, line: &str) -> Scene {
    Scene {
        mood,
        shot,
        line: line.to_owned(),
    }
}

/// Renders the sample story to the file named on the command line.
///
/// # Complexity
/// O(f p) for f frames of p pixels.
fn main() -> Result<(), String> {
    let out = std::env::args().nth(1).ok_or("usage: comic <out.mp4>")?;
    let ffmpeg = ["/opt/homebrew/bin/ffmpeg", "/usr/local/bin/ffmpeg"]
        .iter()
        .map(Path::new)
        .find(|p| p.is_file())
        .ok_or("ffmpeg is not installed")?;
    let dusk = Mood::Dusk;
    let comic = Comic {
        place: "Padang Sahara".to_owned(),
        episode: "Penantian Hujan - Musim 1 Episode 1".to_owned(),
        question: "Bisakah air palsu bertahan dari hujan sungguhan?".to_owned(),
        next: "Lanjut Episode 2".to_owned(),
        scenes: vec![
            scene(
                dusk,
                Shot::Crowd { rows: 6 },
                "Tiga bulan tanpa setetes hujan.",
            ),
            scene(
                dusk,
                Shot::Close { tears: true },
                "Bibirmu pecah, tapi kamu tetap menunggu.",
            ),
            scene(
                dusk,
                Shot::Empty,
                "Lalu datang seorang asing membawa kendi.",
            ),
            scene(
                dusk,
                Shot::Lone { melting: false },
                "Aku punya air untuk kalian semua.",
            ),
            scene(
                dusk,
                Shot::Crowd { rows: 9 },
                "Ribuan orang berbaris di depannya.",
            ),
            scene(
                dusk,
                Shot::Close { tears: true },
                "Kamu ragu. Adikmu sudah berlari ke sana.",
            ),
            scene(Mood::Storm, Shot::Empty, "Langit tiba-tiba menggelap."),
            scene(
                Mood::Storm,
                Shot::Crowd { rows: 7 },
                "Hujan pertama jatuh di pundak semua orang.",
            ),
            scene(
                Mood::Storm,
                Shot::Lone { melting: true },
                "Dan orang asing itu luntur seperti garam.",
            ),
            scene(
                Mood::Night,
                Shot::Close { tears: true },
                "Air matamu bercampur dengan hujan.",
            ),
        ],
    };
    let folder: PathBuf = std::env::temp_dir().join("sanggar-comic");
    render(
        &comic,
        &sanggar_app::speech::Speech::default(),
        ffmpeg,
        &folder,
        Path::new(&out),
    )
}
