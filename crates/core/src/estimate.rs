//! How long a job will take, learned from the jobs already done.

/// One finished job.
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    /// Width times height.
    pub pixels: u64,
    /// Sampling steps asked for.
    pub steps: u32,
    /// Wall-clock seconds from start to end.
    pub seconds: f64,
}

/// Expected seconds for a job of this size, or `None` without history.
///
/// Jobs of the same size and step count answer directly; otherwise the time per pixel and
/// step is carried over. The median ignores the odd cold or swapping run.
///
/// # Complexity
/// O(n log n) in the number of samples.
pub fn estimate(history: &[Sample], pixels: u64, steps: u32) -> Option<f64> {
    let same = history
        .iter()
        .filter(|s| s.pixels == pixels && s.steps == steps)
        .map(|s| s.seconds);
    median(same.collect()).or_else(|| {
        let work = pixels as f64 * f64::from(steps);
        let rates = history
            .iter()
            .filter(|s| s.pixels > 0 && s.steps > 0)
            .map(|s| s.seconds / (s.pixels as f64 * f64::from(s.steps)));
        median(rates.collect()).map(|rate| rate * work)
    })
}

/// The middle value, or the mean of the two middle values.
///
/// # Complexity
/// O(n log n).
fn median(mut values: Vec<f64>) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    let middle = values.len() / 2;
    let upper = *values.get(middle)?;
    if values.len() % 2 == 1 {
        return Some(upper);
    }
    values
        .get(middle.checked_sub(1)?)
        .map(|lower| f64::midpoint(*lower, upper))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SMALL: u64 = 512 * 512;
    const LARGE: u64 = 1024 * 1024;

    fn sample(pixels: u64, steps: u32, seconds: f64) -> Sample {
        Sample {
            pixels,
            steps,
            seconds,
        }
    }

    #[test]
    fn knows_nothing_without_history() {
        assert_eq!(estimate(&[], SMALL, 8), None);
    }

    /// A single cold or swapping run must not skew the answer.
    #[test]
    fn takes_the_median_of_jobs_of_the_same_size() {
        let history = [
            sample(SMALL, 8, 30.0),
            sample(SMALL, 8, 29.0),
            sample(SMALL, 8, 274.0),
            sample(LARGE, 8, 130.0),
        ];
        assert_eq!(estimate(&history, SMALL, 8), Some(30.0));
        assert_eq!(estimate(&history, LARGE, 8), Some(130.0));
    }

    #[test]
    fn scales_by_pixels_and_steps_for_a_new_size() {
        let history = [sample(SMALL, 8, 30.0)];
        assert_eq!(estimate(&history, LARGE, 8), Some(120.0));
        assert_eq!(estimate(&history, SMALL, 4), Some(15.0));
    }
}
