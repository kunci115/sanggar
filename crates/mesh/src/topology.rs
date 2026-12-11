//! What a mesh's faces are joined to: vertices at one place count as one.

use std::collections::HashMap;

use crate::Mesh;

/// A number for each vertex such that vertices at the same place share it, and how many places
/// there are. Places are compared to a millionth of a metre.
///
/// # Complexity
/// O(n) in the vertices.
pub(crate) fn weld(mesh: &Mesh) -> (Vec<usize>, usize) {
    let mut place: HashMap<[i64; 3], usize> = HashMap::new();
    let mut ids = Vec::with_capacity(mesh.positions.len());
    for p in &mesh.positions {
        let key = p.map(|v| (f64::from(v) * 1.0e6).round() as i64);
        let next = place.len();
        ids.push(*place.entry(key).or_insert(next));
    }
    (ids, place.len())
}

/// The root of `i` in the groups kept in `parent`, shortening the way as it goes.
///
/// # Complexity
/// O(log n) amortised.
pub(crate) fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// The piece of surface each face belongs to (faces that share a place are joined), numbered from
/// 0, and how many pieces there are.
///
/// # Complexity
/// O(n log n) in the faces.
pub(crate) fn pieces(mesh: &Mesh, ids: &[usize], places: usize) -> (Vec<usize>, usize) {
    let mut parent: Vec<usize> = (0..places).collect();
    for t in &mesh.triangles {
        let a = root(&mut parent, ids[t[0] as usize]);
        for k in [1, 2] {
            let b = root(&mut parent, ids[t[k] as usize]);
            parent[b] = a;
        }
    }
    let mut number: HashMap<usize, usize> = HashMap::new();
    let face = mesh
        .triangles
        .iter()
        .map(|t| {
            let r = root(&mut parent, ids[t[0] as usize]);
            let next = number.len();
            *number.entry(r).or_insert(next)
        })
        .collect();
    (face, number.len())
}

/// Smooth normals: each vertex gets the area-weighted mean of the faces around its place, so the
/// two sides of a texture seam shade as one.
///
/// # Complexity
/// O(n) in the faces and vertices.
pub(crate) fn smooth_normals(mesh: &Mesh) -> Vec<[f32; 3]> {
    let (ids, places) = weld(mesh);
    let mut sums = vec![[0.0f32; 3]; places];
    for t in &mesh.triangles {
        let p = |i: u32| mesh.positions[i as usize];
        let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let n = crate::bvh::cross(u, v);
        for i in t {
            for (s, x) in sums[ids[*i as usize]].iter_mut().zip(n) {
                *s += x;
            }
        }
    }
    ids.iter()
        .map(|id| {
            let n = sums[*id];
            let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if length > 0.0 {
                n.map(|x| x / length)
            } else {
                [0.0, 0.0, 1.0]
            }
        })
        .collect()
}
