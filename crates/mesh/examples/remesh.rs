//! `cargo run --release --example remesh -- IN.glb OUT.ply RESOLUTION BAND`: the narrow-band
//! remesh of a dense model, timed.
#![allow(missing_docs, clippy::print_stdout, clippy::indexing_slicing)]

use std::path::Path;
use std::time::Instant;

/// Remeshes the file named on the command line and writes the closed surface.
///
/// # Complexity
/// O(f·(e/h + 2r)³ + R³) in the faces and the grid.
fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let get = |i: usize| args.get(i).ok_or("IN.glb OUT.ply RESOLUTION BAND");
    let (mut dense, _) = sanggar_mesh::read_glb(Path::new(get(1)?))?;
    dense.y_up_to_z_up();
    let resolution: usize = get(3)?.parse().map_err(|_| "RESOLUTION")?;
    let band: f32 = get(4)?.parse().map_err(|_| "BAND")?;
    let began = Instant::now();
    let shell = sanggar_mesh::remesh_narrow_band(&dense, resolution, band)?;
    println!(
        "{:?} -> {:?} in {:?}",
        dense.counts(),
        shell.counts(),
        began.elapsed()
    );
    let mut edges = std::collections::HashMap::new();
    for t in &shell.triangles {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *edges.entry((a.min(b), a.max(b))).or_insert(0u32) += 1;
        }
    }
    let open = edges.values().filter(|&&n| n == 1).count();
    let tangled = edges.values().filter(|&&n| n > 2).count();
    println!("open edges {open}, edges of more than two faces {tangled}");
    sanggar_mesh::write_ply(&shell, Path::new(get(2)?))
}
