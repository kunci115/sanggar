//! Texture coordinates by charts that are nearly flat: faces whose normals agree are grown into
//! one chart, each chart is flattened by projecting it along its mean normal and turned to take
//! the least room, and the charts are packed into one square picture at one texel density. This
//! is the idea of Blender's Smart UV Project, in Rust, with the normal limit as the only knob.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

use crate::Mesh;
use crate::bvh::{cross, dot};
use crate::topology::weld;

type V = [f32; 3];

/// `v` made one long.
///
/// # Complexity
/// O(1).
fn unit(v: V) -> V {
    let l = dot(v, v).sqrt();
    if l > 1.0e-20 {
        [v[0] / l, v[1] / l, v[2] / l]
    } else {
        [0.0, 0.0, 1.0]
    }
}

/// An orderable number from a non-negative `f32`.
///
/// # Complexity
/// O(1).
fn order(x: f32) -> u32 {
    x.max(0.0).to_bits()
}

/// How many times the face normals are averaged with their neighbours' before charts are grown.
const SMOOTHING: usize = 3;

/// A chart: its faces, and the way it is flattened.
struct Chart {
    faces: Vec<u32>,
    axis: V,
}

/// Cuts the faces into charts of nearly one direction: a face joins a chart when its normal is
/// within `limit` (a cosine) of the chart's mean normal and `loose` of the normal it started from.
///
/// # Complexity
/// O(n log n) in the faces: each face is queued once for each neighbour.
fn grow(
    normals: &[V],
    areas: &[f32],
    neighbours: &[Vec<u32>],
    allowed: &[bool],
    limit: f32,
    loose: f32,
) -> Vec<Chart> {
    let mut order_of: Vec<u32> = (0..normals.len() as u32)
        .filter(|&f| allowed[f as usize])
        .collect();
    order_of.sort_by(|&a, &b| areas[b as usize].total_cmp(&areas[a as usize]));
    let mut taken: Vec<bool> = allowed.iter().map(|&a| !a).collect();
    let mut charts = Vec::new();
    for &seed in &order_of {
        if taken[seed as usize] {
            continue;
        }
        let start = normals[seed as usize];
        let mut sum = start.map(|x| x * areas[seed as usize]);
        let mut faces = vec![seed];
        taken[seed as usize] = true;
        let mut heap = BinaryHeap::new();
        let push =
            |heap: &mut BinaryHeap<Reverse<(u32, u32)>>, face: u32, axis: V, taken: &[bool]| {
                for &next in &neighbours[face as usize] {
                    if !taken[next as usize] {
                        let cost = 1.0 - dot(normals[next as usize], unit(axis));
                        heap.push(Reverse((order(cost), next)));
                    }
                }
            };
        push(&mut heap, seed, sum, &taken);
        while let Some(Reverse((_, face))) = heap.pop() {
            if taken[face as usize] {
                continue;
            }
            let n = normals[face as usize];
            if dot(n, unit(sum)) < limit || dot(n, start) < loose {
                continue;
            }
            taken[face as usize] = true;
            faces.push(face);
            for a in 0..3 {
                sum[a] += n[a] * areas[face as usize];
            }
            push(&mut heap, face, sum, &taken);
        }
        charts.push(Chart {
            faces,
            axis: unit(sum),
        });
    }
    charts
}

