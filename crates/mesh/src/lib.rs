//! Mesh work for scanned things, in Rust: reading what the scanner wrote, cleaning it, and
//! writing the light mesh the film stage reads, with its pictures beside it.

// Positions, uvs and triangles are indexed by numbers read from the same mesh; each index is
// made by this crate or checked when it is read.
#![allow(clippy::indexing_slicing)]

mod atlas;
mod bake;
mod bvh;
mod clean;
mod coloured;
mod cutout;
mod glb;
mod inpaint;
mod read;
mod refine;
mod remesh;
mod repair;
mod simplify;
mod smooth;
mod topology;
mod trellis;
mod voxel;
mod write;

pub use atlas::smart_unwrap;
pub use bake::{Baked, Shaded, Spot, bake, bake_core, bake_with};
pub use bvh::{Bvh, Hit};
pub use clean::drop_small_islands;
pub use coloured::{
    Coloured, Enhanced, Part, assemble, enhance, read_coloured_ply, write_coloured_ply,
};
pub use cutout::{cut_out, cut_out_file};
pub use glb::{GlbParts, read_glb, read_glb_pbr};
pub use inpaint::telea;
pub use read::read_obj;
pub use refine::{Light, refine, refine_glb};
pub use remesh::{remesh_narrow_band, remesh_shell};
pub use repair::{
    drop_floor_slab, fill_holes, orient_outward, remove_degenerate, remove_duplicate_faces, tidy,
    unify_orientations,
};
pub use simplify::simplify;
pub use smooth::taubin;
pub use trellis::export_decoded;
pub use voxel::{Array, Voxels, dual_grid_mesh, read_npz};
pub use write::write_ply;

/// A triangle mesh with one position and one texture coordinate for each vertex.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mesh {
    /// Where each vertex is, in metres.
    pub positions: Vec<[f32; 3]>,
    /// Where each vertex sits in the pictures, from 0 to 1, with 0 at the bottom left.
    pub uvs: Vec<[f32; 2]>,
    /// The three vertices of each face.
    pub triangles: Vec<[u32; 3]>,
}

impl Mesh {
    /// The faces on the surface, and the vertices they use.
    ///
    /// # Complexity
    /// O(1).
    pub fn counts(&self) -> (usize, usize) {
        (self.triangles.len(), self.positions.len())
    }

    /// Turns a mesh whose up is +y (what scanners and USD write) so that up is +z (what the stage
    /// reads); the faces keep their winding because the turn is a rotation.
    ///
    /// # Complexity
    /// O(n) in the vertices.
    pub fn y_up_to_z_up(&mut self) {
        for p in &mut self.positions {
            *p = [p[0], -p[2], p[1]];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mesh_that_stands_on_y_is_turned_to_stand_on_z_without_turning_inside_out() {
        let mut mesh = Mesh {
            positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 2.0, 0.0]],
            uvs: vec![[0.0; 2]; 3],
            triangles: vec![[0, 1, 2]],
        };
        mesh.y_up_to_z_up();
        assert_eq!(mesh.positions[2], [0.0, 0.0, 2.0], "the top is now up in z");
        assert_eq!(mesh.positions[1], [1.0, 0.0, 0.0], "x stays");
        // The face looked up the +z side before (normal +z); after the turn it looks along -y.
        let [a, b, c] = mesh.positions.clone().try_into().unwrap_or_default();
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let normal_y = u[2] * v[0] - u[0] * v[2];
        assert!(normal_y < 0.0, "a rotation keeps the winding: {normal_y}");
    }
}
