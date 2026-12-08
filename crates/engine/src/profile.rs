//! What a given model needs from the engine.

use std::path::Path;

/// The adapter that lets Wan 2.1 finish in four steps.
pub const WAN_SPEED_LORA: &str = "Wan2_1_self_forcing_dmd_1_3B_lora_rank_32_fp16.safetensors";

/// The adapter that lets Wan 2.2 5B finish in four steps.
pub const WAN_ANIMATE_LORA: &str = "Wan22_TI2V_5B_Turbo_lora_rank_64_fp16.safetensors";

/// Launch arguments of `sd-server` that turn a picture into a video.
///
/// # Complexity
/// O(n) in the length of the paths.
pub fn wan_animate_args(models: &Path, port: u16) -> Vec<String> {
    let model = |name: &str| models.join(name).display().to_string();
    [
        "--diffusion-model",
        &model("Wan2.2-TI2V-5B-Q4_K_M.gguf"),
        "--t5xxl",
        &model("umt5-xxl-encoder-Q4_K_M.gguf"),
        "--tae",
        &model("taew2_2.safetensors"),
        "--lora-model-dir",
        &models.display().to_string(),
        "--flash-attn",
        "on",
        "--listen-port",
        &port.to_string(),
    ]
    .map(str::to_owned)
    .to_vec()
}

/// Launch arguments of `sd-server` for draft video.
///
/// # Complexity
/// O(n) in the length of the paths.
pub fn wan_draft_args(models: &Path, port: u16) -> Vec<String> {
    let model = |name: &str| models.join(name).display().to_string();
    [
        "--diffusion-model",
        &model("Wan2.1-T2V-1.3B-Q4_K_M.gguf"),
        "--t5xxl",
        &model("umt5-xxl-encoder-Q4_K_M.gguf"),
        // The full decoder needs over an hour here; this one needs seconds.
        "--tae",
        &model("taew2_1.safetensors"),
        "--lora-model-dir",
        &models.display().to_string(),
        "--flash-attn",
        "on",
        "--listen-port",
        &port.to_string(),
    ]
    .map(str::to_owned)
    .to_vec()
}

/// Launch arguments of `sd-server` for Z-Image Turbo.
///
/// # Complexity
/// O(n) in the length of the paths.
pub fn z_image_turbo_args(models: &Path, port: u16) -> Vec<String> {
    let model = |name: &str| models.join(name).display().to_string();
    [
        "--diffusion-model",
        &model("z_image_turbo-Q4_K.gguf"),
        "--llm",
        &model("Qwen3-4B-Instruct-2507-Q4_K_M.gguf"),
        "--vae",
        &model("ae.safetensors"),
        "--flash-attn",
        "on",
        "--lora-model-dir",
        &model("loras"),
        "--listen-port",
        &port.to_string(),
    ]
    .map(str::to_owned)
    .to_vec()
}

/// The engine's 8-step schedule at flow shift 3 without its last, nearly idle sigma.
/// At 512x512 the image differs by 50.9 dB PSNR and sampling is 12% faster.
const SEVEN_EVALUATIONS: [f64; 8] = [
    1.0, 0.94743, 0.88250, 0.80028, 0.69280, 0.54631, 0.33489, 0.0,
];

/// A noise schedule that replaces the engine's, when a better one is known for `steps`.
///
/// # Complexity
/// O(1).
pub fn z_image_turbo_sigmas(steps: u32) -> Option<&'static [f64]> {
    (steps == 8).then_some(&SEVEN_EVALUATIONS[..])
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

    #[test]
    fn points_the_engine_at_the_lora_folder() {
        let args = z_image_turbo_args(Path::new("/m"), 9);
        assert!(args.join(" ").contains("--lora-model-dir /m/loras"));
    }

    #[test]
    fn launches_the_video_model_with_the_tiny_decoder() {
        let line = wan_draft_args(Path::new("/m"), 9).join(" ");
        for part in [
            "--diffusion-model /m/Wan2.1-T2V-1.3B-Q4_K_M.gguf",
            "--t5xxl /m/umt5-xxl-encoder-Q4_K_M.gguf",
            "--tae /m/taew2_1.safetensors",
            "--lora-model-dir /m",
            "--listen-port 9",
        ] {
            assert!(line.contains(part), "{part} missing from {line}");
        }
    }

    #[test]
    fn points_the_animation_engine_at_the_5b_files() {
        let args = wan_animate_args(Path::new("/m"), 9).join(" ");
        for part in [
            "--diffusion-model /m/Wan2.2-TI2V-5B-Q4_K_M.gguf",
            "--t5xxl /m/umt5-xxl-encoder-Q4_K_M.gguf",
            "--tae /m/taew2_2.safetensors",
            "--lora-model-dir /m",
            "--flash-attn on",
            "--listen-port 9",
        ] {
            assert!(args.contains(part), "{part}: {args}");
        }
    }
}
