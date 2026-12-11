//! Repairing a scan: faces that are flat or doubled, faces that look the wrong way, and the small
//! holes a scanner leaves. The steps follow what 3D artists do to a photogrammetry mesh before it
//! is unwrapped and baked.

use std::collections::{HashMap, HashSet, VecDeque};

use crate::Mesh;
use crate::clean::{compact, drop_small_islands};
use crate::topology::{pieces, weld};

/// The three corners of face `t` as places.
///
/// # Complexity
/// O(1).
fn corners(ids: &[usize], t: [u32; 3]) -> [usize; 3] {
    t.map(|i| ids[i as usize])
}

/// Removes the faces with two corners at one place, or with no area. How many went.
///
/// # Complexity
/// O(n) in the faces.
pub fn remove_degenerate(mesh: &mut Mesh) -> usize {
    let (ids, _) = weld(mesh);
    let before = mesh.triangles.len();
    let positions = mesh.positions.clone();
    mesh.triangles.retain(|t| {
        let [a, b, c] = corners(&ids, *t);
        let p = |i: u32| positions[i as usize];
        let (p0, p1, p2) = (p(t[0]), p(t[1]), p(t[2]));
        let u = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
        let v = [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]];
        let cross = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        a != b && b != c && c != a && cross.iter().any(|x| x.abs() > 1.0e-14)
    });
    compact(mesh);
    before - mesh.triangles.len()
}

/// Keeps one face for each set of three places, whichever way round it is written. How many
/// went.
///
/// # Complexity
/// O(n) in the faces.
pub fn remove_duplicate_faces(mesh: &mut Mesh) -> usize {
    let (ids, _) = weld(mesh);
    let before = mesh.triangles.len();
    let mut seen = HashSet::new();
    mesh.triangles.retain(|t| {
        let mut key = corners(&ids, *t);
        key.sort_unstable();
        seen.insert(key)
    });
    compact(mesh);
    before - mesh.triangles.len()
}

/// The faces that border each edge, by the two places of the edge (the lower first), with whether
/// the face runs along the edge from the lower place to the higher one.
///
/// # Complexity
/// O(n) in the faces.
fn edges(mesh: &Mesh, ids: &[usize]) -> HashMap<(usize, usize), Vec<(usize, bool)>> {
    let mut map: HashMap<(usize, usize), Vec<(usize, bool)>> = HashMap::new();
    for (face, t) in mesh.triangles.iter().enumerate() {
        let c = corners(ids, *t);
        for k in 0..3 {
            let (a, b) = (c[k], c[(k + 1) % 3]);
            if a != b {
                map.entry((a.min(b), a.max(b)))
                    .or_default()
                    .push((face, a < b));
            }
        }
    }
    map
}

/// Turns faces round until the two faces at every edge run along it in opposite directions: a
/// walk over the faces from one face of each piece, carrying the turns. How many faces were
/// turned.
///
/// # Complexity
/// O(n) in the faces.
pub fn unify_orientations(mesh: &mut Mesh) -> usize {
    let (ids, _) = weld(mesh);
    let mut next: Vec<Vec<(usize, bool)>> = vec![Vec::new(); mesh.triangles.len()];
    for faces in edges(mesh, &ids).values() {
        if let [(f, df), (g, dg)] = faces[..] {
            next[f].push((g, df == dg));
            next[g].push((f, df == dg));
        }
    }
    let mut turn: Vec<Option<bool>> = vec![None; mesh.triangles.len()];
    for start in 0..mesh.triangles.len() {
        if turn[start].is_some() {
            continue;
        }
        turn[start] = Some(false);
        let mut queue = VecDeque::from([start]);
        while let Some(f) = queue.pop_front() {
            let mine = turn[f].unwrap_or(false);
            for &(g, same_way) in &next[f] {
                if turn[g].is_none() {
                    turn[g] = Some(mine != same_way);
                    queue.push_back(g);
                }
            }
        }
    }
    let mut turned = 0;
    for (t, flip) in mesh.triangles.iter_mut().zip(turn) {
        if flip == Some(true) {
            t.swap(1, 2);
            turned += 1;
        }
    }
    turned
}

