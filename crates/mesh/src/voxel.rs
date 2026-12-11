//! What TRELLIS.2 leaves after its networks have run: sparse voxels with a shape field and
//! colour/material attributes (saved by `mlx-spatial` as `.npz`). This module reads them, builds
//! the raw surface the shape fields describe (the "flexible dual grid": one vertex per voxel, one
//! quad around each crossed voxel edge) and samples the attributes anywhere in space.

use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

use crate::Mesh;

/// One array read from an `.npy` entry: its shape and its numbers as `f32`.
pub struct Array {
    /// The length of each dimension.
    pub shape: Vec<usize>,
    /// The values, row by row.
    pub data: Vec<f32>,
}

/// Reads the little-endian `<i4` or `<f4` array in `bytes` (an `.npy` file).
///
/// # Complexity
/// O(n) in the values.
fn read_npy(bytes: &[u8]) -> Result<Array, String> {
    if bytes.get(..6) != Some(b"\x93NUMPY") {
        return Err("not an npy array".to_owned());
    }
    let (header_len, start) = match bytes.get(6) {
        Some(1) => (
            usize::from(u16::from_le_bytes([
                *bytes.get(8).ok_or("short")?,
                *bytes.get(9).ok_or("short")?,
            ])),
            10,
        ),
        _ => (
            u32::from_le_bytes(
                bytes
                    .get(8..12)
                    .and_then(|b| b.try_into().ok())
                    .ok_or("short")?,
            ) as usize,
            12,
        ),
    };
    let header = std::str::from_utf8(bytes.get(start..start + header_len).ok_or("short")?)
        .map_err(|e| e.to_string())?;
    let int = header.contains("<i4");
    if !int && !header.contains("<f4") {
        return Err(format!("only <i4 and <f4 arrays are read: {header}"));
    }
    if header.contains("'fortran_order': True") {
        return Err("column-major arrays are not read".to_owned());
    }
    let open = header.find("'shape': (").ok_or("no shape")? + "'shape': (".len();
    let close = header[open..].find(')').ok_or("no shape")? + open;
    let shape: Vec<usize> = header[open..close]
        .split(',')
        .filter_map(|n| n.trim().parse().ok())
        .collect();
    let body = bytes.get(start + header_len..).ok_or("short")?;
    let data = body
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| {
            if int {
                i32::from_le_bytes(*c) as f32
            } else {
                f32::from_le_bytes(*c)
            }
        })
        .collect();
    Ok(Array { shape, data })
}

/// The array called `name` in the `.npz` at `path`.
///
/// # Complexity
/// O(n) in the size of the array.
pub fn read_npz(path: &Path, name: &str) -> Result<Array, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let mut entry = zip
        .by_name(&format!("{name}.npy"))
        .map_err(|e| format!("{name}: {e}"))?;
    let mut bytes = Vec::new();
    entry.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    read_npy(&bytes)
}

/// The sparse voxels of a model: where each is, and a way to find one by its place.
pub struct Voxels {
    /// The cells along each side of the grid.
    pub grid: u32,
    /// The place of each voxel as x, y, z.
    pub at: Vec<[u32; 3]>,
    find: HashMap<u64, u32>,
}

impl Voxels {
    /// The key of the cell at `x`, `y`, `z`.
    ///
    /// # Complexity
    /// O(1).
    fn key(x: i64, y: i64, z: i64) -> u64 {
        ((x + 1) as u64) << 40 | ((y + 1) as u64) << 20 | (z + 1) as u64
    }

    /// Indexes the voxels at `at` in a grid `grid` cells across.
    ///
    /// # Complexity
    /// O(v) in the voxels.
    pub fn new(grid: u32, at: Vec<[u32; 3]>) -> Self {
        let find = at
            .iter()
            .enumerate()
            .map(|(i, c)| (Self::key(c[0].into(), c[1].into(), c[2].into()), i as u32))
            .collect();
        Self { grid, at, find }
    }

    /// The number of the voxel at `x`, `y`, `z`, if there is one.
    ///
    /// # Complexity
    /// O(1) expected.
    pub fn index(&self, x: i64, y: i64, z: i64) -> Option<u32> {
        self.find.get(&Self::key(x, y, z)).copied()
    }

    /// The attributes (`width` numbers per voxel, in `values`) at `p`, a point of the unit cube
    /// centred on the origin: the average of the (up to eight) voxels whose centres surround it,
    /// each weighted by how near it is, over the voxels that exist. `None` if none does.
    ///
    /// # Complexity
    /// O(w) for width w.
    pub fn sample(&self, values: &[f32], width: usize, p: [f32; 3]) -> Option<Vec<f32>> {
        let g = self.grid as f32;
        let q = p.map(|c| (c + 0.5) * g - 0.5);
        let base = q.map(|c| c.floor() as i64);
        let frac = [
            q[0] - base[0] as f32,
            q[1] - base[1] as f32,
            q[2] - base[2] as f32,
        ];
        let (mut sum, mut total) = (vec![0.0f32; width], 0.0f32);
        for corner in 0..8 {
            let d = [corner & 1, (corner >> 1) & 1, (corner >> 2) & 1];
            let Some(i) = self.index(base[0] + d[0], base[1] + d[1], base[2] + d[2]) else {
                continue;
            };
            let w: f32 = (0..3)
                .map(|a| if d[a] == 1 { frac[a] } else { 1.0 - frac[a] })
                .product();
            for (s, v) in sum.iter_mut().zip(values.iter().skip(i as usize * width)) {
                *s += w * v;
            }
            total += w;
        }
        (total > 1.0e-6).then(|| sum.into_iter().map(|s| s / total).collect())
    }
}

