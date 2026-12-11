//! From a dense scan to the light mesh and pictures the stage reads: repair, collapse, unwrap, bake.

use image::RgbImage;

use crate::bake::{Baked, bake_with};
use crate::{Mesh, remesh_narrow_band, simplify, smart_unwrap, tidy};

/// Voxels along the longest side of the grid the closed shell is made on.
const SHELL_GRID: usize = 320;

/// A light mesh with the pictures that make it look like the dense one.
pub struct Light {
    /// The mesh, with texture coordinates.
    pub mesh: Mesh,
    /// Its colour and surface pictures.
    pub baked: Baked,
}

/// Makes `dense` (with its colour picture, if it has one) into a mesh of about `faces` faces and
/// pictures of `size` by `size`.
///
/// # Complexity
/// O(n log n + s^2 log n) in the faces and the texels.
pub fn refine(
    dense: &Mesh,
    colour: Option<&RgbImage>,
    material: Option<&RgbImage>,
    faces: usize,
    size: u32,
) -> Result<Light, String> {
    let mut high = dense.clone();
    tidy(&mut high);
    // The light mesh is made from the closed shell a voxel outside the dense one (WanGP's order:
    // remesh, decimate, unwrap, bake); if the dense mesh cannot be shelled, from itself.
    let base = remesh_narrow_band(&high, SHELL_GRID, 1.0).unwrap_or_else(|_| high.clone());
    let mesh = smart_unwrap(&simplify(&base, faces)?, size, 80.0)?;
    let baked = bake_with(&mesh, &high, colour, material, size);
    Ok(Light { mesh, baked })
}

/// Reads the dense textured model at `glb`, lays it upright with z up, takes away the slab under
/// it, makes it light (see `refine`) and writes the mesh at `out` with its colour and surface
/// pictures beside it (`.albedo.png`, `.normal.png`).
///
/// # Complexity
/// O(n log n + s^2 log n) in the faces and the texels.
pub fn refine_glb(
    glb: &std::path::Path,
    out: &std::path::Path,
    faces: usize,
    size: u32,
) -> Result<(), String> {
    let (mut dense, colour, material) = crate::read_glb_pbr(glb)?;
    dense.y_up_to_z_up();
    crate::drop_floor_slab(&mut dense, 0.02);
    let light = refine(&dense, colour.as_ref(), material.as_ref(), faces, size)?;
    save(&light, out)
}

/// Writes `light`'s mesh at `out` and its pictures beside it.
///
/// # Complexity
/// O(s^2) in the texels.
pub(crate) fn save(light: &Light, out: &std::path::Path) -> Result<(), String> {
    crate::write_ply(&light.mesh, out)?;
    light
        .baked
        .albedo
        .save(out.with_extension("albedo.png"))
        .map_err(|e| e.to_string())?;
    if let Some(material) = &light.baked.material {
        material
            .save(out.with_extension("material.png"))
            .map_err(|e| e.to_string())?;
    }
    light
        .baked
        .normal
        .save(out.with_extension("normal.png"))
        .map_err(|e| e.to_string())
}
