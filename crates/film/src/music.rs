//! A quiet ambient bed made in code, so the film has music without any licence: soft pads that
//! move through four chords, and a light plucked arpeggio on top. The same seconds always give
//! the same samples.

use std::f64::consts::TAU;

/// Samples per second of the bed.
pub const RATE: u32 = 44_100;

/// Seconds each chord lasts before the next fades in.
const CHORD_SECONDS: f64 = 6.0;

/// Frequencies (Hz) of the chord tones: A minor, F, C, G, each with its root an octave down.
const CHORDS: [[f64; 4]; 4] = [
    [110.0, 220.0, 261.63, 329.63],
    [87.31, 174.61, 220.0, 261.63],
    [130.81, 261.63, 329.63, 392.0],
    [98.0, 196.0, 246.94, 293.66],
];

/// Weight of a raised-cosine window of length `len` at `t` seconds after its start.
///
/// # Complexity
/// O(1).
fn hann(t: f64, len: f64) -> f64 {
    if (0.0..len).contains(&t) {
        0.5 - 0.5 * (TAU * t / len).cos()
    } else {
        0.0
    }
}

/// The value of the bed at time `t`, between -1 and 1 and never above about 0.5.
///
/// # Complexity
/// O(1).
fn at(t: f64) -> f64 {
    let step = (t / CHORD_SECONDS).floor() as i64;
    let mut pad = 0.0;
    for k in [step - 1, step] {
        let weight = hann(
            t - (k as f64 * CHORD_SECONDS - CHORD_SECONDS / 2.0),
            CHORD_SECONDS * 2.0,
        );
        let chord = CHORDS
            .get(k.rem_euclid(CHORDS.len() as i64) as usize)
            .copied()
            .unwrap_or_default();
        let voices: f64 = chord
            .iter()
            .map(|f| (TAU * f * t).sin() + 0.3 * (TAU * 2.0 * f * t).sin())
            .sum();
        pad += weight * voices / 4.0;
    }
    let chord = CHORDS
        .get(step.rem_euclid(4) as usize)
        .copied()
        .unwrap_or_default();
    let beat = (t * 2.0).floor();
    let since = t - beat / 2.0;
    let note = chord
        .get((beat as i64).rem_euclid(4) as usize)
        .copied()
        .unwrap_or(220.0)
        * 2.0;
    let pluck = (TAU * note * t).sin() * (-since * 6.0).exp() * 0.25;
    0.32 * pad + 0.5 * pluck * 0.5
}

/// `seconds` of the bed as 16-bit mono samples at [`RATE`].
///
/// # Complexity
/// O(n) for n = seconds * RATE samples.
pub fn ambient(seconds: f64) -> Vec<i16> {
    let n = (seconds.max(0.0) * f64::from(RATE)) as usize;
    (0..n)
        .map(|i| (at(i as f64 / f64::from(RATE)).clamp(-1.0, 1.0) * f64::from(i16::MAX)) as i16)
        .collect()
}

/// The samples as a WAV file (16-bit mono PCM).
///
/// # Complexity
/// O(n) in the samples.
pub fn wav(samples: &[i16]) -> Vec<u8> {
    let bytes = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + bytes).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&bytes.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bed_has_the_asked_length_is_quiet_and_not_silent() {
        let s = ambient(2.0);
        assert_eq!(s.len(), 88_200);
        let peak = s.iter().map(|v| i32::from(*v).abs()).max().unwrap();
        assert!(peak > 1000, "silent: {peak}");
        assert!(peak < i32::from(i16::MAX) * 6 / 10, "too loud: {peak}");
    }

    #[test]
    fn the_same_seconds_give_the_same_samples() {
        assert_eq!(ambient(1.0), ambient(1.0));
        assert!(ambient(0.0).is_empty());
    }

    #[test]
    fn the_wav_header_matches_its_data() {
        let w = wav(&ambient(0.5));
        assert_eq!(&w[..4], b"RIFF");
        assert_eq!(&w[8..12], b"WAVE");
        assert_eq!(w.len(), 44 + 22_050 * 2);
        assert_eq!(
            u32::from_le_bytes([w[40], w[41], w[42], w[43]]) as usize,
            22_050 * 2
        );
    }
}