/// The three voxels that share a crossed edge with a voxel (and the voxel itself), going around
/// the edge, for an edge along x, y and z.
const AROUND: [[[i64; 3]; 4]; 3] = [
    [[0, 0, 0], [0, 0, 1], [0, 1, 1], [0, 1, 0]],
    [[0, 0, 0], [1, 0, 0], [1, 0, 1], [0, 0, 1]],
    [[0, 0, 0], [0, 1, 0], [1, 1, 0], [1, 0, 0]],
];

/// The raw surface the shape fields describe. `fields` holds seven numbers per voxel: where the
/// voxel's vertex sits inside its cell (three, through a stretched sigmoid), which of its three
/// edges the surface crosses (three, positive means crossed), and a weight that picks the better
/// diagonal of each quad. The vertices are in the unit cube centred on the origin.
///
/// # Complexity
/// O(v) in the voxels.
pub fn dual_grid_mesh(voxels: &Voxels, fields: &[f32]) -> Mesh {
    let grid = voxels.grid as f32;
    let at = |i: usize| fields.get(i * 7..i * 7 + 7).unwrap_or(&[0.0; 7]).to_vec();
    let positions: Vec<[f32; 3]> = voxels
        .at
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let f = at(i);
            std::array::from_fn(|a| {
                let inside = 2.0 / (1.0 + (-f[a]).exp()) - 0.5;
                (c[a] as f32 + inside) / grid - 0.5
            })
        })
        .collect();
    let weight: Vec<f32> = (0..voxels.at.len())
        .map(|i| {
            let x = at(i)[6];
            if x > 20.0 { x } else { x.exp().ln_1p() }
        })
        .collect();
    let mut triangles = Vec::new();
    for (i, c) in voxels.at.iter().enumerate() {
        let f = at(i);
        for axis in 0..3 {
            if f[3 + axis] <= 0.0 {
                continue;
            }
            let mut quad = [0u32; 4];
            let mut complete = true;
            for (k, d) in AROUND[axis].iter().enumerate() {
                let found = voxels.index(
                    i64::from(c[0]) + d[0],
                    i64::from(c[1]) + d[1],
                    i64::from(c[2]) + d[2],
                );
                match found {
                    Some(j) => quad[k] = j,
                    None => {
                        complete = false;
                        break;
                    }
                }
            }
            if !complete {
                continue;
            }
            let w = quad.map(|j| weight[j as usize]);
            if w[0] * w[2] > w[1] * w[3] {
                triangles.push([quad[0], quad[1], quad[2]]);
                triangles.push([quad[0], quad[2], quad[3]]);
            } else {
                triangles.push([quad[0], quad[1], quad[3]]);
                triangles.push([quad[3], quad[1], quad[2]]);
            }
        }
    }
    let uvs = vec![[0.0; 2]; positions.len()];
    let mut mesh = Mesh {
        positions,
        uvs,
        triangles,
    };
    crate::clean::compact(&mut mesh);
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_npy_array_is_read_and_the_trilinear_sample_blends_the_voxels_around() {
        // A version 1 header for a 2 by 2 float array.
        let mut header = b"{'descr': '<f4', 'fortran_order': False, 'shape': (2, 2), }".to_vec();
        while !(10 + header.len() + 1).is_multiple_of(64) {
            header.push(b' ');
        }
        header.push(b'\n');
        let mut bytes = b"\x93NUMPY\x01\x00".to_vec();
        bytes.extend((header.len() as u16).to_le_bytes());
        bytes.extend(&header);
        for v in [1.0f32, 2.0, 3.0, 4.0] {
            bytes.extend(v.to_le_bytes());
        }
        let array = read_npy(&bytes).unwrap();
        assert_eq!(
            (array.shape.clone(), array.data.clone()),
            (vec![2, 2], vec![1.0, 2.0, 3.0, 4.0])
        );
        assert!(read_npy(b"nope").is_err());
        // Two voxels side by side in a grid of 2: the middle of them is their mean.
        let voxels = Voxels::new(2, vec![[0, 0, 0], [1, 0, 0]]);
        let both = voxels
            .sample(&[10.0, 30.0], 1, [0.0, -0.25, -0.25])
            .unwrap();
        assert!((both[0] - 20.0).abs() < 1.0e-3, "{both:?}");
        assert!(voxels.sample(&[10.0, 30.0], 1, [0.0, 0.4, 0.4]).is_none());
    }
}
