//! From a dense scan to the light mesh and pictures the stage reads: repair, collapse, unwrap, bake.

use image::RgbImage;

use crate::bake::{Baked, bake};
use crate::{Mesh, simplify, tidy, unwrap};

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
    faces: usize,
    size: u32,
) -> Result<Light, String> {
    let mut high = dense.clone();
    tidy(&mut high);
    let mesh = unwrap(&simplify(&high, faces)?, size)?;
    let baked = bake(&mesh, &high, colour, size);
    Ok(Light { mesh, baked })
}
