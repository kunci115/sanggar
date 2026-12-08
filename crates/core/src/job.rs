//! The life of one generation job.

/// An image to start from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Init {
    /// Path of the image.
    pub image: String,
    /// Path of a mask: white areas are redrawn.
    pub mask: Option<String>,
    /// How far to depart from the image, in percent.
    pub strength: u8,
}

/// A style or subject adapter applied to the model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lora {
    /// File name inside the LoRA folder.
    pub name: String,
    /// Weight in percent; 100 applies it as trained.
    pub weight: i16,
}

/// One image to generate.
#[derive(Clone, Debug)]
pub struct Request {
    /// What to draw.
    pub prompt: String,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Denoising steps.
    pub steps: u32,
    /// Noise seed.
    pub seed: i64,
    /// Image to edit instead of starting from noise.
    pub init: Option<Init>,
    /// Adapters to apply.
    pub loras: Vec<Lora>,
    /// 1 for a still image, more for a video.
    pub frames: u32,
}

/// What a request asks for; each kind has its own model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// One image.
    Still,
    /// A video from words alone.
    Video,
    /// A video that starts from a picture.
    Animation,
}

/// Pixels of a draft video.
pub const VIDEO_AREA: u64 = 832 * 480;

/// Pixels of the largest video made from a picture.
pub const ANIMATION_AREA: u64 = 1280 * 704;

/// The largest size of the same shape as `width` x `height`, on a 32-pixel grid, within
/// `area` pixels.
///
/// # Complexity
/// O(1).
pub fn fit(width: u32, height: u32, area: u64) -> (u32, u32) {
    let aspect = f64::from(width.max(1)) / f64::from(height.max(1));
    // Rounding down alone would turn 831.999… into 800.
    let grid = |side: f64| (((side + 1e-6) / 32.0).floor().max(2.0) as u32) * 32;
    let wide = (area as f64 * aspect).sqrt();
    (grid(wide), grid(wide / aspect))
}

impl Request {
    /// Which model serves this request.
    ///
    /// # Complexity
    /// O(1).
    pub fn kind(&self) -> Kind {
        match (self.frames, &self.init) {
            (1, _) => Kind::Still,
            (_, None) => Kind::Video,
            (_, Some(_)) => Kind::Animation,
        }
    }

    /// Why the engine should not be given this request, if it should not.
    ///
    /// # Complexity
    /// O(n) in the length of the prompt.
    pub fn check(&self) -> Result<(), &'static str> {
        if self.prompt.trim().is_empty() {
            return Err("the prompt is empty");
        }
        if self.prompt.chars().count() > 4000 {
            return Err("the prompt is longer than 4000 characters");
        }
        if self.frames != 1 {
            self.check_video()?;
        }
        let side = |n: u32| (64..=2048).contains(&n) && n.is_multiple_of(16);
        if !side(self.width) || !side(self.height) {
            return Err("width and height must be multiples of 16 from 64 to 2048");
        }
        if !(1..=50).contains(&self.steps) {
            return Err("steps must be from 1 to 50");
        }
        if self
            .init
            .as_ref()
            .is_some_and(|i| !(1..=100).contains(&i.strength))
        {
            return Err("strength must be above 0 and at most 1");
        }
        if self.loras.len() > 8 {
            return Err("at most 8 LoRAs");
        }
        let plain = |n: &str| n.ends_with(".safetensors") && !n.contains(['/', '\\']);
        if !self.loras.iter().all(|lora| plain(&lora.name)) {
            return Err("a LoRA is a .safetensors file name inside the LoRA folder");
        }
        if self.loras.iter().any(|l| !(-200..=200).contains(&l.weight)) {
            return Err("LoRA weights go from -2 to 2");
        }
        Ok(())
    }

    /// The limits of a video: what the models were measured and trained for.
    ///
    /// # Complexity
    /// O(1).
    fn check_video(&self) -> Result<(), &'static str> {
        let area = u64::from(self.width) * u64::from(self.height);
        let (longest, largest) = match self.kind() {
            Kind::Animation => (49, ANIMATION_AREA),
            _ => (81, VIDEO_AREA),
        };
        if !(9..=longest).contains(&self.frames) || self.frames % 4 != 1 {
            return Err(
                "a video has 9 to 81 frames (49 from a picture), one more than a multiple of 4",
            );
        }
        if area > largest {
            return Err("videos are limited to 832x480, or 1280x704 from a picture");
        }
        if self.kind() == Kind::Animation
            && !(self.width.is_multiple_of(32) && self.height.is_multiple_of(32))
        {
            return Err("a video from a picture needs sides that are multiples of 32");
        }
        if self.init.as_ref().is_some_and(|i| i.mask.is_some()) || !self.loras.is_empty() {
            return Err("videos take a prompt and, optionally, a start picture");
        }
        Ok(())
    }
}