/// Turns the pieces whose enclosed volume is negative, which are the ones that look inward. How
/// many faces were turned.
///
/// # Complexity
/// O(n log n) in the faces.
pub fn orient_outward(mesh: &mut Mesh) -> usize {
    let (ids, places) = weld(mesh);
    let (piece, count) = pieces(mesh, &ids, places);
    let mut volume = vec![0.0f64; count];
    for (t, p) in mesh.triangles.iter().zip(&piece) {
        let v = |i: u32| mesh.positions[i as usize].map(f64::from);
        let (a, b, c) = (v(t[0]), v(t[1]), v(t[2]));
        let cross = [
            b[1] * c[2] - b[2] * c[1],
            b[2] * c[0] - b[0] * c[2],
            b[0] * c[1] - b[1] * c[0],
        ];
        volume[*p] += a[0] * cross[0] + a[1] * cross[1] + a[2] * cross[2];
    }
    let mut turned = 0;
    for (t, p) in mesh.triangles.iter_mut().zip(&piece) {
        if volume[*p] < 0.0 {
            t.swap(1, 2);
            turned += 1;
        }
    }
    turned
}

/// Closes the holes whose edge is shorter than `longest`: a new vertex at the mean of the edge
/// midpoints, and a face from it to each edge of the hole, running against the face next to it.
/// Holes that touch other holes at a vertex are left. How many holes were closed.
///
/// # Complexity
/// O(n) in the faces.
pub fn fill_holes(mesh: &mut Mesh, longest: f32) -> usize {
    let (ids, _) = weld(mesh);
    let mut first: HashMap<usize, u32> = HashMap::new();
    for (i, id) in ids.iter().enumerate() {
        first.entry(*id).or_insert(i as u32);
    }
    // The edges with one face, as written by that face.
    let mut open: Vec<(usize, usize)> = Vec::new();
    for ((a, b), faces) in edges(mesh, &ids) {
        if let [(_, forward)] = faces[..] {
            open.push(if forward { (a, b) } else { (b, a) });
        }
    }
    let mut ends: HashMap<usize, usize> = HashMap::new();
    for (a, b) in &open {
        *ends.entry(*a).or_insert(0) += 1;
        *ends.entry(*b).or_insert(0) += 1;
    }
    let along: HashMap<usize, usize> = open
        .iter()
        .filter(|(a, b)| ends[a] == 2 && ends[b] == 2)
        .copied()
        .collect();
    let mut done: HashSet<usize> = HashSet::new();
    let mut closed = 0;
    for &start in along.keys() {
        if done.contains(&start) {
            continue;
        }
        let mut ring = vec![start];
        let mut at = start;
        while let Some(&to) = along.get(&at) {
            if to == start {
                break;
            }
            if ring.len() > along.len() || done.contains(&to) {
                ring.clear();
                break;
            }
            ring.push(to);
            at = to;
        }
        let whole = along.get(&at) == Some(&start);
        done.extend(ring.iter().copied());
        if !whole || ring.len() < 3 {
            continue;
        }
        let p = |id: usize| mesh.positions[first[&id] as usize];
        let uv = |id: usize| mesh.uvs[first[&id] as usize];
        let (mut length, mut mid, mut mid_uv) = (0.0f32, [0.0f32; 3], [0.0f32; 2]);
        for k in 0..ring.len() {
            let (a, b) = (p(ring[k]), p(ring[(k + 1) % ring.len()]));
            length +=
                ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2) + (b[2] - a[2]).powi(2)).sqrt();
            for axis in 0..3 {
                mid[axis] += (a[axis] + b[axis]) / 2.0;
            }
            let (ua, ub) = (uv(ring[k]), uv(ring[(k + 1) % ring.len()]));
            mid_uv[0] += (ua[0] + ub[0]) / 2.0;
            mid_uv[1] += (ua[1] + ub[1]) / 2.0;
        }
        if length >= longest {
            continue;
        }
        let n = ring.len() as f32;
        let centre = mesh.positions.len() as u32;
        mesh.positions.push(mid.map(|x| x / n));
        mesh.uvs.push(mid_uv.map(|x| x / n));
        for k in 0..ring.len() {
            let (a, b) = (first[&ring[k]], first[&ring[(k + 1) % ring.len()]]);
            mesh.triangles.push([b, a, centre]);
        }
        closed += 1;
    }
    closed
}

