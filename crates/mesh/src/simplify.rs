//! Fewer faces, with the shape kept: quadric edge collapse on the positions, joined across seams.

use meshopt::{SimplifyOptions, VertexDataAdapter, simplify as collapse, typed_to_bytes};

use crate::Mesh;
use crate::clean::compact;
use crate::topology::weld;

/// `mesh` with about `target` faces. Vertices at one place are joined first, and the texture
/// coordinates are dropped, because they would not fit the new faces: unwrap afterwards. Loose
/// pieces that the collapse leaves are pruned.
///
/// # Complexity
/// O(n log n) in the faces.
pub fn simplify(mesh: &Mesh, target: usize) -> Result<Mesh, String> {
    let (ids, places) = weld(mesh);
    let mut positions = vec![[0.0f32; 3]; places];
    for (i, id) in ids.iter().enumerate() {
        positions[*id] = mesh.positions[i];
    }
    let indices: Vec<u32> = mesh
        .triangles
        .iter()
        .flatten()
        .map(|i| ids[*i as usize] as u32)
        .collect();
    let bytes = typed_to_bytes(&positions);
    let adapter = VertexDataAdapter::new(bytes, 12, 0).map_err(|e| e.to_string())?;
    let kept = if mesh.triangles.len() > target {
        collapse(
            &indices,
            &adapter,
            target * 3,
            0.05,
            SimplifyOptions::Prune,
            None,
        )
    } else {
        indices
    };
    let mut out = Mesh {
        uvs: vec![[0.0, 0.0]; positions.len()],
        positions,
        triangles: kept.as_chunks::<3>().0.to_vec(),
    };
    compact(&mut out);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A flat grid of n by n squares, two faces each.
    fn grid(n: u32) -> Mesh {
        let mut mesh = Mesh::default();
        for y in 0..=n {
            for x in 0..=n {
                mesh.positions.push([x as f32, y as f32, 0.0]);
                mesh.uvs.push([x as f32 / n as f32, y as f32 / n as f32]);
            }
        }
        for y in 0..n {
            for x in 0..n {
                let i = y * (n + 1) + x;
                mesh.triangles.push([i, i + 1, i + n + 2]);
                mesh.triangles.push([i, i + n + 2, i + n + 1]);
            }
        }
        mesh
    }

    #[test]
    fn a_flat_grid_collapses_to_far_fewer_faces_and_keeps_its_corners() {
        let mesh = grid(20);
        assert_eq!(mesh.counts().0, 800);
        let light = simplify(&mesh, 100).unwrap();
        assert!(light.counts().0 <= 120, "{:?}", light.counts());
        let corners = [[0.0, 0.0], [20.0, 0.0], [0.0, 20.0], [20.0, 20.0]];
        for c in corners {
            assert!(
                light.positions.iter().any(|p| p[0] == c[0] && p[1] == c[1]),
                "the corner {c:?} is still there"
            );
        }
        let same = simplify(&mesh, 5000).unwrap();
        assert_eq!(same.counts().0, 800, "a mesh under the target is left");
    }
}
