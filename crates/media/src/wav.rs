//! Sound as a WAV file.

/// Mono 16-bit PCM at `rate` samples a second.
///
/// # Complexity
/// O(n) in the number of samples.
pub fn mono(rate: u32, samples: &[i16]) -> Vec<u8> {
    let _ = (rate, samples);
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_header_describes_the_samples() {
        let file = mono(44_100, &[1, -2, 3]);
        assert_eq!(file.len(), 44 + 6);
        assert_eq!(&file[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(file[4..8].try_into().unwrap()), 36 + 6);
        assert_eq!(&file[8..16], b"WAVEfmt ");
        assert_eq!(u16::from_le_bytes(file[22..24].try_into().unwrap()), 1);
        assert_eq!(u32::from_le_bytes(file[24..28].try_into().unwrap()), 44_100);
        assert_eq!(u32::from_le_bytes(file[28..32].try_into().unwrap()), 88_200);
        assert_eq!(u32::from_le_bytes(file[40..44].try_into().unwrap()), 6);
        assert_eq!(&file[44..46], &[1, 0]);
        assert_eq!(&file[46..48], &[254, 255]);
    }
}