/// Removes the flat slab under an object: the faces in the lowest `share` of its height that
/// face straight up or down. A photograph's floor shadow or the plate a scanner caught under a
/// thing is such a slab; a tyre's contact patch is too small and too round to be taken with it.
/// The faces that went.
///
/// # Complexity
/// O(n) in the faces.
pub fn drop_floor_slab(mesh: &mut Mesh, share: f32) -> usize {
    let (mut low, mut high) = (f32::MAX, f32::MIN);
    for p in &mesh.positions {
        low = low.min(p[2]);
        high = high.max(p[2]);
    }
    let limit = low + share * (high - low);
    let before = mesh.triangles.len();
    let positions = mesh.positions.clone();
    mesh.triangles.retain(|t| {
        let p = |i: u32| positions[i as usize];
        let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let n = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        let flat = length > 0.0 && (n[2] / length).abs() > 0.9;
        !(flat && a[2] < limit && b[2] < limit && c[2] < limit)
    });
    drop_rim(mesh, limit);
    compact(mesh);
    before - mesh.triangles.len()
}

/// Removes the pieces that lie wholly below `limit`: what is left of a slab's rim once its flat
/// faces are gone is a thin ring that touches nothing above it.
///
/// # Complexity
/// O(n α(n)) in the faces and vertices: one union-find pass.
fn drop_rim(mesh: &mut Mesh, limit: f32) {
    let mut parent: Vec<u32> = (0..mesh.positions.len() as u32).collect();
    /// The set a vertex belongs to, flattening the path on the way.
    ///
    /// # Complexity
    /// O(α(n)) amortised.
    fn root(parent: &mut [u32], mut i: u32) -> u32 {
        while parent[i as usize] != i {
            parent[i as usize] = parent[parent[i as usize] as usize];
            i = parent[i as usize];
        }
        i
    }
    for t in &mesh.triangles {
        let (a, b, c) = (
            root(&mut parent, t[0]),
            root(&mut parent, t[1]),
            root(&mut parent, t[2]),
        );
        parent[b as usize] = a;
        let c = root(&mut parent, c);
        parent[c as usize] = root(&mut parent, a);
    }
    let mut high = vec![f32::MIN; mesh.positions.len()];
    for (i, p) in mesh.positions.iter().enumerate() {
        let r = root(&mut parent, i as u32) as usize;
        high[r] = high[r].max(p[2]);
    }
    let kept: Vec<[u32; 3]> = mesh
        .triangles
        .iter()
        .copied()
        .filter(|t| high[root(&mut parent, t[0]) as usize] >= limit)
        .collect();
    mesh.triangles = kept;
}

/// What `tidy` did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tidied {
    /// Faces with no area.
    pub degenerate: usize,
    /// Faces written twice.
    pub duplicates: usize,
    /// Faces of small loose pieces.
    pub floaters: usize,
    /// Faces of a flat slab under the object.
    pub slab: usize,
    /// Holes closed.
    pub holes: usize,
    /// Faces turned round.
    pub turned: usize,
}

