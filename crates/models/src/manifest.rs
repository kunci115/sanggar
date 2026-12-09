//! The description of a model.

use std::path::Path;

use serde::Deserialize;

/// One file of a model.
#[derive(Clone, Debug, Deserialize)]
pub struct ModelFile {
    /// File name inside the model folder.
    pub name: String,
    /// Where to fetch it.
    pub url: String,
    /// Size in bytes.
    pub size: u64,
    /// Lowercase hexadecimal SHA-256.
    pub sha256: String,
}

/// A model and its files.
#[derive(Clone, Debug, Deserialize)]
pub struct Manifest {
    /// Stable identifier.
    pub id: String,
    /// Folder of its files, when it shares one with another model.
    #[serde(default)]
    pub folder: Option<String>,
    /// Name shown to people.
    pub name: String,
    /// What must be on disk.
    #[serde(rename = "file")]
    pub files: Vec<ModelFile>,
}

impl Manifest {
    /// Name of the folder that holds this model's files.
    ///
    /// # Complexity
    /// O(1).
    pub fn folder(&self) -> &str {
        self.folder.as_deref().unwrap_or(&self.id)
    }
}

/// Turning a picture into a video.
pub const WAN_ANIMATE: &str = include_str!("../manifests/wan22-animate.toml");

/// The manifest shipped with the application.
pub const Z_IMAGE_TURBO: &str = include_str!("../manifests/z-image-turbo.toml");

/// Draft video, downloaded into its own folder when first asked for.
pub const WAN_DRAFT_VIDEO: &str = include_str!("../manifests/wan21-draft-video.toml");

/// The picture engine's program, as one archive.
pub const ENGINE: &str = include_str!("../manifests/sd-server.toml");

/// The voice that reads captions aloud.
pub const VOICE: &str = include_str!("../manifests/voice.toml");

/// Speech recognition, which tells when each word is heard.
pub const TIMING: &str = include_str!("../manifests/timing.toml");

/// The model that turns a picture of a thing into a 3D mesh.
pub const SHAPE: &str = include_str!("../manifests/shape.toml");

/// Parses and checks a manifest.
///
/// # Complexity
/// O(n) in the length of the text.
pub fn parse(text: &str) -> Result<Manifest, String> {
    let manifest: Manifest = toml::from_str(text).map_err(|e| e.to_string())?;
    if !is_plain_name(manifest.folder()) {
        return Err(format!(
            "`{}` is not a plain folder name",
            manifest.folder()
        ));
    }
    for file in &manifest.files {
        if !is_plain_name(&file.name) {
            return Err(format!("`{}` is not a plain file name", file.name));
        }
        let hex = |c: char| c.is_ascii_digit() || ('a'..='f').contains(&c);
        if file.sha256.len() != 64 || !file.sha256.chars().all(hex) {
            return Err(format!("`{}` has a malformed sha256", file.name));
        }
    }
    Ok(manifest)
}

/// Whether `name` stays inside the folder it is joined to.
///
/// # Complexity
/// O(n) in the length of the name.
fn is_plain_name(name: &str) -> bool {
    !matches!(name, "" | "." | "..") && !name.contains(['/', '\\'])
}

impl Manifest {
    /// The files not yet complete in `dir`, judged by their size.
    ///
    /// # Complexity
    /// O(f) in the number of files.
    pub fn missing(&self, dir: &Path) -> Vec<&ModelFile> {
        self.files
            .iter()
            .filter(|file| {
                std::fs::metadata(dir.join(&file.name)).map_or(true, |m| m.len() != file.size)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(name: &str, sha256: &str) -> String {
        format!(
            "id='a'\nname='A'\n[[file]]\nname='{name}'\nurl='http://x/y'\nsize=3\nsha256='{sha256}'\n"
        )
    }

    const HASH: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    #[test]
    fn the_shipped_manifest_is_valid() {
        let manifest = parse(Z_IMAGE_TURBO).unwrap();
        assert_eq!(manifest.id, "z-image-turbo");
        assert_eq!(manifest.files.len(), 3);
    }

    /// A manifest must never write outside the model folder.
    #[test]
    fn rejects_names_that_leave_the_folder() {
        for name in ["../x", "a/b", "/etc/passwd", "..", ""] {
            assert!(parse(&with(name, HASH)).is_err(), "{name}");
        }
        assert!(parse(&with("ok.gguf", HASH)).is_ok());
    }

    #[test]
    fn rejects_a_malformed_hash() {
        for hash in ["abc", &HASH.to_uppercase(), &"g".repeat(64)] {
            assert!(parse(&with("a", hash)).is_err(), "{hash}");
        }
    }

    #[test]
    fn the_video_manifest_is_valid() {
        let manifest = parse(WAN_DRAFT_VIDEO).unwrap();
        assert_eq!(manifest.files.len(), 4);
    }

    #[test]
    fn animation_shares_the_folder_of_draft_video() {
        let animate = parse(WAN_ANIMATE).unwrap();
        assert_eq!(animate.files.len(), 4);
        assert_eq!(animate.folder(), parse(WAN_DRAFT_VIDEO).unwrap().folder());
        let escaping = "id = \"a\"\nname = \"A\"\nfolder = \"../x\"\nfile = []\n";
        assert!(parse(escaping).is_err());
    }

    #[test]
    fn lists_files_that_are_absent_or_short() {
        let dir = std::env::temp_dir().join(format!("sanggar-manifest-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let manifest = parse(&with("a", HASH)).unwrap();
        assert_eq!(manifest.missing(&dir).len(), 1);
        std::fs::write(dir.join("a"), b"ab").unwrap();
        assert_eq!(manifest.missing(&dir).len(), 1);
        std::fs::write(dir.join("a"), b"abc").unwrap();
        assert!(manifest.missing(&dir).is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn every_shipped_manifest_is_sound() {
        for text in [
            Z_IMAGE_TURBO,
            WAN_DRAFT_VIDEO,
            WAN_ANIMATE,
            VOICE,
            TIMING,
            SHAPE,
            ENGINE,
        ] {
            assert!(parse(text).is_ok_and(|m| !m.files.is_empty()));
        }
    }
}
