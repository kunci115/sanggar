//! Product ads: projects kept as files, rendered on their own thread.
//!
//! Photos are cut out once. What is composited is always the cutout with its patches hidden
//! and its dust removed, never the original photo.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use sanggar_ad::product::Patch;
use serde::{Deserialize, Serialize};

use crate::tools::Tools;

/// One product photo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Photo {
    /// Number of its files in the project.
    pub id: u32,
    /// Areas to turn unreadable, in fractions of the cutout.
    #[serde(default)]
    pub patches: Vec<Patch>,
    /// Whether to remove dust.
    #[serde(default)]
    pub clean: bool,
    /// The person has looked at it and it may be published.
    #[serde(default)]
    pub checked: bool,
}

/// A project.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ad {
    /// Name shown in the list.
    pub name: String,
    /// The product photos, front first.
    #[serde(default)]
    pub photos: Vec<Photo>,
    /// Jobs that drew candidate scenes.
    #[serde(default)]
    pub backgrounds: Vec<u64>,
    /// The chosen one.
    #[serde(default)]
    pub background: Option<u64>,
    /// The job that animated the chosen scene.
    #[serde(default)]
    pub animation: Option<u64>,
    /// Where the product's foot stands, in fractions of the scene.
    pub anchor: (f32, f32),
    /// The product's height as a share of the scene's.
    pub tall: f32,
    /// Lines of text for each shot.
    #[serde(default)]
    pub captions: Vec<Vec<String>>,
}

/// Why something about an ad was refused.
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// No such project or photo.
    Missing,
    /// What was asked does not make sense.
    Invalid(String),
    /// Another ad is being rendered.
    Busy,
    /// A needed program is absent or failed.
    Tool(String),
    /// The files could not be read or written.
    Storage(String),
}

/// How a render stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Render {
    /// Frames done out of all.
    Working(u32, u32),
    /// The video is ready.
    Done,
    /// It stopped.
    Failed(String),
}

/// What a render is given besides the project.
pub struct Material {
    /// The chosen scene, a PNG.
    pub scene: PathBuf,
    /// Its animation, when there is one.
    pub clip: Option<PathBuf>,
    /// A transparent PNG per shot, where it has text.
    pub captions: Vec<Option<Vec<u8>>>,
}

/// The ads under one folder.
pub struct Ads {
    root: PathBuf,
    tools: Arc<dyn Tools>,
    master: (u32, u32),
    output: (u32, u32),
}

impl Ads {
    /// Ads kept under `root`, composed at `master` and rendered at `output` pixels.
    ///
    /// # Complexity
    /// O(1).
    pub fn new(root: &Path, tools: Arc<dyn Tools>, master: (u32, u32), output: (u32, u32)) -> Self {
        Self {
            root: root.to_path_buf(),
            tools,
            master,
            output,
        }
    }

    /// A new empty project; its number.
    ///
    /// # Complexity
    /// O(n) projects.
    pub fn create(&self, name: &str) -> Result<u32, Error> {
        let _ = (name, &self.root);
        Err(Error::Missing)
    }

    /// Every project's number and name, newest first.
    ///
    /// # Complexity
    /// O(n log n) projects.
    pub fn list(&self) -> Result<Vec<(u32, String)>, Error> {
        Err(Error::Missing)
    }

    /// One project.
    ///
    /// # Complexity
    /// O(s) in its size.
    pub fn get(&self, id: u32) -> Result<Ad, Error> {
        let _ = id;
        Err(Error::Missing)
    }

    /// Replaces a project's settings. Photos can be reordered, not invented.
    ///
    /// # Complexity
    /// O(s log s) in its size.
    pub fn save(&self, id: u32, ad: &Ad) -> Result<(), Error> {
        let _ = (id, ad);
        Err(Error::Missing)
    }

    /// Cuts the product out of a photo and adds it.
    ///
    /// # Complexity
    /// O(b) in the photo's bytes, plus the cutter's work.
    pub fn add_photo(&self, id: u32, bytes: &[u8]) -> Result<Ad, Error> {
        let _ = (id, bytes, &self.tools);
        Err(Error::Missing)
    }

    /// The cutout of a photo as it will appear in the ad.
    ///
    /// # Complexity
    /// O(p) pixels.
    pub fn photo(&self, id: u32, photo: u32) -> Result<Vec<u8>, Error> {
        let _ = (id, photo);
        Err(Error::Missing)
    }

