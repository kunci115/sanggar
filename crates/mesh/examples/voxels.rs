//! `cargo run --release --example voxels -- DECODED_DIR ORDER OUT.ply`: the raw surface of a
//! TRELLIS.2 decode, with how closed it is. ORDER is the three columns after the batch, for
//! example `321` takes x from the third column.
#![allow(missing_docs, clippy::print_stdout, clippy::indexing_slicing)]

use std::path::Path;
use std::time::Instant;

/// Builds the dual-grid mesh of a decode and reports on it.
///
/// # Complexity
/// O(v) in the voxels.
fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let dir = Path::new(args.get(1).ok_or("DIR ORDER OUT")?);
    let order: Vec<usize> = args
        .get(2)
        .ok_or("ORDER")?
        .chars()
        .filter_map(|c| c.to_digit(10).map(|d| d as usize))
        .collect();
    let began = Instant::now();
    let shape = dir.join("shape_decoder_fields.npz");
    let coords = sanggar_mesh::read_npz(&shape, "coordinates")?;
    let fields = sanggar_mesh::read_npz(&shape, "fields")?;
    let at: Vec<[u32; 3]> = coords
        .data
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| [c[order[0]] as u32, c[order[1]] as u32, c[order[2]] as u32])
        .collect();
    let voxels = sanggar_mesh::Voxels::new(512, at);
    let mesh = sanggar_mesh::dual_grid_mesh(&voxels, &fields.data);
    let mut edges = std::collections::HashMap::new();
    for t in &mesh.triangles {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *edges.entry((a.min(b), a.max(b))).or_insert(0u32) += 1;
        }
    }
    let open = edges.values().filter(|&&n| n == 1).count();
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in &mesh.positions {
        for a in 0..3 {
            lo[a] = lo[a].min(p[a]);
            hi[a] = hi[a].max(p[a]);
        }
    }
    println!(
        "{:?} in {:?}; open edges {open} of {}; box {lo:?} {hi:?}",
        mesh.counts(),
        began.elapsed(),
        edges.len()
    );
    sanggar_mesh::write_ply(&mesh, Path::new(args.get(3).ok_or("OUT")?))
}
