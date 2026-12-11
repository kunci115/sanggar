//! Narrow-band remeshing: a raw surface with cracks and non-manifold edges becomes the closed,
//! consistently wound surface a fixed number of voxels away from it. This is the algorithm of
//! CuMesh's `remesh_narrow_band_dc` (MIT) that WanGP runs on TRELLIS.2 meshes: dual contouring of
//! (unsigned distance − band) on a voxel grid, with the inner offset shells of solid parts dropped.

use std::sync::atomic::{AtomicU32, Ordering};

use rayon::prelude::*;

use crate::Mesh;
use crate::bvh::{cross, dot};
use crate::topology::{pieces, weld};

type V = [f32; 3];

/// `a` minus `b`.
///
/// # Complexity
/// O(1).
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// The distance from `p` to the triangle `abc` (Ericson, Real-Time Collision Detection 5.1.5).
///
/// # Complexity
/// O(1).
fn point_triangle(p: V, a: V, b: V, c: V) -> f32 {
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    let at = |q: V| dot(sub(p, q), sub(p, q)).sqrt();
    if d1 <= 0.0 && d2 <= 0.0 {
        return at(a);
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return at(b);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return at([a[0] + v * ab[0], a[1] + v * ab[1], a[2] + v * ab[2]]);
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return at(c);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return at([a[0] + w * ac[0], a[1] + w * ac[1], a[2] + w * ac[2]]);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        let bc = sub(c, b);
        return at([b[0] + w * bc[0], b[1] + w * bc[1], b[2] + w * bc[2]]);
    }
    let sum = va + vb + vc;
    let (v, w) = (vb / sum, vc / sum);
    at([
        a[0] + ab[0] * v + ac[0] * w,
        a[1] + ab[1] * v + ac[1] * w,
        a[2] + ab[2] * v + ac[2] * w,
    ])
}

/// Splits `t` at the middle of its longest edge until every edge is at most `longest` long.
///
/// # Complexity
/// O(k) for the k triangles it ends in; k is at most about (edge / longest)².
fn split(t: [V; 3], longest: f32, out: &mut Vec<[V; 3]>) {
    let len = |a: V, b: V| dot(sub(a, b), sub(a, b)).sqrt();
    let edges = [len(t[0], t[1]), len(t[1], t[2]), len(t[2], t[0])];
    let (k, &max) = edges
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .unwrap_or((0, &0.0));
    if max <= longest {
        out.push(t);
        return;
    }
    let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
    let m = [
        (a[0] + b[0]) * 0.5,
        (a[1] + b[1]) * 0.5,
        (a[2] + b[2]) * 0.5,
    ];
    split([a, m, c], longest, out);
    split([m, b, c], longest, out);
}

/// The corners of a grid of `dims` cells a side, as the number each has in the flat arrays.
struct Grid {
    dims: [usize; 3],
}

impl Grid {
    /// The number of the corner at `x`, `y`, `z`.
    ///
    /// # Complexity
    /// O(1).
    fn index(&self, x: usize, y: usize, z: usize) -> usize {
        (z * self.dims[1] + y) * self.dims[0] + x
    }
}

/// The eight corners of a cell, as offsets from its lowest corner.
const CORNERS: [[usize; 3]; 8] = [
    [0, 0, 0],
    [1, 0, 0],
    [0, 1, 0],
    [1, 1, 0],
    [0, 0, 1],
    [1, 0, 1],
    [0, 1, 1],
    [1, 1, 1],
];

/// The closed surface `band` voxels from `mesh`, on a grid whose longest side is `resolution`
/// voxels across. Its faces wind outward. The inner shells that solid parts leave (pieces of
/// negative volume) are dropped. The result has no texture coordinates.
///
/// # Complexity
/// O(f·(e/h + 2r)³ + R³): the splat touches the (2r + e/h)³ corners around each of the f faces
/// (edge length e, voxel size h, reach r), and the cell scan visits the R³ cells once.
pub fn remesh_narrow_band(mesh: &Mesh, resolution: usize, band: f32) -> Result<Mesh, String> {
    remesh_shell(mesh, resolution, band).map(|(shell, _)| shell)
}

