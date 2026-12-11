//! `cargo run --release --example refine -- IN.glb OUT.ply FACES SIZE`: makes a dense textured
//! model into a light mesh with baked pictures, and times each step.
#![allow(missing_docs, clippy::print_stdout, clippy::indexing_slicing)]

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
    sanggar_mesh::drop_floor_slab(&mut dense, 0.02);
    println!("read {:?} in {:?}", dense.counts(), began.elapsed());
    let began = Instant::now();
    let light = sanggar_mesh::refine(&dense, colour.as_ref(), None, faces, size)?;
    println!(
        "refined to {:?} in {:?}",
        light.mesh.counts(),
        began.elapsed()
    );
    let used: f32 = light
        .mesh
        .triangles
        .iter()
        .map(|t| {
            let p = |i: u32| light.mesh.uvs[i as usize];
            let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
            0.5 * ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs()
        })
        .sum();
    let flipped = light
        .mesh
        .triangles
        .iter()
        .filter(|t| {
            let p = |i: u32| light.mesh.uvs[i as usize];
            let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
            (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]) < 0.0
        })
        .count();
    println!("{flipped} faces are turned over in the picture");
    println!(
        "the picture is {:.0} per cent covered by faces",
        used * 100.0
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
