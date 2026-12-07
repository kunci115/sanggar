//! What a given model needs from the engine.

use std::path::Path;

/// Launch arguments of `sd-server` for Z-Image Turbo.
///
/// # Complexity
/// O(n) in the length of the paths.
pub fn z_image_turbo_args(_models: &Path, _port: u16) -> Vec<String> {
    Vec::new()
}

/// A noise schedule that replaces the engine's, when a better one is known for `steps`.
///
/// # Complexity
/// O(1).
pub fn z_image_turbo_sigmas(_steps: u32) -> Option<&'static [f64]> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launches_with_every_model_file_and_the_port() {
        let args = z_image_turbo_args(Path::new("/m"), 9);
        let line = args.join(" ");
        for part in [
            "--diffusion-model /m/z_image_turbo-Q4_K.gguf",
            "--llm /m/Qwen3-4B-Instruct-2507-Q4_K_M.gguf",
            "--vae /m/ae.safetensors",
            "--listen-port 9",
        ] {
            assert!(line.contains(part), "{part} missing from {line}");
        }
    }

    /// Left on `auto`, the engine picks at random between launches: other speed, other pixels.
    #[test]
    fn pins_flash_attention() {
        let args = z_image_turbo_args(Path::new("/m"), 9);
        assert!(args.join(" ").contains("--flash-attn on"));
    }

    /// The engine's eight steps end on a sigma of 0.003 that barely changes the image.
    #[test]
    fn eight_steps_run_seven_evaluations() {
        let sigmas = z_image_turbo_sigmas(8).unwrap();
        assert_eq!(sigmas.len(), 8);
        assert_eq!((sigmas.first(), sigmas.last()), (Some(&1.0), Some(&0.0)));
        assert!(sigmas.windows(2).all(|pair| pair[0] > pair[1]));
    }

    #[test]
    fn other_step_counts_keep_the_engine_schedule() {
        for steps in [1, 4, 7, 9, 20] {
            assert_eq!(z_image_turbo_sigmas(steps), None);
        }
    }
}
