//! Taubin smoothing: takes the dents and ripples out of a surface without letting it shrink.

use crate::Mesh;

/// How far a vertex moves towards the mean of its neighbours on the first pass.
const LAMBDA: f32 = 0.5;
/// How far it moves back on the second pass; a little more than `LAMBDA` undoes the shrinking.
const MU: f32 = -0.53;

/// Smooths `mesh` in place with `rounds` pairs of passes (shrink by `LAMBDA`, grow by `MU`).
/// A ripple a few vertices wide vanishes; a shape many vertices wide, such as a wheel or a tank,
/// stays where it is.
///
/// # Complexity
/// O(rounds · (V + F)) in the vertices and faces: the neighbour lists are built once in
/// O(F log F), then each pass visits every neighbour entry once.
pub fn taubin(mesh: &mut Mesh, rounds: usize) {
    taubin_with(mesh, LAMBDA, MU, rounds);
}

/// Like [`taubin`], with the two step sizes given: shrink by `lambda`, grow by `mu`.
///
/// # Complexity
/// O(rounds · (V + F)), as for `taubin`.
pub fn taubin_with(mesh: &mut Mesh, lambda: f32, mu: f32, rounds: usize) {
    let near = neighbours(mesh);
    let mut next = mesh.positions.clone();
    for _ in 0..rounds {
        for factor in [lambda, mu] {
            pass(&near, &mesh.positions, &mut next, factor);
            std::mem::swap(&mut mesh.positions, &mut next);
        }
    }
}

/// One pass: every vertex goes `factor` of the way to the mean of its neighbours.
///
/// # Complexity
/// O(V + E) in the vertices and edges.
fn pass(near: &[Vec<u32>], from: &[[f32; 3]], to: &mut [[f32; 3]], factor: f32) {
    for (i, list) in near.iter().enumerate() {
        let here = from[i];
        if list.is_empty() {
            to[i] = here;
            continue;
        }
        let mut mean = [0.0f32; 3];
        for &j in list {
            for (m, c) in mean.iter_mut().zip(from[j as usize]) {
                *m += c;
            }
        }
        let n = list.len() as f32;
        to[i] = std::array::from_fn(|a| here[a] + factor * (mean[a] / n - here[a]));
    }
}

/// The vertices that share an edge with each vertex, each listed once.
///
/// # Complexity
/// O(F log F): three directed edges per face, sorted per vertex.
fn neighbours(mesh: &Mesh) -> Vec<Vec<u32>> {
    let mut near = vec![Vec::new(); mesh.positions.len()];
    for t in &mesh.triangles {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            near[a as usize].push(b);
            near[b as usize].push(a);
        }
    }
    for list in &mut near {
        list.sort_unstable();
        list.dedup();
    }
    near
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A flat grid of `n` by `n` vertices with one vertex pushed up.
    fn bumpy(n: u32) -> Mesh {
        let mut positions = Vec::new();
        for y in 0..n {
            for x in 0..n {
                positions.push([x as f32, y as f32, 0.0]);
            }
        }
        let mut triangles = Vec::new();
        for y in 0..n - 1 {
            for x in 0..n - 1 {
                let i = y * n + x;
                triangles.push([i, i + 1, i + n]);
                triangles.push([i + 1, i + n + 1, i + n]);
            }
        }
        positions[(n * n / 2) as usize][2] = 1.0;
        Mesh {
            uvs: vec![[0.0; 2]; positions.len()],
            positions,
            triangles,
        }
    }

    #[test]
    fn a_dent_is_flattened_and_the_outline_stays() {
        let mut mesh = bumpy(9);
        let height = |m: &Mesh| m.positions.iter().map(|p| p[2].abs()).fold(0.0, f32::max);
        assert_eq!(height(&mesh), 1.0);
        taubin(&mut mesh, 10);
        assert!(height(&mesh) < 0.3, "the bump is mostly gone");
        let (lo, hi) = mesh
            .positions
            .iter()
            .fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p[0]), h.max(p[0])));
        assert!(lo > -0.5 && hi < 8.5, "the grid did not shrink: {lo}..{hi}");
    }
}