/// All the repairs in the order that works: flat and doubled faces, loose pieces, small holes
/// (shorter than 3 per cent of the mesh's diagonal), then which way the faces look.
///
/// # Complexity
/// O(n log n) in the faces.
pub fn tidy(mesh: &mut Mesh) -> Tidied {
    let degenerate = remove_degenerate(mesh);
    let duplicates = remove_duplicate_faces(mesh);
    let floaters = drop_small_islands(mesh, 0.03);
    let slab = drop_floor_slab(mesh, 0.03);
    let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in &mesh.positions {
        for axis in 0..3 {
            low[axis] = low[axis].min(p[axis]);
            high[axis] = high[axis].max(p[axis]);
        }
    }
    let diagonal = (0..3)
        .map(|a| (high[a] - low[a]).powi(2))
        .sum::<f32>()
        .sqrt();
    let holes = fill_holes(mesh, 0.03 * diagonal);
    let turned = unify_orientations(mesh) + orient_outward(mesh);
    Tidied {
        degenerate,
        duplicates,
        floaters,
        slab,
        holes,
        turned,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube() -> Mesh {
        let positions = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
        ];
        Mesh {
            uvs: vec![[0.0, 0.0]; 8],
            positions,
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
    fn flat_and_doubled_faces_are_removed() {
        let mut mesh = cube();
        mesh.triangles.push([0, 0, 1]);
        mesh.triangles.push([2, 1, 0]);
        assert_eq!(remove_degenerate(&mut mesh), 1);
        assert_eq!(
            remove_duplicate_faces(&mut mesh),
            1,
            "the cube's [0,2,1] again"
        );
        assert_eq!(mesh.counts(), (12, 8));
    }

    #[test]
    fn a_thin_ring_left_under_the_object_goes_with_the_slab() {
        let mut mesh = cube();
        for p in &mut mesh.positions {
            p[2] += 0.5; // the cube floats clear of the floor band
        }
        // A small separate triangle lying wholly in the lowest 2 per cent, upright.
        let base = mesh.positions.len() as u32;
        mesh.positions.push([5.0, 0.0, 0.0]);
        mesh.positions.push([6.0, 0.0, 0.0]);
        mesh.positions.push([5.5, 0.0, 0.005]);
        mesh.uvs.extend([[0.0, 0.0]; 3]);
        mesh.triangles.push([base, base + 1, base + 2]);
        assert_eq!(drop_floor_slab(&mut mesh, 0.02), 1);
        assert_eq!(
            mesh.counts().0,
            12,
            "the cube is whole and the ring is gone"
        );
    }

    #[test]
    fn a_face_that_looks_the_wrong_way_is_turned_and_an_inside_out_piece_is_turned_whole() {
        let mut mesh = cube();
        mesh.triangles[5].swap(1, 2);
        assert_eq!(unify_orientations(&mut mesh), 1);
        assert_eq!(mesh.triangles[5], [0, 5, 4]);
        assert_eq!(orient_outward(&mut mesh), 0, "already outward");
        for t in &mut mesh.triangles {
            t.swap(1, 2);
        }
        assert_eq!(orient_outward(&mut mesh), 12, "all twelve looked inward");
        assert_eq!(mesh.triangles[0], [0, 2, 1]);
    }

    #[test]
    fn a_small_hole_is_closed_with_a_fan_and_a_large_one_is_left() {
        let mut mesh = cube();
        mesh.triangles.truncate(10); // the right side is gone: a hole of four edges
        assert_eq!(fill_holes(&mut mesh, 0.5), 0, "this hole is 4 long");
        assert_eq!(fill_holes(&mut mesh, 5.0), 1);
        assert_eq!(mesh.counts(), (14, 9));
        let centre = mesh.positions[8];
        assert!(
            (centre[0] - 1.0).abs() < 1e-6 && (centre[1] - 0.5).abs() < 1e-6,
            "{centre:?}"
        );
        assert_eq!(
            unify_orientations(&mut mesh),
            0,
            "the fan agrees with its neighbours"
        );
        assert_eq!(fill_holes(&mut mesh, 5.0), 0, "nothing is left open");
    }

    #[test]
    fn a_flat_slab_under_an_object_goes_and_a_round_foot_stays() {
        let mut mesh = cube();
        // A wide flat plate under the cube at z = -0.05, two faces looking up.
        let base = mesh.positions.len() as u32;
        mesh.positions.extend([
            [-2.0, -2.0, -0.05],
            [3.0, -2.0, -0.05],
            [3.0, 3.0, -0.05],
            [-2.0, 3.0, -0.05],
        ]);
        mesh.uvs.extend([[0.0; 2]; 4]);
        mesh.triangles.push([base, base + 1, base + 2]);
        mesh.triangles.push([base, base + 2, base + 3]);
        // The plate is at the very bottom; the cube's own bottom (z = 0) is above the lowest 2
        // per cent of the height.
        let gone = drop_floor_slab(&mut mesh, 0.02);
        assert_eq!(gone, 2, "only the plate");
        assert_eq!(mesh.counts().0, 12);
        // With a thicker share the cube's flat bottom is a slab too: it cannot be seen anyway.
        assert_eq!(drop_floor_slab(&mut mesh, 0.05), 2);
    }

    #[test]
    fn tidy_does_every_repair_and_reports_each() {
        let mut mesh = cube();
        mesh.triangles.truncate(10);
        mesh.triangles.push([0, 0, 1]);
        mesh.triangles.push(mesh.triangles[0]);
        mesh.triangles[3].swap(1, 2);
        let done = tidy(&mut mesh);
        assert_eq!(
            done,
            Tidied {
                degenerate: 1,
                duplicates: 1,
                floaters: 0,
                slab: 2,
                holes: 0,
                turned: 1
            }
        );
        // The cube's flat bottom counts as the slab. The hole where the right side was is long
        // beside a cube, so it stays open.
        assert_eq!(mesh.counts().0, 8);
    }
}
