//! Videos handed out at the size asked for.

use std::path::{Path, PathBuf};

use crate::studio::Error;
use crate::tools::Tools;

/// The sizes offered, named by the shorter side.
pub const SIZES: [u32; 2] = [720, 1080];

/// `source` as an MP4 with the shorter side `short`, kept in `folder` as `name` for next time.
///
/// # Complexity
/// O(1) when already made, else O(f p) for f frames of p pixels.
pub fn resized(
    tools: &dyn Tools,
    source: &Path,
    folder: &Path,
    name: &str,
    short: u32,
    smooth: bool,
) -> Result<PathBuf, Error> {
    if !SIZES.contains(&short) {
        return Err(Error::Invalid("the size must be 720 or 1080".to_owned()));
    }
    let kind = if smooth { "-smooth" } else { "" };
    let out = folder.join(format!("{name}-{short}{kind}.mp4"));
    if out.is_file() {
        return Ok(out);
    }
    std::fs::create_dir_all(folder).map_err(|e| Error::Storage(e.to_string()))?;
    // Two requests may arrive together, so each writes its own file and then names it.
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    let part = folder.join(format!("{name}-{short}-{stamp}.part"));
    let made = tools
        .resize(source, short, smooth, &part)
        .map_err(Error::Storage)
        .and_then(|()| std::fs::rename(&part, &out).map_err(|e| Error::Storage(e.to_string())));
    if made.is_err() {
        // What is left of a failed attempt is of no use; it may not even exist.
        let _ = std::fs::remove_file(&part);
    }
    made.map(|()| out)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::sync::Mutex;

    use sanggar_ad::raster::Picture;

    use super::*;
    use crate::tools::{Encoder, export_args};

    #[derive(Default)]
    struct Counting(Mutex<Vec<(u32, bool)>>);

    impl Tools for Counting {
        fn cut(&self, _: &Path, _: &Path) -> Result<(), String> {
            Err("not here".into())
        }
        fn clip(&self, _: &Path, _: (u32, u32)) -> Result<Vec<Picture>, String> {
            Err("not here".into())
        }
        fn encoder(
            &self,
            _: (u32, u32),
            _: u32,
            _: &Path,
            _: &Path,
        ) -> Result<Box<dyn Encoder>, String> {
            Err("not here".into())
        }
        fn narrate(&self, _: &str, _: &str, _: &Path, _: &Path) -> Result<(), String> {
            Err("not here".into())
        }
        fn resize(&self, _: &Path, short: u32, smooth: bool, out: &Path) -> Result<(), String> {
            self.0.lock().unwrap().push((short, smooth));
            std::fs::write(out, b"mp4").map_err(|e| e.to_string())
        }
    }

    #[test]
    fn a_size_is_made_once_and_then_reused() {
        let folder = std::env::temp_dir().join(format!("sanggar-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let tools = Counting::default();
        let source = Path::new("clip.webm");
        let make = |short, smooth| resized(&tools, source, &folder, "7", short, smooth).unwrap();
        let first = make(1080, false);
        assert_eq!(std::fs::read(&first).unwrap(), b"mp4");
        assert_eq!(make(1080, false), first);
        assert_ne!(make(720, false), first);
        assert_ne!(make(1080, true), first);
        assert_eq!(
            *tools.0.lock().unwrap(),
            vec![(1080, false), (720, false), (1080, true)]
        );
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn only_the_offered_sizes_are_made() {
        let tools = Counting::default();
        for short in [0, 64, 4320] {
            let asked = resized(&tools, Path::new("a"), Path::new("b"), "1", short, false);
            assert!(matches!(asked, Err(Error::Invalid(_))), "{short}");
        }
        assert!(tools.0.lock().unwrap().is_empty());
    }

    #[test]
    fn smoother_motion_adds_the_frames_in_between() {
        let line = |smooth| export_args(Path::new("a"), 720, smooth, Path::new("b")).join(" ");
        assert!(line(true).contains("minterpolate=fps=48"), "{}", line(true));
        assert!(!line(false).contains("minterpolate"), "{}", line(false));
    }

    #[test]
    fn the_shorter_side_gets_the_size_asked_for() {
        let args = export_args(Path::new("in.webm"), 1080, false, Path::new("out.part"));
        let line = args.join(" ");
        assert!(line.contains("-i in.webm"), "{line}");
        assert!(line.contains("if(lt(iw,ih),1080,-2)"), "{line}");
        assert!(line.contains("if(lt(iw,ih),-2,1080)"), "{line}");
        assert!(line.ends_with("-f mp4 out.part"), "{line}");
    }
}
