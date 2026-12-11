//! Cleaning a scan: what is loose from the object and small beside it is not the object.

use std::collections::HashMap;

use crate::Mesh;

/// The root of `i` in the groups kept in `parent`, shortening the way as it goes.
///
/// # Complexity
/// O(log n) amortised.
fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// The area of the triangle `t` of `mesh`.
///
/// # Complexity
/// O(1).
fn area(mesh: &Mesh, t: [u32; 3]) -> f32 {
    let p = |i: u32| mesh.positions[i as usize];
    let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    0.5 * (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt()
}

/// Removes every piece of surface that is not joined to the rest and whose area is under `share`
/// of the biggest piece's (vertices at the same place count as joined). The faces that went.
///
/// # Complexity
/// O(n log n) in the faces and vertices.
pub fn drop_small_islands(mesh: &mut Mesh, share: f32) -> usize {
    let mut place: HashMap<[i64; 3], usize> = HashMap::new();
    let mut weld = Vec::with_capacity(mesh.positions.len());
    for p in &mesh.positions {
        let key = p.map(|v| (f64::from(v) * 1.0e6).round() as i64);
        let next = place.len();
        weld.push(*place.entry(key).or_insert(next));
    }
    let mut parent: Vec<usize> = (0..place.len()).collect();
    for t in &mesh.triangles {
        let a = root(&mut parent, weld[t[0] as usize]);
        for k in [1, 2] {
            let b = root(&mut parent, weld[t[k] as usize]);
            parent[b] = a;
        }
    }
    let mut sizes: HashMap<usize, f32> = HashMap::new();
    for t in &mesh.triangles {
        let r = root(&mut parent, weld[t[0] as usize]);
        *sizes.entry(r).or_insert(0.0) += area(mesh, *t);
    }
    let biggest = sizes.values().copied().fold(0.0, f32::max);
    let before = mesh.triangles.len();
    let keep: Vec<[u32; 3]> = mesh
        .triangles
        .iter()
        .copied()
        .filter(|t| {
            let r = root(&mut parent, weld[t[0] as usize]);
            sizes.get(&r).is_some_and(|a| *a >= share * biggest)
        })
        .collect();
    mesh.triangles = keep;
    compact(mesh);
    before - mesh.triangles.len()
}

/// Drops the vertices no face uses and renumbers the faces.
///
/// # Complexity
/// O(n) in the vertices and faces.
fn compact(mesh: &mut Mesh) {
    let mut at = vec![u32::MAX; mesh.positions.len()];
    let (mut positions, mut uvs) = (Vec::new(), Vec::new());
    for t in &mut mesh.triangles {
        for i in t.iter_mut() {
            let slot = &mut at[*i as usize];
            if *slot == u32::MAX {
                *slot = positions.len() as u32;
                positions.push(mesh.positions[*i as usize]);
                uvs.push(mesh.uvs[*i as usize]);
            }
            *i = *slot;
        }
    }
    mesh.positions = positions;
    mesh.uvs = uvs;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(at: f32, size: f32) -> Mesh {
        Mesh {
            positions: vec![
                [at, 0.0, 0.0],
                [at + size, 0.0, 0.0],
                [at + size, size, 0.0],
                [at, size, 0.0],
            ],
            uvs: vec![[0.0, 0.0]; 4],
            triangles: vec![[0, 1, 2], [0, 2, 3]],
        }
    }

    #[test]
    fn a_small_loose_piece_goes_and_the_body_stays_with_its_vertices_renumbered() {
        let mut body = square(0.0, 10.0);
        let speck = square(50.0, 0.5);
        let base = body.positions.len() as u32;
        body.positions.extend(speck.positions);
        body.uvs.extend(speck.uvs);
        body.triangles
            .extend(speck.triangles.iter().map(|t| t.map(|i| i + base)));
        assert_eq!(body.counts(), (4, 8));
        assert_eq!(drop_small_islands(&mut body, 0.03), 2);
        assert_eq!(body.counts(), (2, 4));
        assert!(body.triangles.iter().flatten().all(|i| *i < 4));
        assert_eq!(
            drop_small_islands(&mut body, 0.03),
            0,
            "nothing more to drop"
        );
    }

    #[test]
    fn two_big_pieces_both_stay_and_pieces_joined_by_a_shared_place_are_one() {
        let mut two = square(0.0, 10.0);
        let other = square(20.0, 9.0);
        let base = two.positions.len() as u32;
        two.positions.extend(other.positions);
        two.uvs.extend(other.uvs);
        two.triangles
            .extend(other.triangles.iter().map(|t| t.map(|i| i + base)));
        assert_eq!(drop_small_islands(&mut two, 0.03), 0);
        let mut welded = square(0.0, 10.0);
        // A second square whose first corner lies where the first square's corner does.
        let touching = square(10.0, 0.4);
        let base = welded.positions.len() as u32;
        welded.positions.extend(touching.positions);
        welded.uvs.extend(touching.uvs);
        welded
            .triangles
            .extend(touching.triangles.iter().map(|t| t.map(|i| i + base)));
        assert_eq!(
            drop_small_islands(&mut welded, 0.03),
            0,
            "joined at a corner"
        );
    }
}
