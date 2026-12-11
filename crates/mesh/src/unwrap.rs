//! Texture coordinates: the mesh is cut into charts that lie flat, and the charts are packed into
//! one square picture.

use uvunwrap::{Density, MeshInput, Options, generate};

use crate::Mesh;

/// `mesh` with texture coordinates that do not overlap, for a picture of `size` by `size` pixels.
/// Vertices on the seams between charts are doubled. Faces keep their order. The coordinates run
/// from the bottom left, like the ones the stage reads.
///
/// # Complexity
/// O(n log n) in the faces; the chart growing dominates.
pub fn unwrap(mesh: &Mesh, size: u32) -> Result<Mesh, String> {
    let indices: Vec<u32> = mesh.triangles.iter().flatten().copied().collect();
    let options = Options {
        density: Density::Auto { page_size: size },
        padding: 4,
        ..Options::default()
    };
    let atlas = generate(&[MeshInput::new(&mesh.positions, &indices)], &options)
        .map_err(|e| e.to_string())?;
    let out = atlas.meshes.first().ok_or("the unwrap made no mesh")?;
    Ok(Mesh {
        positions: out
            .vertices
            .iter()
            .map(|v| mesh.positions[v.xref as usize])
            .collect(),
        // The unwrapper puts 0 at the top of the picture; the stage puts it at the bottom.
        uvs: out
            .vertices
            .iter()
            .map(|v| [v.uv[0], 1.0 - v.uv[1]])
            .collect(),
        triangles: out.indices.as_chunks::<3>().0.to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cube_is_unwrapped_to_the_same_faces_with_coordinates_inside_the_picture() {
        let cube = Mesh {
            positions: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
                [1.0, 0.0, 1.0],
                [1.0, 1.0, 1.0],
                [0.0, 1.0, 1.0],
            ],
            uvs: vec![[0.0; 2]; 8],
            triangles: vec![
                [0, 2, 1],
                [0, 3, 2],
                [4, 5, 6],
                [4, 6, 7],
                [0, 1, 5],
                [0, 5, 4],
                [3, 7, 6],
                [3, 6, 2],
                [0, 4, 7],
                [0, 7, 3],
                [1, 2, 6],
                [1, 6, 5],
            ],
        };
        let flat = unwrap(&cube, 256).unwrap();
        assert_eq!(flat.counts().0, 12);
        assert!(flat.counts().1 >= 8, "seams double some vertices");
        assert_eq!(flat.uvs.len(), flat.positions.len());
        assert!(flat.uvs.iter().flatten().all(|c| (0.0..=1.0).contains(c)));
    }
}
