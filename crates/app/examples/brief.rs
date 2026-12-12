//! Prints the brief the chosen agent writes: `brief <home> <picture> <idea>`.
use std::path::PathBuf;

use sanggar_app::motionbrief::brief;
use sanggar_app::tools::SystemTools;

/// Asks the agent and prints its brief.
///
/// # Complexity
/// O(n) in the sizes; the agent dominates.
fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let usage = "usage: brief <home> <picture> <idea>";
    let home = PathBuf::from(args.next().ok_or(usage)?);
    let (picture, idea) = (args.next().ok_or(usage)?, args.next().ok_or(usage)?);
    println!("{}", brief(&SystemTools::find(&home), &picture, &idea)?);
    Ok(())
}