/// Like `remesh_narrow_band`, and also how far (in the units of `mesh`) the shell stands from the
/// surface: the band, in voxels, times the voxel size.
///
/// # Complexity
/// O(f·(e/h + 2r)³ + R³), the same as `remesh_narrow_band`.
pub fn remesh_shell(mesh: &Mesh, resolution: usize, band: f32) -> Result<(Mesh, f32), String> {
    if mesh.triangles.is_empty() || resolution < 8 {
        return Err("nothing to remesh, or a grid under 8".to_owned());
    }
    let reach = band + 1.0;
    let margin = reach.ceil() + 2.0;
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in &mesh.positions {
        for a in 0..3 {
            lo[a] = lo[a].min(p[a]);
            hi[a] = hi[a].max(p[a]);
        }
    }
    let extent = (0..3).map(|a| hi[a] - lo[a]).fold(0.0f32, f32::max);
    if extent <= 0.0 || resolution as f32 <= 2.0 * margin + 2.0 {
        return Err("the grid is too small for the band".to_owned());
    }
    let scale = (resolution as f32 - 2.0 * margin) / extent;
    let to_grid = |p: V| -> V { std::array::from_fn(|a| (p[a] - lo[a]) * scale + margin) };
    let dims = [resolution; 3];
    let grid = Grid { dims };
    let total = resolution.pow(3);
    let udf: Vec<AtomicU32> = (0..total)
        .map(|_| AtomicU32::new(f32::MAX.to_bits()))
        .collect();
    // Splat: each triangle (cut small first, so that its box is thin) lowers the distance of the
    // corners within reach of it. Positive floats order as their bits do, so a minimum is exact.
    mesh.triangles.par_iter().for_each(|t| {
        let corners = t.map(|i| to_grid(mesh.positions[i as usize]));
        let mut small = Vec::new();
        split(corners, 3.0, &mut small);
        for s in small {
            let mut low = [0usize; 3];
            let mut high = [0usize; 3];
            for a in 0..3 {
                let (mn, mx) = (
                    s[0][a].min(s[1][a]).min(s[2][a]),
                    s[0][a].max(s[1][a]).max(s[2][a]),
                );
                low[a] = (mn - reach).floor().max(0.0) as usize;
                high[a] = ((mx + reach).ceil() as usize).min(resolution - 1);
            }
            for z in low[2]..=high[2] {
                for y in low[1]..=high[1] {
                    for x in low[0]..=high[0] {
                        let d = point_triangle([x as f32, y as f32, z as f32], s[0], s[1], s[2]);
                        if d <= reach {
                            udf[grid.index(x, y, z)].fetch_min(d.to_bits(), Ordering::Relaxed);
                        }
                    }
                }
            }
        }
    });
    // Corners no face came within reach of are as far as reach: outside the band for certain.
    let value: Vec<f32> = udf
        .iter()
        .map(|d| {
            let d = f32::from_bits(d.load(Ordering::Relaxed));
            d.min(reach) - band
        })
        .collect();
    drop(udf);
    // Cells whose eight corners are all known and change sign get one vertex: the mean of the
    // places where the edges of the cell cross zero.
    let cells = resolution - 1;
    let found: Vec<(usize, V)> = (0..cells)
        .into_par_iter()
        .flat_map_iter(|z| {
            let value = &value;
            let grid = &grid;
            (0..cells).flat_map(move |y| {
                (0..cells).filter_map(move |x| {
                    let v: [f32; 8] =
                        CORNERS.map(|c| value[grid.index(x + c[0], y + c[1], z + c[2])]);
                    let negative = v.iter().filter(|&&d| d < 0.0).count();
                    if negative == 0 || negative == 8 {
                        return None;
                    }
                    let (mut sum, mut hits) = ([0.0f32; 3], 0.0f32);
                    for i in 0..8 {
                        for j in i + 1..8 {
                            let different =
                                (0..3).filter(|&a| CORNERS[i][a] != CORNERS[j][a]).count();
                            if different != 1 || (v[i] < 0.0) == (v[j] < 0.0) {
                                continue;
                            }
                            let t = (-v[i] / (v[j] - v[i])).clamp(0.0, 1.0);
                            for a in 0..3 {
                                sum[a] += CORNERS[i][a] as f32
                                    + t * (CORNERS[j][a] as f32 - CORNERS[i][a] as f32);
                            }
                            hits += 1.0;
                        }
                    }
                    let at = [
                        x as f32 + sum[0] / hits,
                        y as f32 + sum[1] / hits,
                        z as f32 + sum[2] / hits,
                    ];
                    Some((grid.index(x, y, z), at))
                })
            })
        })
        .collect();
    let mut slot = vec![u32::MAX; total];
    let mut positions: Vec<V> = Vec::with_capacity(found.len());
    for (cell, at) in &found {
        slot[*cell] = positions.len() as u32;
        positions.push(*at);
    }
    // A quad around every grid edge that crosses zero, joining the four cells that share it.
    let mut triangles: Vec<[u32; 3]> = Vec::new();
    for axis in 0..3 {
        let (b, c) = ((axis + 1) % 3, (axis + 2) % 3);
        for z in 1..cells {
            for y in 1..cells {
                for x in 1..cells {
                    let at = [x, y, z];
                    let mut end = at;
                    end[axis] += 1;
                    let (lo_v, hi_v) = (
                        value[grid.index(at[0], at[1], at[2])],
                        value[grid.index(end[0], end[1], end[2])],
                    );
                    if (lo_v < 0.0) == (hi_v < 0.0) {
                        continue;
                    }
                    // The four cells around the edge, counter-clockwise seen from +axis.
                    let ring = [(0usize, 0usize), (1, 0), (1, 1), (0, 1)];
                    let mut quad = [0u32; 4];
                    let mut complete = true;
                    for (k, (db, dc)) in ring.iter().enumerate() {
                        let mut cell = at;
                        cell[b] -= db;
                        cell[c] -= dc;
                        let s = slot[grid.index(cell[0], cell[1], cell[2])];
                        if s == u32::MAX {
                            complete = false;
                            break;
                        }
                        quad[k] = s;
                    }
                    if !complete {
                        continue;
                    }
                    // Outward is toward the positive values.
                    let mut up = [0.0f32; 3];
                    up[axis] = if lo_v < 0.0 { 1.0 } else { -1.0 };
                    let normal = |i: u32, j: u32, k: u32| {
                        let p = |n: u32| positions[n as usize];
                        cross(sub(p(j), p(i)), sub(p(k), p(i)))
                    };
                    let n = normal(quad[0], quad[1], quad[2]);
                    if dot(n, up) < 0.0 {
                        quad.reverse();
                    }
                    // Split along the diagonal whose two faces agree better.
                    let agree = |s: [[u32; 3]; 2]| {
                        dot(
                            normal(s[0][0], s[0][1], s[0][2]),
                            normal(s[1][0], s[1][1], s[1][2]),
                        )
                    };
                    let (a02, a13) = (
                        [[quad[0], quad[1], quad[2]], [quad[0], quad[2], quad[3]]],
                        [[quad[0], quad[1], quad[3]], [quad[3], quad[1], quad[2]]],
                    );
                    let pick = if agree(a02) >= agree(a13) { a02 } else { a13 };
                    triangles.extend(pick);
                }
            }
        }
    }
    drop(value);
    let mut out = Mesh {
        positions: positions
            .into_iter()
            .map(|p| std::array::from_fn(|a| (p[a] - margin) / scale + lo[a]))
            .collect(),
        uvs: Vec::new(),
        triangles,
    };
    out.uvs = vec![[0.0, 0.0]; out.positions.len()];
    crate::clean::compact(&mut out);
    drop_inner_shells(&mut out);
    Ok((out, band / scale))
}

