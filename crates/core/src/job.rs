//! The life of one generation job.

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
}

impl Request {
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
        let side = |n: u32| (64..=2048).contains(&n) && n.is_multiple_of(16);
        if !side(self.width) || !side(self.height) {
            return Err("width and height must be multiples of 16 from 64 to 2048");
        }
        if !(1..=50).contains(&self.steps) {
            return Err("steps must be from 1 to 50");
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
}