/// Why a job failed; it decides how recovery treats it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The engine process died.
    EngineCrashed,
    /// The machine ran out of memory.
    OutOfMemory,
    /// The request itself is wrong.
    InvalidRequest,
    /// A model file could not be fetched.
    Download,
    /// The output could not be written.
    Storage,
}

/// Where a job stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Waiting for its turn.
    Queued,
    /// Checking memory and files.
    Preflight,
    /// Fetching model files.
    Downloading,
    /// Loading weights.
    Loading,
    /// Encoding the prompt.
    Encoding,
    /// Denoising.
    Sampling {
        /// Steps finished.
        step: u32,
        /// Steps planned.
        total: u32,
    },
    /// Decoding latents.
    Decoding,
    /// Writing the output.
    Saving,
    /// Finished with an output.
    Done,
    /// Stopped by an error.
    Failed(Failure),
    /// Stopped by the user.
    Cancelled,
}

impl State {
    /// Whether the job can never move again.
    ///
    /// # Complexity
    /// O(1).
    pub fn is_terminal(self) -> bool {
        matches!(self, State::Done | State::Failed(_) | State::Cancelled)
    }

    /// Whether a job in this state may move to `next`.
    ///
    /// Progress is polled, so stages may be skipped; they may never be revisited.
    ///
    /// # Complexity
    /// O(1).
    pub fn can_become(self, next: State) -> bool {
        use State::*;
        if self.is_terminal() {
            return false;
        }
        if let Sampling { step, total } = next
            && (total == 0 || step > total)
        {
            return false;
        }
        match (self, next) {
            (_, Failed(_) | Cancelled) => true,
            (Queued, _) => next == Preflight,
            (
                Sampling { step, total },
                Sampling {
                    step: next_step,
                    total: next_total,
                },
            ) => next_total == total && next_step > step,
            _ => next.rank() > self.rank(),
        }
    }

