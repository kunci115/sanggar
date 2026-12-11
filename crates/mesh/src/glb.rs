//! Reading a glTF binary: the mesh and its colour picture.

use std::path::Path;

use image::RgbImage;

use crate::Mesh;

/// The mesh in the file at `path` (every primitive joined, texture coordinates turned so that 0 is
/// at the bottom) and the picture of its first material's colour, if it has one.
///
/// # Complexity
/// O(n) in the size of the file.
pub fn read_glb(path: &Path) -> Result<(Mesh, Option<RgbImage>), String> {
    let (document, buffers, images) = gltf::import(path).map_err(|e| e.to_string())?;
    let mut mesh = Mesh::default();
    let mut colour = None;
    for part in document.meshes() {
        for primitive in part.primitives() {
            let reader = primitive.reader(|b| buffers.get(b.index()).map(|d| &d.0[..]));
            let base = u32::try_from(mesh.positions.len()).map_err(|_| "too many vertices")?;
            let Some(positions) = reader.read_positions() else {
                continue;
            };
            let positions: Vec<[f32; 3]> = positions.collect();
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
        }
    }
    if mesh.triangles.is_empty() {
        return Err("the file holds no faces".to_owned());
    }
    Ok((mesh, colour))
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
