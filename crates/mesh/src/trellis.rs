//! From what TRELLIS.2's networks decoded to the light textured mesh the stage reads, all in
//! Rust: the raw surface from the shape fields, the closed shell around it, the light mesh and
//! its atlas, and the colour and material baked from the attribute voxels.

use std::path::Path;

use crate::refine::{Light, save};
use crate::voxel::{Voxels, dual_grid_mesh, read_npz};
use crate::{
    bake_core, drop_floor_slab, drop_small_islands, remesh_shell, simplify, smart_unwrap, taubin,
};

/// The offsets, in voxels, over which metal and roughness are averaged: the point and its six
/// neighbours two voxels away.
const SMOOTH_STEPS: [[f32; 3]; 7] = [
    [0.0, 0.0, 0.0],
    [2.0, 0.0, 0.0],
    [-2.0, 0.0, 0.0],
    [0.0, 2.0, 0.0],
    [0.0, -2.0, 0.0],
    [0.0, 0.0, 2.0],
    [0.0, 0.0, -2.0],
];

/// Rounds of Taubin smoothing the shell gets: the dents the network leaves are a few voxels wide.
const SMOOTHING_ROUNDS: usize = 8;

/// How much of the network's metal is kept.
const METAL_SHARE: f32 = 0.6;

/// The smoothest a baked surface may be.
const MIN_ROUGHNESS: f32 = 0.35;

/// The brightest a surface colour may be before the knee starts: above it a glare, not a paint.
const KNEE: f32 = 0.45;

/// Takes the glare the picture's light left in a colour: what is above `KNEE` is squeezed to a
/// third, per channel, so a white blotch on a silver tank becomes a lighter silver.
///
/// # Complexity
/// O(1).
fn delight(c: [f32; 3]) -> [f32; 3] {
    c.map(|x| if x > KNEE { KNEE + (x - KNEE) / 3.0 } else { x })
}

/// Voxels along the longest side of the grid the closed shell is made on.
const SHELL_GRID: usize = 384;

/// Reads the two decoded files in `dir` (`shape_decoder_fields.npz` and
/// `texture_decoder_pbr.npz`), makes a light mesh of about `faces` faces with pictures of `size`
/// by `size`, and writes it at `out` with its pictures beside it.
///
/// # Complexity
/// O(v + n log n + s² log n) in the voxels, the faces of the shell and the texels; the grid scan
/// of the remesh is O(R³).
pub fn export_decoded(dir: &Path, out: &Path, faces: usize, size: u32) -> Result<(), String> {
    let shape = dir.join("shape_decoder_fields.npz");
    let texture = dir.join("texture_decoder_pbr.npz");
    let coords = read_npz(&shape, "coordinates")?;
    let fields = read_npz(&shape, "fields")?;
    let attrs = read_npz(&texture, "attributes")?;
    let grid = read_npz(&shape, "actual_hr_resolution")
        .ok()
        .and_then(|a| a.data.first().copied())
        .map_or(512, |g| g as u32);
    let width = attrs.shape.get(1).copied().unwrap_or(6);
    let at: Vec<[u32; 3]> = coords
        .data
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| [c[1] as u32, c[2] as u32, c[3] as u32])
        .collect();
    if attrs.data.len() != at.len() * width || fields.data.len() != at.len() * 7 {
        return Err("the decoded files do not agree on the number of voxels".to_owned());
    }
    let voxels = Voxels::new(grid, at);
    let raw = dual_grid_mesh(&voxels, &fields.data);
    let (mut shell, offset) = remesh_shell(&raw, SHELL_GRID, 1.0)?;
    drop_small_islands(&mut shell, 0.01);
    drop_floor_slab(&mut shell, 0.03);
    taubin(&mut shell, SMOOTHING_ROUNDS);
    let mesh = smart_unwrap(&simplify(&shell, faces)?, size, 80.0)?;
    let shade = |spot: &crate::Spot| {
        // The shell stands a band outside the surface; the voxels hold the surface itself.
        let back = std::array::from_fn(|a| spot.point[a] - offset * spot.normal[a]);
        let v = voxels
            .sample(&attrs.data, width, back)
            .or_else(|| voxels.sample(&attrs.data, width, spot.point))?;
        let colour = delight([v[0], v[1], v[2]]).map(|c| c * 255.0);
        // The network's metal and roughness flicker from voxel to voxel; a bike's tank is not a
        // camouflage pattern. Their mean over the point and its six neighbours is the material.
        let (mut metal, mut rough, mut n) = (0.0, 0.0, 0.0);
        for step in SMOOTH_STEPS {
            let at = std::array::from_fn(|a| back[a] + step[a]);
            if let Some(w) = voxels.sample(&attrs.data, width, at) {
                metal += w.get(3).copied().unwrap_or(0.0);
                rough += w.get(4).copied().unwrap_or(0.6);
                n += 1.0;
            }
        }
        let (metal, rough) = if n > 0.0 {
            (metal / n, rough / n)
        } else {
            (
                v.get(3).copied().unwrap_or(0.0),
                v.get(4).copied().unwrap_or(0.6),
            )
        };
        // A photograph cannot tell a mirror from a dark gloss: keep the metal partial and the
        // surface never sharper than a lacquer, so the sky does not print itself on the tank.
        let (metal, rough) = (metal * METAL_SHARE, rough.max(MIN_ROUGHNESS));
        Some((colour, [0.0, rough * 255.0, metal * 255.0]))
    };
    let baked = bake_core(&mesh, &shell, size, true, &shade);
    save(&Light { mesh, baked }, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glare_is_squeezed_and_paint_is_left_alone() {
        assert_eq!(delight([0.2, 0.3, 0.1]), [0.2, 0.3, 0.1]);
        let [r, ..] = delight([1.0, 0.0, 0.0]);
        assert!(r > KNEE && r < 0.7, "white becomes light grey, got {r}");
    }
}