    /// Position of a state along the pipeline.
    ///
    /// # Complexity
    /// O(1).
    fn rank(self) -> u8 {
        match self {
            State::Queued => 0,
            State::Preflight => 1,
            State::Downloading => 2,
            State::Loading => 3,
            State::Encoding => 4,
            State::Sampling { .. } => 5,
            State::Decoding => 6,
            State::Saving => 7,
            State::Done | State::Failed(_) | State::Cancelled => 8,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::State::*;
    use super::*;

    const fn sampling(step: u32) -> State {
        Sampling { step, total: 8 }
    }

    #[test]
    fn follows_the_happy_path() {
        let path = [
            Queued,
            Preflight,
            Downloading,
            Loading,
            Encoding,
            sampling(0),
            sampling(1),
            sampling(8),
            Decoding,
            Saving,
            Done,
        ];
        for pair in path.windows(2) {
            assert!(pair[0].can_become(pair[1]), "{pair:?}");
        }
    }

    #[test]
    fn skips_download_when_the_files_are_present() {
        assert!(Preflight.can_become(Loading));
    }

    #[test]
    fn sampling_only_moves_forward_within_its_plan() {
        assert!(!sampling(3).can_become(sampling(3)));
        assert!(!sampling(3).can_become(sampling(2)));
        assert!(!sampling(3).can_become(sampling(9)));
        assert!(!sampling(3).can_become(Sampling { step: 4, total: 20 }));
        assert!(!Encoding.can_become(sampling(9)));
        assert!(!Encoding.can_become(Sampling { step: 0, total: 0 }));
    }

    /// Recorded from `sd-server` da1c031: polling never saw step 0 or the last step.
    #[test]
    fn accepts_the_gaps_of_a_polled_engine() {
        let trace = [
            Preflight,
            Loading,
            sampling(1),
            sampling(7),
            Decoding,
            Saving,
            Done,
        ];
        for pair in trace.windows(2) {
            assert!(pair[0].can_become(pair[1]), "{pair:?}");
        }
        assert!(sampling(7).can_become(Done));
    }

    /// The same engine reports `loading` again after sampling, to fetch the VAE.
    #[test]
    fn never_goes_backwards() {
        assert!(!sampling(7).can_become(Loading));
        assert!(!Decoding.can_become(sampling(8)));
        assert!(!Saving.can_become(Preflight));
        assert!(!Loading.can_become(Loading));
    }

    #[test]
    fn a_job_starts_only_through_preflight() {
        for state in [Loading, sampling(1), Done] {
            assert!(!Queued.can_become(state), "{state:?}");
        }
    }

    #[test]
    fn any_live_job_can_fail_or_be_cancelled() {
        for state in [Queued, Preflight, Loading, sampling(2), Saving] {
            assert!(state.can_become(Cancelled), "{state:?}");
            assert!(state.can_become(Failed(Failure::OutOfMemory)), "{state:?}");
        }
    }

    #[test]
    fn terminal_states_are_final() {
        for state in [Done, Cancelled, Failed(Failure::Download)] {
            assert!(state.is_terminal());
            assert!(!state.can_become(Queued));
            assert!(!state.can_become(Cancelled));
        }
        assert!(!Queued.is_terminal());
    }

    fn asked(prompt: &str, width: u32, height: u32, steps: u32) -> Request {
        Request {
            prompt: prompt.into(),
            width,
            height,
            steps,
            seed: 1,
            init: None,
            loras: Vec::new(),
            frames: 1,
        }
    }

    #[test]
    fn accepts_ordinary_requests() {
        assert_eq!(asked("a cat", 512, 512, 8).check(), Ok(()));
        assert_eq!(asked("a cat", 1344, 768, 1).check(), Ok(()));
    }

    #[test]
    fn refuses_what_would_waste_or_crash_the_engine() {
        let refused = [
            asked("  ", 512, 512, 8),
            asked(&"a".repeat(4001), 512, 512, 8),
            asked("a", 500, 512, 8),
            asked("a", 512, 32, 8),
            asked("a", 4096, 512, 8),
            asked("a", 512, 512, 0),
            asked("a", 512, 512, 51),
        ];
        for request in refused {
            assert!(
                request.check().is_err(),
                "{}x{}",
                request.width,
                request.height
            );
        }
    }

    fn edited(strength: u8) -> Request {
        let mut request = asked("a", 512, 512, 8);
        request.init = Some(Init {
            image: "/i.png".into(),
            mask: None,
            strength,
        });
        request
    }

    fn adapted(name: &str, weight: i16, count: usize) -> Request {
        let mut request = asked("a", 512, 512, 8);
        let lora = Lora {
            name: name.into(),
            weight,
        };
        request.loras = vec![lora; count];
        request
    }

    #[test]
    fn limits_how_far_an_edit_goes() {
        assert_eq!(edited(1).check(), Ok(()));
        assert_eq!(edited(100).check(), Ok(()));
        assert!(edited(0).check().is_err());
        assert!(edited(101).check().is_err());
    }

    #[test]
    fn accepts_only_adapters_from_the_lora_folder() {
        assert_eq!(adapted("style.safetensors", 80, 2).check(), Ok(()));
        for request in [
            adapted("../x.safetensors", 100, 1),
            adapted("a/b.safetensors", 100, 1),
            adapted("x.ckpt", 100, 1),
            adapted("x.safetensors", 201, 1),
            adapted("x.safetensors", 100, 9),
        ] {
            assert!(request.check().is_err(), "{:?}", request.loras.first());
        }
    }

    fn video(width: u32, height: u32, frames: u32) -> Request {
        let mut request = asked("a", width, height, 4);
        request.frames = frames;
        request
    }

    #[test]
    fn limits_videos_to_what_a_16_gib_machine_finishes() {
        assert_eq!(video(832, 480, 49).check(), Ok(()));
        assert_eq!(video(480, 832, 81).check(), Ok(()));
        for request in [
            video(832, 480, 0),
            video(832, 480, 48),
            video(832, 480, 85),
            video(1280, 720, 49),
        ] {
            assert!(request.check().is_err(), "{}", request.frames);
        }
        let mut adapted = video(832, 480, 49);
        adapted.loras = adapted_loras();
        assert!(adapted.check().is_err());
    }

    fn animation(width: u32, height: u32, frames: u32) -> Request {
        let mut request = video(width, height, frames);
        request.init = Some(Init {
            image: "a.png".into(),
            mask: None,
            strength: 50,
        });
        request
    }

    #[test]
    fn tells_stills_videos_and_animations_apart() {
        assert_eq!(video(832, 480, 1).kind(), Kind::Still);
        assert_eq!(video(832, 480, 49).kind(), Kind::Video);
        assert_eq!(animation(832, 480, 49).kind(), Kind::Animation);
    }

    #[test]
    fn animates_a_picture_up_to_what_was_measured() {
        assert_eq!(animation(832, 480, 49).check(), Ok(()));
        assert_eq!(animation(1280, 704, 49).check(), Ok(()));
        for request in [
            animation(1280, 704, 53),
            animation(1312, 704, 49),
            animation(848, 480, 49),
        ] {
            assert!(
                request.check().is_err(),
                "{}x{}",
                request.width,
                request.height
            );
        }
        let mut masked = animation(832, 480, 49);
        masked
            .init
            .iter_mut()
            .for_each(|i| i.mask = Some("m.png".into()));
        assert!(masked.check().is_err());
    }

    #[test]
    fn keeps_the_shape_of_the_picture_when_choosing_a_video_size() {
        assert_eq!(fit(832, 480, 832 * 480), (832, 480));
        assert_eq!(fit(1024, 1024, 832 * 480), (608, 608));
        assert_eq!(fit(512, 512, 832 * 480), (608, 608));
        assert_eq!(fit(1280, 704, 832 * 480), (832, 448));
    }

    fn adapted_loras() -> Vec<Lora> {
        vec![Lora {
            name: "s.safetensors".into(),
            weight: 100,
        }]
    }
}
