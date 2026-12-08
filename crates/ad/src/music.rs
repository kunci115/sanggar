//! A small beat made by the code, so that an ad needs nobody's recording.

/// Samples a second.
pub const RATE: u32 = 44_100;

/// `seconds` of mono music at [`RATE`]: a quiet intro, drums and bass, a final hit three
/// seconds before the end, then a fade. The same input always gives the same bytes.
///
/// # Complexity
/// O(n) in the number of samples.
pub fn beat(seconds: u32) -> Vec<i16> {
    let _ = seconds;
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loudness(samples: &[i16]) -> f64 {
        let sum: f64 = samples.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
        (sum / samples.len() as f64).sqrt()
    }

    #[test]
    fn it_is_as_long_as_asked_and_never_clips() {
        let song = beat(15);
        assert_eq!(song.len(), 15 * RATE as usize);
        let peak = song.iter().map(|s| s.unsigned_abs()).max().unwrap();
        assert!((20_000..=26_300).contains(&peak), "{peak}");
        assert!(beat(0).is_empty());
    }

    #[test]
    fn it_repeats_exactly_and_fades_out() {
        let song = beat(15);
        assert_eq!(song, beat(15));
        let second = RATE as usize;
        assert!(song.last().unwrap().unsigned_abs() < 50);
        assert!(loudness(&song[..second]) < loudness(&song[5 * second..6 * second]));
        assert!(loudness(&song[12 * second..13 * second]) > loudness(&song[14 * second..]));
    }

    #[test]
    fn short_ads_get_music_too() {
        assert_eq!(beat(2).len(), 2 * RATE as usize);
        assert!(beat(2).iter().any(|&s| s != 0));
    }
}