/// Folds each chart that is tiny into the neighbour it shares most edges with, when every one of
/// its faces still looks along that neighbour's direction (so that flattening stays one-to-one).
///
/// # Complexity
/// O(n log n) in the faces.
fn merge_small(
    charts: Vec<Chart>,
    normals: &[V],
    areas: &[f32],
    neighbours: &[Vec<u32>],
) -> Vec<Chart> {
    let total: f32 = areas.iter().sum();
    let mut chart_of = vec![0u32; normals.len()];
    for (c, chart) in charts.iter().enumerate() {
        for &f in &chart.faces {
            chart_of[f as usize] = c as u32;
        }
    }
    let area_of = |chart: &Chart| chart.faces.iter().map(|&f| areas[f as usize]).sum::<f32>();
    let mut order_of: Vec<usize> = (0..charts.len()).collect();
    let sizes: Vec<f32> = charts.iter().map(area_of).collect();
    order_of.sort_by(|&a, &b| sizes[a].total_cmp(&sizes[b]));
    let mut into: Vec<u32> = (0..charts.len() as u32).collect();
    let find = |into: &Vec<u32>, mut c: u32| {
        while into[c as usize] != c {
            c = into[c as usize];
        }
        c
    };
    for &c in &order_of {
        if sizes[c] > 0.004 * total && charts[c].faces.len() > 12 {
            continue;
        }
        let mut shared: HashMap<u32, u32> = HashMap::new();
        for &f in &charts[c].faces {
            for &g in &neighbours[f as usize] {
                let other = find(&into, chart_of[g as usize]);
                if other != find(&into, c as u32) {
                    *shared.entry(other).or_default() += 1;
                }
            }
        }
        let best = shared
            .iter()
            .filter(|&(&o, _)| {
                charts[c]
                    .faces
                    .iter()
                    .all(|&f| dot(normals[f as usize], charts[o as usize].axis) > 0.2)
            })
            .max_by_key(|&(&o, &n)| (n, Reverse(o)))
            .map(|(&o, _)| o);
        if let Some(o) = best {
            into[c] = o;
        }
    }
    let mut merged: HashMap<u32, Vec<u32>> = HashMap::new();
    for (c, chart) in charts.iter().enumerate() {
        merged
            .entry(find(&into, c as u32))
            .or_default()
            .extend(&chart.faces);
    }
    let mut keys: Vec<u32> = merged.keys().copied().collect();
    keys.sort_unstable();
    keys.into_iter()
        .map(|k| {
            let faces = merged.remove(&k).unwrap_or_default();
            let mut sum = [0.0f32; 3];
            for &f in &faces {
                for a in 0..3 {
                    sum[a] += normals[f as usize][a] * areas[f as usize];
                }
            }
            Chart {
                faces,
                axis: unit(sum),
            }
        })
        .collect()
}

/// Takes out of every chart the faces that look away from its direction (they would be turned
/// over by the flattening), and grows new charts from them with their own normals.
///
/// # Complexity
/// O(n log n) in the faces.
fn cleave(
    charts: Vec<Chart>,
    normals: &[V],
    areas: &[f32],
    neighbours: &[Vec<u32>],
    limit: f32,
) -> Vec<Chart> {
    let mut kept = Vec::new();
    let mut pool = vec![false; normals.len()];
    for chart in charts {
        let (good, bad): (Vec<u32>, Vec<u32>) = chart
            .faces
            .iter()
            .partition(|&&f| dot(normals[f as usize], chart.axis) >= 0.25);
        for f in bad {
            pool[f as usize] = true;
        }
        if !good.is_empty() {
            kept.push(Chart {
                faces: good,
                axis: chart.axis,
            });
        }
    }
    kept.extend(grow(
        normals,
        areas,
        neighbours,
        &pool,
        limit,
        limit.min(0.2),
    ));
    kept
}

/// A chart flattened: where each of its vertices lies in the plane, and the box around them.
struct Flat {
    vertices: Vec<u32>,
    at: Vec<[f32; 2]>,
    size: [f32; 2],
}

