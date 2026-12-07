//! Decides how much memory a job may spend.

/// How to run one job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    /// Decode in tiles: far less memory, somewhat slower.
    pub vae_tiling: bool,
}

/// Bytes the VAE needs per output pixel when decoding in one piece, measured on Z-Image
/// (1664 MiB at 512x512, 6656 MiB at 1024x1024).
const DECODE_BYTES_PER_PIXEL: u64 = 6656;

/// The plan for an image; `frugal` is set when a previous attempt lost the engine.
///
/// # Complexity
/// O(1).
pub fn plan(total_ram: u64, width: u32, height: u32, frugal: bool) -> Plan {
    let decode = (u64::from(width) * u64::from(height)).saturating_mul(DECODE_BYTES_PER_PIXEL);
    Plan {
        vae_tiling: frugal || decode > total_ram / 2,
    }
}

/// The free memory percentage in the output of `memory_pressure -Q`.
///
/// # Complexity
/// O(n) in the length of the output.
pub fn free_percent(output: &str) -> Option<u8> {
    output
        .lines()
        .find_map(|line| line.strip_prefix("System-wide memory free percentage:"))
        .and_then(|value| value.trim().trim_end_matches('%').parse().ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1024 * 1024 * 1024;

    #[test]
    fn a_16_gib_machine_decodes_1024_in_one_piece() {
        assert!(!plan(16 * GIB, 1024, 1024, false).vae_tiling);
        assert!(!plan(16 * GIB, 512, 512, false).vae_tiling);
    }

    #[test]
    fn tiles_when_decoding_would_take_over_half_the_ram() {
        assert!(plan(8 * GIB, 1024, 1024, false).vae_tiling);
        assert!(plan(16 * GIB, 1536, 1536, false).vae_tiling);
    }

    #[test]
    fn tiles_on_the_attempt_after_a_lost_engine() {
        assert!(plan(64 * GIB, 512, 512, true).vae_tiling);
    }

    #[test]
    fn huge_sizes_do_not_overflow() {
        assert!(plan(16 * GIB, u32::MAX, u32::MAX, false).vae_tiling);
    }

    #[test]
    fn reads_the_free_percentage() {
        let output = "The system has 17179869184\nSystem-wide memory free percentage: 46%\n";
        assert_eq!(free_percent(output), Some(46));
        assert_eq!(free_percent("nothing here"), None);
    }
}