    /// One frame from the middle of shot `shot`, as a PNG.
    ///
    /// # Complexity
    /// O(p) pixels.
    pub fn preview(&self, id: u32, scene: &Path, shot: usize) -> Result<Vec<u8>, Error> {
        let _ = (id, scene, shot, self.master, self.output);
        Err(Error::Missing)
    }

    /// Starts rendering on another thread.
    ///
    /// # Complexity
    /// O(s) to check the project; the render itself is O(f p).
    pub fn render(&self, id: u32, material: Material) -> Result<(), Error> {
        let _ = (id, material);
        Err(Error::Missing)
    }

    /// How the last render of a project stands.
    ///
    /// # Complexity
    /// O(log n).
    pub fn rendering(&self, id: u32) -> Option<Render> {
        let _ = id;
        None
    }

    /// The finished video, if any.
    ///
    /// # Complexity
    /// O(1).
    pub fn video(&self, id: u32) -> Option<PathBuf> {
        let _ = id;
        None
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::Duration;

    use sanggar_ad::raster::Picture;
    use sanggar_media::picture;

    use super::*;
    use crate::tools::Encoder;

    /// What the fake programs saw.
    #[derive(Default)]
    struct Seen {
        cut: Vec<Vec<u8>>,
        frames: u32,
        sound: u64,
    }

    struct Fake {
        seen: Arc<Mutex<Seen>>,
        breaks: bool,
    }

    struct Sink(Arc<Mutex<Seen>>, PathBuf, bool);

    impl Encoder for Sink {
        fn frame(&mut self, rgba: &[u8]) -> Result<(), String> {
            assert_eq!(rgba.len(), 18 * 32 * 4);
            if self.2 {
                return Err("no space".into());
            }
            self.0.lock().unwrap().frames += 1;
            Ok(())
        }
        fn finish(self: Box<Self>) -> Result<(), String> {
            std::fs::write(&self.1, b"mp4").map_err(|e| e.to_string())
        }
    }

    impl Tools for Fake {
        fn cut(&self, photo: &Path, out: &Path) -> Result<(), String> {
            let bytes = std::fs::read(photo).map_err(|e| e.to_string())?;
            self.seen.lock().unwrap().cut.push(bytes);
            let white = Picture::filled(10, 20, [250, 250, 250, 255]);
            let png = picture::encode(10, 20, white.data())?;
            std::fs::write(out, png).map_err(|e| e.to_string())
        }
        fn clip(&self, _: &Path, size: (u32, u32)) -> Result<Vec<Picture>, String> {
            Ok(vec![Picture::filled(size.0, size.1, [1, 2, 3, 255])])
        }
        fn encoder(
            &self,
            _: (u32, u32),
            _: u32,
            sound: &Path,
            out: &Path,
        ) -> Result<Box<dyn Encoder>, String> {
            self.seen.lock().unwrap().sound =
                std::fs::metadata(sound).map_err(|e| e.to_string())?.len();
            Ok(Box::new(Sink(
                self.seen.clone(),
                out.to_path_buf(),
                self.breaks,
            )))
        }
    }

    struct Bench {
        folder: PathBuf,
        ads: Ads,
        seen: Arc<Mutex<Seen>>,
    }

    fn bench(name: &str, breaks: bool) -> Bench {
        let folder =
            std::env::temp_dir().join(format!("sanggar-ads-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let seen = Arc::new(Mutex::new(Seen::default()));
        let tools = Arc::new(Fake {
            seen: seen.clone(),
            breaks,
        });
        let ads = Ads::new(&folder.join("ads"), tools, (36, 64), (18, 32));
        std::fs::create_dir_all(&folder).unwrap();
        let grey = picture::encode(9, 16, &[90, 90, 90, 255].repeat(9 * 16)).unwrap();
        std::fs::write(folder.join("scene.png"), grey).unwrap();
        Bench { folder, ads, seen }
    }

    impl Bench {
        fn material(&self) -> Material {
            Material {
                scene: self.folder.join("scene.png"),
                clip: Some(self.folder.join("clip.webm")),
                captions: Vec::new(),
            }
        }

        fn checked(&self) -> u32 {
            let id = self.ads.create("oli").unwrap();
            let mut ad = self.ads.add_photo(id, b"\x89PNG photo").unwrap();
            ad.photos[0].checked = true;
            self.ads.save(id, &ad).unwrap();
            id
        }

        fn wait(&self, id: u32) -> Render {
            for _ in 0..2000 {
                match self.ads.rendering(id) {
                    Some(Render::Working(..)) | None => {
                        std::thread::sleep(Duration::from_millis(10))
                    }
                    Some(end) => return end,
                }
            }
            panic!("the render never ended");
        }
    }

    #[test]
    fn a_project_survives_and_is_listed_newest_first() {
        let bench = bench("list", false);
        let first = bench.ads.create("satu").unwrap();
        let second = bench.ads.create("dua").unwrap();
        assert_eq!(
            bench.ads.list().unwrap(),
            vec![(second, "dua".into()), (first, "satu".into())]
        );
        let mut ad = bench.ads.get(first).unwrap();
        ad.background = Some(7);
        bench.ads.save(first, &ad).unwrap();
        assert_eq!(bench.ads.get(first).unwrap(), ad);
        assert_eq!(bench.ads.get(99), Err(Error::Missing));
    }

    #[test]
    fn settings_that_make_no_sense_are_refused() {
        let bench = bench("invalid", false);
        let id = bench.checked();
        let good = bench.ads.get(id).unwrap();
        let broken = [
            Ad {
                anchor: (1.5, 0.5),
                ..good.clone()
            },
            Ad {
                tall: 0.0,
                ..good.clone()
            },
            Ad {
                name: "x".repeat(200),
                ..good.clone()
            },
            Ad {
                captions: vec![vec!["a".repeat(100)]],
                ..good.clone()
            },
            Ad {
                photos: vec![Photo {
                    id: 42,
                    ..good.photos[0].clone()
                }],
                ..good.clone()
            },
        ];
        for ad in broken {
            assert!(
                matches!(bench.ads.save(id, &ad), Err(Error::Invalid(_))),
                "{ad:?}"
            );
        }
    }

    #[test]
    fn a_photo_is_cut_and_shown_with_its_patch_hidden() {
        let bench = bench("photo", false);
        let id = bench.ads.create("oli").unwrap();
        assert!(matches!(
            bench.ads.add_photo(id, b"text"),
            Err(Error::Invalid(_))
        ));
        let mut ad = bench.ads.add_photo(id, b"\xff\xd8\xff jpeg").unwrap();
        assert_eq!(
            bench.seen.lock().unwrap().cut,
            vec![b"\xff\xd8\xff jpeg".to_vec()]
        );
        assert!(!ad.photos[0].checked);
        let plain = picture::decode(&bench.ads.photo(id, ad.photos[0].id).unwrap()).unwrap();
        assert_eq!((plain.width, plain.height), (10, 20));
        ad.photos[0].patches = vec![[0.0, 0.0, 1.0, 0.5]];
        bench.ads.save(id, &ad).unwrap();
        assert!(bench.ads.photo(id, ad.photos[0].id).is_ok());
        assert_eq!(bench.ads.photo(id, 9), Err(Error::Missing));
    }

    #[test]
    fn nothing_is_rendered_before_every_photo_is_checked() {
        let bench = bench("unchecked", false);
        let id = bench.ads.create("oli").unwrap();
        assert!(matches!(
            bench.ads.render(id, bench.material()),
            Err(Error::Invalid(_))
        ));
        bench.ads.add_photo(id, b"\x89PNG photo").unwrap();
        assert!(matches!(
            bench.ads.render(id, bench.material()),
            Err(Error::Invalid(_))
        ));
        assert_eq!(bench.ads.video(id), None);
    }

    #[test]
    fn a_checked_project_renders_fifteen_seconds_with_music() {
        let bench = bench("render", false);
        let id = bench.checked();
        let png = bench
            .ads
            .preview(id, &bench.folder.join("scene.png"), 1)
            .unwrap();
        assert_eq!(picture::decode(&png).unwrap().width, 18);
        bench.ads.render(id, bench.material()).unwrap();
        assert_eq!(bench.wait(id), Render::Done);
        assert_eq!(bench.seen.lock().unwrap().frames, 360);
        assert_eq!(bench.seen.lock().unwrap().sound, 44 + 15 * 44_100 * 2);
        assert_eq!(std::fs::read(bench.ads.video(id).unwrap()).unwrap(), b"mp4");
    }

    #[test]
    fn a_failed_render_says_why_and_leaves_no_video() {
        let bench = bench("broken", true);
        let id = bench.checked();
        bench.ads.render(id, bench.material()).unwrap();
        assert_eq!(bench.wait(id), Render::Failed("no space".into()));
        assert_eq!(bench.ads.video(id), None);
    }
}
