//! Prints the local and the cloud request of one clip side by side:
//! `clipspec <prompt> <motion> [seed]`.
use sanggar_app::clipspec::ClipSpec;

/// Shows both requests so their shapes can be compared.
///
/// # Complexity
/// O(1).
fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let usage = "usage: clipspec <prompt> <motion> [seed]";
    let spec = ClipSpec {
        prompt: args.next().ok_or(usage)?,
        motion: args.next().ok_or(usage)?,
        seconds: 2,
        width: 704,
        height: 1280,
        seed: args.next().and_then(|s| s.parse().ok()).unwrap_or(42),
    };
    let (clip, motion) = spec.cloud();
    println!("LOCAL still : {}", spec.local_still());
    println!("LOCAL motion: {}", spec.local_motion(0));
    println!(
        "CLOUD       : {}",
        clip.request("<key>", &motion, Some(("image/png", "<same still>")))
            .body
    );
    Ok(())
}