/// Projects `chart` along its axis, turned so that the box around it is as small as the principal
/// directions of its points allow.
///
/// # Complexity
/// O(n) in the chart's faces.
fn flatten(chart: &Chart, mesh: &Mesh) -> Flat {
    let a = chart.axis;
    let r = if a[0].abs() < 0.6 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let u0 = unit(cross(a, r));
    let v0 = cross(a, u0);
    let mut seen: HashMap<u32, usize> = HashMap::new();
    let mut vertices = Vec::new();
    let mut at = Vec::new();
    for &f in &chart.faces {
        for &i in &mesh.triangles[f as usize] {
            seen.entry(i).or_insert_with(|| {
                let p = mesh.positions[i as usize];
                vertices.push(i);
                at.push([dot(p, u0), dot(p, v0)]);
                at.len() - 1
            });
        }
    }
    let n = at.len().max(1) as f32;
    let mean = at
        .iter()
        .fold([0.0f32; 2], |s, p| [s[0] + p[0] / n, s[1] + p[1] / n]);
    let (mut cxx, mut cyy, mut cxy) = (0.0f32, 0.0f32, 0.0f32);
    for p in &at {
        let d = [p[0] - mean[0], p[1] - mean[1]];
        cxx += d[0] * d[0];
        cyy += d[1] * d[1];
        cxy += d[0] * d[1];
    }
    let theta = 0.5 * (2.0 * cxy).atan2(cxx - cyy);
    let (s, c) = theta.sin_cos();
    for p in &mut at {
        *p = [c * p[0] + s * p[1], -s * p[0] + c * p[1]];
    }
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    for p in &at {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    for p in &mut at {
        *p = [p[0] - lo[0], p[1] - lo[1]];
    }
    Flat {
        vertices,
        at,
        size: [(hi[0] - lo[0]).max(1.0e-6), (hi[1] - lo[1]).max(1.0e-6)],
    }
}

/// Where each box goes in a square of `side` texels, in shelves, tallest first; `None` if they
/// do not fit.
///
/// # Complexity
/// O(c) in the boxes (the order is kept by the caller).
fn shelves(boxes: &[[f32; 2]], order_of: &[usize], side: f32) -> Option<Vec<[f32; 2]>> {
    let mut put = vec![[0.0f32; 2]; boxes.len()];
    let (mut x, mut y, mut row) = (0.0f32, 0.0f32, 0.0f32);
    for &i in order_of {
        let [w, h] = boxes[i];
        if w > side {
            return None;
        }
        if x + w > side {
            y += row;
            x = 0.0;
            row = 0.0;
        }
        if row == 0.0 {
            row = h;
        }
        if y + h > side {
            return None;
        }
        put[i] = [x, y];
        x += w;
    }
    Some(put)
}

/// `mesh` with texture coordinates for a picture of `size` by `size` pixels, from charts whose
/// normals stay within `angle` degrees of their mean. Vertices on seams are doubled; faces keep
/// their order; coordinates run from the bottom left.
///
/// # Complexity
/// O(n log n + c log c · b) in the faces and the c charts, with b bisection steps (about 24).
pub fn smart_unwrap(mesh: &Mesh, size: u32, angle: f32) -> Result<Mesh, String> {
    if mesh.triangles.is_empty() {
        return Err("no faces to unwrap".to_owned());
    }
    let (normals, areas): (Vec<V>, Vec<f32>) = mesh
        .triangles
        .iter()
        .map(|t| {
            let p = |i: u32| mesh.positions[i as usize];
            let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
            let n = cross(
                [b[0] - a[0], b[1] - a[1], b[2] - a[2]],
                [c[0] - a[0], c[1] - a[1], c[2] - a[2]],
            );
            (unit(n), 0.5 * dot(n, n).sqrt())
        })
        .unzip();
    let (ids, _) = weld(mesh);
    let mut edge: HashMap<(usize, usize), Vec<u32>> = HashMap::new();
    for (f, t) in mesh.triangles.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (ids[t[k] as usize], ids[t[(k + 1) % 3] as usize]);
            edge.entry((a.min(b), a.max(b))).or_default().push(f as u32);
        }
    }
    let mut neighbours: Vec<Vec<u32>> = vec![Vec::new(); mesh.triangles.len()];
    for faces in edge.values() {
        for &a in faces {
            for &b in faces {
                if a != b {
                    neighbours[a as usize].push(b);
                }
            }
        }
    }
    // Chart growth reads normals smoothed over the faces around, so the grain of a bumpy surface
    // does not cut it into crumbs; the flattening below uses the faces' own.
    let mut calm = normals.clone();
    for _ in 0..SMOOTHING {
        calm = (0..calm.len())
            .map(|f| {
                let mut sum = calm[f].map(|x| x * areas[f]);
                for &g in &neighbours[f] {
                    for a in 0..3 {
                        sum[a] += calm[g as usize][a] * areas[g as usize];
                    }
                }
                unit(sum)
            })
            .collect();
    }
    let limit = angle.to_radians().cos();
    let every = vec![true; calm.len()];
    let charts = grow(&calm, &areas, &neighbours, &every, limit, limit.min(0.2));
    let charts = merge_small(charts, &calm, &areas, &neighbours);
    let charts = cleave(charts, &normals, &areas, &neighbours, limit);
    let flats: Vec<Flat> = charts.iter().map(|c| flatten(c, mesh)).collect();
    // The largest density at which the charts, with a margin of 4 texels, fit.
    let pad = 4.0f32;
    let side = size as f32;
    let boxes_at = |scale: f32| -> Vec<[f32; 2]> {
        flats
            .iter()
            .map(|f| [f.size[0] * scale + 2.0 * pad, f.size[1] * scale + 2.0 * pad])
            .collect()
    };
    let (mut low, mut high) = (
        0.0f32,
        side / flats
            .iter()
            .map(|f| f.size[0].min(f.size[1]))
            .fold(f32::MAX, f32::min)
            .max(1.0e-6),
    );
    let big = flats
        .iter()
        .map(|f| f.size[0].max(f.size[1]))
        .fold(0.0f32, f32::max);
    high = high.min(side / big.max(1.0e-6));
    let mut best: Option<(f32, Vec<[f32; 2]>)> = None;
    for _ in 0..24 {
        let mid = 0.5 * (low + high);
        let boxes = boxes_at(mid);
        let mut order_of: Vec<usize> = (0..boxes.len()).collect();
        order_of.sort_by(|&a, &b| boxes[b][1].total_cmp(&boxes[a][1]));
        match shelves(&boxes, &order_of, side) {
            Some(put) => {
                best = Some((mid, put));
                low = mid;
            }
            None => high = mid,
        }
    }
    let (scale, put) = best.ok_or("the charts do not fit the picture")?;
    let mut out = Mesh::default();
    for (c, chart) in charts.iter().enumerate() {
        let flat = &flats[c];
        let mut renumber: HashMap<u32, u32> = HashMap::new();
        for (k, &old) in flat.vertices.iter().enumerate() {
            let at = flat.at[k];
            let (x, y) = (
                put[c][0] + pad + at[0] * scale,
                put[c][1] + pad + at[1] * scale,
            );
            renumber.insert(old, out.positions.len() as u32);
            out.positions.push(mesh.positions[old as usize]);
            out.uvs.push([x / side, y / side]);
        }
        for &f in &chart.faces {
            let t = mesh.triangles[f as usize];
            out.triangles
                .push(t.map(|i| renumber.get(&i).copied().unwrap_or(0)));
        }
    }
    // Faces were gathered chart by chart; put them back in the order they came.
    let mut order_back = vec![0usize; mesh.triangles.len()];
    let mut at = 0;
    for chart in &charts {
        for &f in &chart.faces {
            order_back[f as usize] = at;
            at += 1;
        }
    }
    out.triangles = order_back.iter().map(|&k| out.triangles[k]).collect();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube() -> Mesh {
        Mesh {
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
        }
    }

    #[test]
    fn a_cube_is_cut_into_charts_and_nothing_overlaps_or_flips() {
        let flat = smart_unwrap(&cube(), 256, 66.0).unwrap();
        assert_eq!(flat.counts().0, 12, "faces keep their number");
        assert!(
            (8..=24).contains(&flat.counts().1),
            "seams double corners: {}",
            flat.counts().1
        );
        assert!(flat.uvs.iter().flatten().all(|c| (0.0..=1.0).contains(c)));
        let mut total = 0.0f32;
        for t in &flat.triangles {
            let p = |i: u32| flat.uvs[i as usize];
            let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
            let area = 0.5 * ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]));
            assert!(area > 0.0, "no face is turned inside out");
            total += area;
        }
        assert!(total > 0.2, "the sides fill much of the picture: {total}");
    }
}
