//! Decides how much memory a job may spend.

/// How to run one job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    /// Decode in tiles: far less memory, somewhat slower.
    pub vae_tiling: bool,
}

/// The plan for an image; `frugal` is set when a previous attempt lost the engine.
///
/// # Complexity
/// O(1).
pub fn plan(_total_ram: u64, _width: u32, _height: u32, _frugal: bool) -> Plan {
    Plan { vae_tiling: false }
}

/// The free memory percentage in the output of `memory_pressure -Q`.
///
/// # Complexity
/// O(n) in the length of the output.
pub fn free_percent(_output: &str) -> Option<u8> {
    None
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
