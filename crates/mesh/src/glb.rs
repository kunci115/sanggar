//! Reading a glTF binary: the mesh and its colour picture.

use std::path::Path;

use image::RgbImage;

use crate::Mesh;

/// What a glTF file holds: the mesh, its colour picture and its metal-and-roughness picture.
pub type GlbParts = (Mesh, Option<RgbImage>, Option<RgbImage>);

/// The mesh in the file at `path` (every primitive joined, each moved by the transforms of its
/// nodes, texture coordinates turned so that 0 is
/// at the bottom) and the picture of its first material's colour, if it has one.
///
/// # Complexity
/// O(n) in the size of the file.
pub fn read_glb(path: &Path) -> Result<(Mesh, Option<RgbImage>), String> {
    read_glb_pbr(path).map(|(mesh, colour, _)| (mesh, colour))
}

/// Like `read_glb`, and also the picture of the first material's metal and roughness (roughness
/// in green, metal in blue), if it has one.
///
/// # Complexity
/// O(n) in the size of the file.
pub fn read_glb_pbr(path: &Path) -> Result<GlbParts, String> {
    let (document, buffers, images) = gltf::import(path).map_err(|e| e.to_string())?;
    let mut mesh = Mesh::default();
    let mut colour = None;
    let mut material = None;
    let identity = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let mut todo: Vec<(gltf::Node, [[f32; 4]; 4])> = document
        .scenes()
        .flat_map(|scene| scene.nodes())
        .map(|node| (node, identity))
        .collect();
    while let Some((node, parent)) = todo.pop() {
        let here = multiply(parent, node.transform().matrix());
        todo.extend(node.children().map(|child| (child, here)));
        let Some(part) = node.mesh() else { continue };
        for primitive in part.primitives() {
            let reader = primitive.reader(|b| buffers.get(b.index()).map(|d| &d.0[..]));
            let base = u32::try_from(mesh.positions.len()).map_err(|_| "too many vertices")?;
            let Some(positions) = reader.read_positions() else {
                continue;
            };
            let positions: Vec<[f32; 3]> = positions.map(|p| apply(here, p)).collect();
            let count = positions.len();
            let uvs: Vec<[f32; 2]> = reader
                .read_tex_coords(0)
                .map(|t| t.into_f32().map(|uv| [uv[0], 1.0 - uv[1]]).collect())
                .unwrap_or_else(|| vec![[0.0, 0.0]; count]);
            let indices: Vec<u32> = match reader.read_indices() {
                Some(i) => i.into_u32().collect(),
                None => (0..count as u32).collect(),
            };
            mesh.positions.extend(positions);
            mesh.uvs.extend(uvs);
            mesh.triangles.extend(
                indices
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|t| t.map(|i| base + i)),
            );
            if colour.is_none() {
                colour = primitive
                    .material()
                    .pbr_metallic_roughness()
                    .base_color_texture()
                    .and_then(|t| images.get(t.texture().source().index()))
                    .and_then(rgb);
            }
            if material.is_none() {
                material = primitive
                    .material()
                    .pbr_metallic_roughness()
                    .metallic_roughness_texture()
                    .and_then(|t| images.get(t.texture().source().index()))
                    .and_then(rgb);
            }
        }
    }
    if mesh.triangles.is_empty() {
        return Err("the file holds no faces".to_owned());
    }
    Ok((mesh, colour, material))
}

/// The product of two column-major 4 by 4 matrices (`a` applied after `b`).
///
/// # Complexity
/// O(1).
fn multiply(a: [[f32; 4]; 4], b: [[f32; 4]; 4]) -> [[f32; 4]; 4] {
    std::array::from_fn(|c| std::array::from_fn(|r| (0..4).map(|k| a[k][r] * b[c][k]).sum()))
}

/// The point `p` moved by the column-major matrix `m`.
///
/// # Complexity
/// O(1).
fn apply(m: [[f32; 4]; 4], p: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|r| m[0][r] * p[0] + m[1][r] * p[1] + m[2][r] * p[2] + m[3][r])
}

/// A decoded glTF picture as plain RGB, if it is in a form that can be.
///
/// # Complexity
/// O(p) in the pixels.
fn rgb(data: &gltf::image::Data) -> Option<RgbImage> {
    use gltf::image::Format;
    let (w, h) = (data.width, data.height);
    match data.format {
        Format::R8G8B8 => RgbImage::from_raw(w, h, data.pixels.clone()),
        Format::R8G8B8A8 => RgbImage::from_raw(
            w,
            h,
            data.pixels
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| [p[0], p[1], p[2]])
                .collect(),
        ),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_node_transform_moves_the_points_and_matrices_multiply_in_order() {
        let up = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 5.0, 0.0, 1.0],
        ];
        // A quarter turn about x: y goes to z.
        let turn = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, -1.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        assert_eq!(apply(up, [1.0, 2.0, 3.0]), [1.0, 7.0, 3.0]);
        assert_eq!(apply(turn, [0.0, 1.0, 0.0]), [0.0, 0.0, 1.0]);
        // Turn first, then lift along y: (0,1,0) -> (0,0,1) -> (0,5,1).
        assert_eq!(apply(multiply(up, turn), [0.0, 1.0, 0.0]), [0.0, 5.0, 1.0]);
    }
}
