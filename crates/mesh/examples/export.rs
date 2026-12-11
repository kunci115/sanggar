//! `cargo run --release --example export -- DECODED_DIR OUT.ply FACES SIZE`: the whole Rust
//! export of a TRELLIS.2 decode, timed.
#![allow(missing_docs, clippy::print_stdout)]

use std::path::Path;
use std::time::Instant;

/// Exports the decode named on the command line.
///
/// # Complexity
/// O(v + n log n + s^2 log n) in the voxels, the faces and the texels.
fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let get = |i: usize| args.get(i).ok_or("DIR OUT FACES SIZE");
    let began = Instant::now();
    sanggar_mesh::export_decoded(
        Path::new(get(1)?),
        Path::new(get(2)?),
        get(3)?.parse().map_err(|_| "FACES")?,
        get(4)?.parse().map_err(|_| "SIZE")?,
    )?;
    println!("exported in {:?}", began.elapsed());
    Ok(())
}
