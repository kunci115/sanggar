//! Prints the per-second timeline an agent writes after seeing a picture:
//! `timeline <home> <picture.png> <seconds> <idea>`.
use std::path::PathBuf;

use sanggar_app::motionbrief::timeline;
use sanggar_app::tools::SystemTools;

/// Asks the agent and prints its timeline.
///
/// # Complexity
/// O(n) in the sizes; the agent dominates.
fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let usage = "usage: timeline <home> <picture> <seconds> <idea>";
    let home = PathBuf::from(args.next().ok_or(usage)?);
    let picture = PathBuf::from(args.next().ok_or(usage)?);
    let seconds: u32 = args.next().ok_or(usage)?.parse().map_err(|_| usage)?;
    let idea = args.next().ok_or(usage)?;
    println!(
        "{}",
        timeline(
            &SystemTools::find(&home),
            &picture,
            "the picture",
            &idea,
            seconds
        )?
    );
    Ok(())
}