/// Removes the pieces whose signed volume is not positive: with outward windings those are the
/// inner offsets of solid parts, which face a cavity.
///
/// # Complexity
/// O(n log n) in the faces.
fn drop_inner_shells(mesh: &mut Mesh) {
    let (ids, places) = weld(mesh);
    let (piece, count) = pieces(mesh, &ids, places);
    let mut volume = vec![0.0f64; count];
    for (face, t) in mesh.triangles.iter().enumerate() {
        let p = |i: u32| mesh.positions[i as usize].map(f64::from);
        let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
        let cr = [
            b[1] * c[2] - b[2] * c[1],
            b[2] * c[0] - b[0] * c[2],
            b[0] * c[1] - b[1] * c[0],
        ];
        volume[piece[face]] += a[0] * cr[0] + a[1] * cr[1] + a[2] * cr[2];
    }
    let mut face = 0;
    mesh.triangles.retain(|_| {
        let keep = volume[piece[face]] > 0.0;
        face += 1;
        keep
    });
    crate::clean::compact(mesh);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// A sphere of radius 1 as a latitude-longitude mesh.
    fn sphere() -> Mesh {
        let (rings, around) = (16usize, 24usize);
        let mut positions = vec![[0.0, 0.0, 1.0]];
        for i in 1..rings {
            let phi = std::f32::consts::PI * i as f32 / rings as f32;
            for j in 0..around {
                let theta = std::f32::consts::TAU * j as f32 / around as f32;
                positions.push([phi.sin() * theta.cos(), phi.sin() * theta.sin(), phi.cos()]);
            }
        }
        positions.push([0.0, 0.0, -1.0]);
        let ring = |i: usize, j: usize| (1 + (i - 1) * around + j % around) as u32;
        let mut triangles = Vec::new();
        for j in 0..around {
            triangles.push([0, ring(1, j), ring(1, j + 1)]);
            triangles.push([
                (positions.len() - 1) as u32,
                ring(rings - 1, j + 1),
                ring(rings - 1, j),
            ]);
        }
        for i in 1..rings - 1 {
            for j in 0..around {
                triangles.push([ring(i, j), ring(i + 1, j), ring(i + 1, j + 1)]);
                triangles.push([ring(i, j), ring(i + 1, j + 1), ring(i, j + 1)]);
            }
        }
        let uvs = vec![[0.0; 2]; positions.len()];
        Mesh {
            positions,
            uvs,
            triangles,
        }
    }

    #[test]
    fn a_sphere_becomes_a_closed_outward_shell_a_band_away() {
        let mut open = sphere();
        // Make it hard: take a patch of faces out, so the input has a hole.
        open.triangles.truncate(open.triangles.len() - 2);
        let out = remesh_narrow_band(&open, 48, 1.5).unwrap();
        let mut edges: HashMap<(u32, u32), i32> = HashMap::new();
        for t in &out.triangles {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                *edges.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
        let mut tally: HashMap<i32, usize> = HashMap::new();
        for n in edges.values() {
            *tally.entry(*n).or_default() += 1;
        }
        assert!(
            edges.values().all(|&n| n == 2),
            "closed and manifold: {tally:?} of {} faces",
            out.triangles.len()
        );
        let (mut volume, mut far) = (0.0f64, 0.0f32);
        for t in &out.triangles {
            let p = |i: u32| out.positions[i as usize];
            let (a, b, c) = (
                p(t[0]).map(f64::from),
                p(t[1]).map(f64::from),
                p(t[2]).map(f64::from),
            );
            let cr = [
                b[1] * c[2] - b[2] * c[1],
                b[2] * c[0] - b[0] * c[2],
                b[0] * c[1] - b[1] * c[0],
            ];
            volume += (a[0] * cr[0] + a[1] * cr[1] + a[2] * cr[2]) / 6.0;
        }
        for p in &out.positions {
            far = far.max((p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt());
        }
        assert!(
            volume > 3.5,
            "it winds outward and holds the ball: {volume}"
        );
        assert!(
            far > 1.02 && far < 1.3,
            "the shell is a little outside: {far}"
        );
        assert!(remesh_narrow_band(&Mesh::default(), 48, 1.0).is_err());
    }
}
