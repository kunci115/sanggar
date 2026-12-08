//! A small beat made by the code, so that an ad needs nobody's recording.

/// Samples a second.
pub const RATE: u32 = 44_100;

/// `seconds` of mono music at [`RATE`]: a quiet intro, drums and bass, a final hit three
/// seconds before the end, then a fade. The same input always gives the same bytes.
///
/// # Complexity
/// O(n) in the number of samples.
pub fn beat(seconds: u32) -> Vec<i16> {
    let length = seconds as usize * RATE as usize;
    let mut song = vec![0.0f32; length];
    let mut noise = Noise(0x9E37_79B9);
    let kick = voice(0.28, |t| {
        sine(48.0 * t + 110.0 * (1.0 - (-t * 30.0).exp()) / 30.0) * (-t * 14.0).exp()
    });
    let snare = voice(0.2, |t| {
        (noise.crackle() * 0.6 + sine(185.0 * t) * 0.5) * (-t * 22.0).exp()
    });
    let hat = voice(0.05, |t| noise.crackle() * (-t * 90.0).exp());
    let low = |pitch: f32, seconds: f32| {
        voice(seconds, |t| {
            let saw: f32 = (1..=8).map(|m| sine(pitch * m as f32 * t) / m as f32).sum();
            (saw * 1.8).tanh() * (t * 200.0).min(1.0) * (-t * 3.5).exp()
        })
    };
    // E, E, G, D, four beats each, two beats a second.
    let roots = [41.2f32, 41.2, 49.0, 36.7];
    let hit_at = seconds.saturating_sub(3) as f32;
    let beats = if seconds > 3 {
        (hit_at * 2.0) as usize
    } else {
        seconds as usize * 2
    };
    for (beat, &root) in (0..beats).zip(roots.iter().flat_map(|r| [r; 4]).cycle()) {
        let at = beat as f32 * 0.5;
        place(&mut song, at, &hat, 0.07);
        place(&mut song, at + 0.25, &hat, 0.12);
        if beat < 4 {
            place(&mut song, at, &low(root, 0.45), 0.12);
            continue;
        }
        place(&mut song, at, &kick, 0.9);
        if beat % 2 == 1 {
            place(&mut song, at, &snare, 0.35);
        }
        place(&mut song, at, &low(root, 0.24), 0.22);
        place(&mut song, at + 0.25, &low(root * 2.0, 0.2), 0.14);
    }
    if seconds > 3 {
        let hit = voice(3.0, |t| {
            let chord: f32 = [82.4, 123.5, 164.8, 246.9]
                .iter()
                .map(|f| sine(f * t))
                .sum();
            chord / 4.0 * (-t * 1.3).exp()
        });
        place(&mut song, hit_at, &hit, 0.8);
        place(&mut song, hit_at, &kick, 1.0);
        place(&mut song, hit_at, &snare, 0.4);
    }
    let peak = song.iter().fold(f32::EPSILON, |peak, s| peak.max(s.abs()));
    let fade = 0.6 * RATE as f32;
    song.iter()
        .enumerate()
        .map(|(i, s)| {
            let left = (length - 1 - i) as f32 / fade;
            (s / peak * 0.8 * left.min(1.0) * 32_767.0) as i16
        })
        .collect()
}

/// Repeatable white noise (xorshift).
struct Noise(u32);

impl Noise {
    /// The difference of two samples, which leaves mostly the high end.
    ///
    /// # Complexity
    /// O(1).
    fn crackle(&mut self) -> f32 {
        let before = self.0;
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 as f32 - before as f32) / u32::MAX as f32 * 2.0
    }
}

/// A sine of `turns` whole waves.
///
/// # Complexity
/// O(1).
fn sine(turns: f32) -> f32 {
    (std::f32::consts::TAU * turns).sin()
}

/// `seconds` of a sound given as a function of time.
///
/// # Complexity
/// O(n) samples, each costing one call.
fn voice(seconds: f32, mut at: impl FnMut(f32) -> f32) -> Vec<f32> {
    let count = (seconds * RATE as f32) as usize;
    (0..count).map(|i| at(i as f32 / RATE as f32)).collect()
}

/// Adds a sound into the song at `seconds`, cut off at its end.
///
/// # Complexity
/// O(n) in the length of the sound.
fn place(song: &mut [f32], seconds: f32, sound: &[f32], gain: f32) {
    let start = (seconds * RATE as f32) as usize;
    for (slot, value) in song.iter_mut().skip(start).zip(sound) {
        *slot += value * gain;
    }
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
