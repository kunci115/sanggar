//! One description of a clip, from which both the local request and the ElevenLabs request are
//! made, so the two are the same ask and only the engine differs.

use sanggar_core::realism::grounded;
use serde_json::{Value, json};

use crate::elevenclip::Clip;

/// Frames a second of a local clip.
const LOCAL_FPS: u32 = 24;

/// The most frames the local video model makes in one clip.
const LOCAL_MOST_FRAMES: u32 = 49;

/// What a clip is, whoever makes it.
#[derive(Debug, Clone, PartialEq)]
pub struct ClipSpec {
    /// What the first picture shows.
    pub prompt: String,
    /// What moves, said of the picture.
    pub motion: String,
    /// How long it should be, in seconds; the local model makes at most 2.
    pub seconds: u32,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// The seed both engines are given.
    pub seed: u32,
}

impl ClipSpec {
    /// The aspect ratio the cloud service takes: `9:16` for upright, `16:9` for wide, `1:1`.
    ///
    /// # Complexity
    /// O(1).
    #[must_use]
    pub fn aspect(&self) -> &'static str {
        match self.height.cmp(&self.width) {
            std::cmp::Ordering::Greater => "9:16",
            std::cmp::Ordering::Less => "16:9",
            std::cmp::Ordering::Equal => "1:1",
        }
    }

    /// The local request for the first picture.
    ///
    /// # Complexity
    /// O(1).
    #[must_use]
    pub fn local_still(&self) -> Value {
        json!({
            "prompt": grounded(&self.prompt),
            "width": self.width,
            "height": self.height,
            "seed": self.seed,
        })
    }

    /// The local request that sets the picture of job `still` in motion.
    ///
    /// # Complexity
    /// O(1).
    #[must_use]
    pub fn local_motion(&self, still: u32) -> Value {
        let frames = (self.seconds * LOCAL_FPS + 1).min(LOCAL_MOST_FRAMES);
        json!({
            "prompt": grounded(&self.motion),
            "init_job": still,
            "frames": frames,
            "width": self.width,
            "height": self.height,
            "seed": self.seed,
        })
    }

    /// The cloud clip and its prompt, with the same realism rules the local request carries: the same picture as the first frame, the same motion, the
    /// same ratio and seed. The service makes at least 4 s, so the result is cut to `seconds`.
    ///
    /// # Complexity
    /// O(1).
    #[must_use]
    pub fn cloud(&self) -> (Clip, String) {
        let clip = Clip {
            seconds: if self.seconds <= 4 {
                4
            } else if self.seconds <= 6 {
                6
            } else {
                8
            },
            aspect: self.aspect().to_owned(),
            seed: Some(self.seed),
            // Veo refuses to run without its own rewriting of the prompt, so this cannot be
            // switched off; it is a step of the cloud pipeline that the local one lacks.
            enhance: true,
            ..Clip::default()
        };
        (clip, grounded(&self.motion))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> ClipSpec {
        ClipSpec {
            prompt: "a woman on a bench".to_owned(),
            motion: "she chews gum slowly".to_owned(),
            seconds: 2,
            width: 704,
            height: 1280,
            seed: 42,
        }
    }

    #[test]
    fn both_engines_get_the_same_ratio_seed_and_motion() {
        let spec = spec();
        let (clip, motion) = spec.cloud();
        let local = spec.local_motion(7);
        assert_eq!(local["prompt"], motion.as_str());
        assert_eq!(local["seed"], 42);
        assert_eq!(clip.seed, Some(42));
        assert!(
            clip.enhance,
            "Veo always rewrites the prompt and cannot be told not to"
        );
        assert_eq!(clip.aspect, "9:16");
        assert_eq!(spec.local_still()["width"], local["width"]);
        assert_eq!(local["init_job"], 7);
    }

    #[test]
    fn the_local_clip_never_asks_for_more_frames_than_the_model_makes() {
        let long = ClipSpec {
            seconds: 8,
            ..spec()
        };
        assert_eq!(long.local_motion(1)["frames"], 49);
        assert_eq!(spec().local_motion(1)["frames"], 49);
        let (clip, _) = long.cloud();
        assert_eq!(clip.seconds, 8);
        assert_eq!(spec().cloud().0.seconds, 4);
    }
}
