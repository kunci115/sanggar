//! `cargo run --release --example refine -- IN.glb OUT.ply FACES SIZE`: makes a dense textured
//! model into a light mesh with baked pictures, and times each step.
#![allow(missing_docs, clippy::print_stdout)]

use std::path::Path;
use std::time::Instant;

/// Runs the whole refinement on the file named on the command line.
///
/// # Complexity
/// O(n log n + s^2 log n) in the faces and the texels.
fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let get = |i: usize| args.get(i).ok_or("IN.glb OUT.ply FACES SIZE");
    let (from, to) = (get(1)?, get(2)?);
    let faces: usize = get(3)?.parse().map_err(|_| "FACES")?;
    let size: u32 = get(4)?.parse().map_err(|_| "SIZE")?;
    let began = Instant::now();
    let (mut dense, colour) = sanggar_mesh::read_glb(Path::new(from))?;
    dense.y_up_to_z_up();
    println!("read {:?} in {:?}", dense.counts(), began.elapsed());
    let began = Instant::now();
    let light = sanggar_mesh::refine(&dense, colour.as_ref(), None, faces, size)?;
    println!(
        "refined to {:?} in {:?}",
        light.mesh.counts(),
        began.elapsed()
    );
    let out = Path::new(to);
    sanggar_mesh::write_ply(&light.mesh, out)?;
    light
        .baked
        .albedo
        .save(out.with_extension("albedo.png"))
        .map_err(|e| e.to_string())?;
    light
        .baked
        .normal
        .save(out.with_extension("normal.png"))
        .map_err(|e| e.to_string())?;
    Ok(())
}
