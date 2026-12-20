//! Geometry of a real place, made in Rust: buildings extruded from their outlines, roads and
//! rails as flat ribbons, water as flat shapes. The result is a few OBJ files (one per
//! colour, so thousands of buildings stay fast) and a manifest; Blender only imports them and
//! gives each its colour. Coordinates are z up, in scene units (`scale` units per metre).

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use serde_json::{Value, json};

use crate::terrain::{LIFT, Terrain};

/// A point in the plane.
type P2 = [f64; 2];

/// Units per metre in the film scenes (a 4.4 m car is 0.58 units).
pub const SCALE: f64 = 0.132;

/// One mesh with one material.
#[derive(Debug, Default, Clone)]
pub struct Group {
    /// File and material name.
    pub name: String,
    /// Base colour in linear light, 0 to 1 (groups are made from sRGB display colours).
    pub colour: [f64; 3],
    /// Surface roughness, 0 to 1.
    pub rough: f64,
    /// Vertices (x, y, z).
    pub verts: Vec<[f64; 3]>,
    /// Triangles as vertex indices, counter-clockwise seen from outside.
    pub tris: Vec<[usize; 3]>,
}

impl Group {
    /// An empty group.
    ///
    /// # Complexity
    /// O(1).
    fn new(name: &str, colour: [f64; 3], rough: f64) -> Self {
        Self {
            name: name.to_owned(),
            colour: colour.map(|c| c.powf(2.2)),
            rough,
            ..Self::default()
        }
    }

    /// Adds a vertex and returns its index.
    ///
    /// # Complexity
    /// O(1).
    fn vert(&mut self, x: f64, y: f64, z: f64) -> usize {
        self.verts.push([x, y, z]);
        self.verts.len() - 1
    }
}

/// Twice the signed area of a polygon, positive when counter-clockwise.
///
/// # Complexity
/// O(n).
fn area2(poly: &[P2]) -> f64 {
    poly.iter()
        .zip(poly.iter().cycle().skip(1))
        .map(|(a, b)| a[0] * b[1] - b[0] * a[1])
        .sum()
}

/// True when `p` is inside the triangle `a b c` (counter-clockwise).
///
/// # Complexity
/// O(1).
fn inside(p: P2, a: P2, b: P2, c: P2) -> bool {
    let side = |u: P2, v: P2| (v[0] - u[0]) * (p[1] - u[1]) - (v[1] - u[1]) * (p[0] - u[0]);
    side(a, b) >= 0.0 && side(b, c) >= 0.0 && side(c, a) >= 0.0
}

/// Triangles that fill a simple polygon (ear clipping). Indices refer to `poly`; the triangles
/// are counter-clockwise whatever the winding of the input.
///
/// # Complexity
/// O(n^2) for n corners, which is small for a building.
pub fn triangulate(poly: &[P2]) -> Vec<[usize; 3]> {
    let at = |i: usize| poly.get(i).copied().unwrap_or([0.0, 0.0]);
    let mut ring: Vec<usize> = (0..poly.len()).collect();
    if area2(poly) < 0.0 {
        ring.reverse();
    }
    let mut out = Vec::new();
    while ring.len() > 3 {
        let n = ring.len();
        let corner = |k: usize| ring.get(k % n).copied().unwrap_or(0);
        let ear = (0..n).find(|&k| {
            let (a, b, c) = (corner(k + n - 1), corner(k), corner(k + 1));
            let (pa, pb, pc) = (at(a), at(b), at(c));
            let convex =
                (pb[0] - pa[0]) * (pc[1] - pa[1]) - (pb[1] - pa[1]) * (pc[0] - pa[0]) > 0.0;
            convex
                && !ring
                    .iter()
                    .filter(|&&v| v != a && v != b && v != c)
                    .any(|&v| inside(at(v), pa, pb, pc))
        });
        // A degenerate outline has no ear: drop one corner so the loop always ends.
        let k = ear.unwrap_or(0);
        out.push([corner(k + n - 1), corner(k), corner(k + 1)]);
        ring.remove(k % n);
    }
    if let [a, b, c] = ring.as_slice() {
        out.push([*a, *b, *c]);
    }
    out
}

/// Adds a prism: the outline `poly` (metres) from `z0` up by `h`: walls into `g`, the flat roof into `roof`.
///
/// # Complexity
/// O(n^2) for n corners.
fn prism(g: &mut Group, roof: &mut Group, poly: &[P2], z0: f64, h: f64, s: f64) {
    let mut pts = poly.to_vec();
    if area2(&pts) < 0.0 {
        pts.reverse();
    }
    let base: Vec<usize> = pts.iter().map(|p| g.vert(p[0] * s, p[1] * s, z0)).collect();
    let top: Vec<usize> = pts
        .iter()
        .map(|p| g.vert(p[0] * s, p[1] * s, z0 + h))
        .collect();
    for (i, (&a0, &a1)) in base.iter().zip(&top).enumerate() {
        let j = (i + 1) % base.len();
        let (b0, b1) = (
            base.get(j).copied().unwrap_or(a0),
            top.get(j).copied().unwrap_or(a1),
        );
        g.tris.push([a0, b0, b1]);
        g.tris.push([a0, b1, a1]);
    }
    let cap: Vec<usize> = pts
        .iter()
        .map(|p| roof.vert(p[0] * s, p[1] * s, z0 + h))
        .collect();
    for [a, b, c] in triangulate(&pts) {
        let up = |i: usize| cap.get(i).copied().unwrap_or(0);
        roof.tris.push([up(a), up(b), up(c)]);
    }
}

/// Adds a flat strip of `width` metres along a polyline at height `z`.
///
/// # Complexity
/// O(p) for p points.
fn ribbon(g: &mut Group, pts: &[P2], width: f64, z: f64, s: f64) {
    if pts.len() < 2 {
        return;
    }
    let half = width / 2.0;
    let at = |i: usize| pts.get(i).copied().unwrap_or([0.0, 0.0]);
    let mut sides = Vec::new();
    for i in 0..pts.len() {
        let (a, b) = (at(i.saturating_sub(1)), at((i + 1).min(pts.len() - 1)));
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let d = dx.hypot(dy).max(1e-9);
        let (nx, ny) = (-dy / d, dx / d);
        let p = at(i);
        let left = g.vert((p[0] + nx * half) * s, (p[1] + ny * half) * s, z);
        let right = g.vert((p[0] - nx * half) * s, (p[1] - ny * half) * s, z);
        sides.push((left, right));
    }
    for pair in sides.windows(2) {
        if let [(l0, r0), (l1, r1)] = pair {
            g.tris.push([*l0, *r0, *r1]);
            g.tris.push([*l0, *r1, *l1]);
        }
    }
}

/// A field of a JSON object, `null` when missing.
///
/// # Complexity
/// O(1).
fn field<'a>(v: &'a Value, key: &str) -> &'a Value {
    v.get(key).unwrap_or(&Value::Null)
}

/// Reads a list of points `[[x, y], ...]` from the scene file.
///
/// # Complexity
/// O(p).
fn pts_of(v: &Value) -> Vec<P2> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|p| Some([p.get(0)?.as_f64()?, p.get(1)?.as_f64()?]))
                .collect()
        })
        .unwrap_or_default()
}

/// Adds an upright box centred on (`cx`, `cy`) with footprint `w` by `d` (metres, turned by
/// `ang` radians), from `z0` up by `h`. Walls and top in one group.
///
/// # Complexity
/// O(1).
fn boxm(g: &mut Group, at: P2, ang: f64, size: [f64; 3], z0: f64, s: f64) {
    let (c, sn) = (ang.cos(), ang.sin());
    let [w, d, h] = size;
    let corner = |x: f64, y: f64| [at[0] + x * c - y * sn, at[1] + x * sn + y * c];
    let ring = [
        corner(-w / 2.0, -d / 2.0),
        corner(w / 2.0, -d / 2.0),
        corner(w / 2.0, d / 2.0),
        corner(-w / 2.0, d / 2.0),
    ];
    let mut roof = Group::default();
    prism(g, &mut roof, &ring, z0 * s, h * s, s);
    let base = g.verts.len();
    for v in roof.verts {
        g.verts.push(v);
    }
    for [a, b, c] in roof.tris {
        g.tris.push([a + base, b + base, c + base]);
    }
}

/// Adds a cone (a low-poly tree crown) with `sides` sides.
///
/// # Complexity
/// O(sides).
fn cone(g: &mut Group, at: P2, radius: f64, z0: f64, h: f64, sides: usize, s: f64) {
    let apex = g.vert(at[0] * s, at[1] * s, (z0 + h) * s);
    let ring: Vec<usize> = (0..sides)
        .map(|i| {
            let a = std::f64::consts::TAU * i as f64 / sides as f64;
            g.vert(
                (at[0] + radius * a.cos()) * s,
                (at[1] + radius * a.sin()) * s,
                z0 * s,
            )
        })
        .collect();
    for (i, &a) in ring.iter().enumerate() {
        let b = ring.get((i + 1) % sides).copied().unwrap_or(a);
        g.tris.push([a, b, apex]);
    }
}

/// Splits a polyline into dashes of `on` metres with `off` metres between them.
///
/// # Complexity
/// O(p) for p points.
fn dashes(pts: &[P2], on: f64, off: f64) -> Vec<Vec<P2>> {
    let mut out: Vec<Vec<P2>> = Vec::new();
    let (mut cur, mut drawing, mut left) = (Vec::new(), true, on);
    for seg in pts.windows(2) {
        let (Some(a), Some(b)) = (seg.first(), seg.get(1)) else {
            continue;
        };
        let len = (b[0] - a[0]).hypot(b[1] - a[1]);
        let mut at = 0.0;
        if drawing && cur.is_empty() {
            cur.push(*a);
        }
        while len - at > left {
            at += left;
            let u = at / len;
            let p = [a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u];
            if drawing {
                cur.push(p);
                out.push(std::mem::take(&mut cur));
            } else {
                cur.push(p);
            }
            drawing = !drawing;
            left = if drawing { on } else { off };
        }
        left -= len - at;
        if drawing {
            cur.push(*b);
        }
    }
    if drawing && cur.len() > 1 {
        out.push(cur);
    }
    out
}

/// The polyline moved sideways by `d` metres (left is positive).
///
/// # Complexity
/// O(p).
fn offset_line(pts: &[P2], d: f64) -> Vec<P2> {
    let at = |i: usize| pts.get(i).copied().unwrap_or([0.0, 0.0]);
    (0..pts.len())
        .map(|i| {
            let (a, b) = (at(i.saturating_sub(1)), at((i + 1).min(pts.len() - 1)));
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let l = dx.hypot(dy).max(1e-9);
            let p = at(i);
            [p[0] - dy / l * d, p[1] + dx / l * d]
        })
        .collect()
}

/// A polygon shrunk towards its centre by `factor` (0.6 keeps 60 % of the size).
///
/// # Complexity
/// O(n).
fn shrink(poly: &[P2], factor: f64) -> Vec<P2> {
    let n = poly.len().max(1) as f64;
    let (cx, cy) = (
        poly.iter().map(|p| p[0]).sum::<f64>() / n,
        poly.iter().map(|p| p[1]).sum::<f64>() / n,
    );
    poly.iter()
        .map(|p| [cx + (p[0] - cx) * factor, cy + (p[1] - cy) * factor])
        .collect()
}

/// What the walls of a building are given: strips of glass, a shopfront under rows of
/// windows, or the few small windows of a house.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Front {
    Glass,
    Shop,
    House,
}

/// The largest footprint of a house, in square metres.
const HOUSE_AREA: f64 = 260.0;
/// The tallest a house whose height is only guessed is built, in metres: two storeys.
const HOUSE_TALL: f64 = 6.4;

/// True when an outline turns the same way at every corner: a pitched roof fits it.
///
/// # Complexity
/// O(n).
fn convex(poly: &[P2]) -> bool {
    let n = poly.len();
    let turn = |i: usize| {
        let at = |k: usize| poly.get(k % n).copied().unwrap_or([0.0, 0.0]);
        let (a, b, c) = (at(i), at(i + 1), at(i + 2));
        (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0])
    };
    n >= 3 && ((0..n).all(|i| turn(i) >= -1e-6) || (0..n).all(|i| turn(i) <= 1e-6))
}

/// True when a building is built as a house: a small, low, simple outline. The map of a
/// housing estate is hundreds of these; as flat boxes with rows of windows they read as
/// offices.
///
/// # Complexity
/// O(n).
fn is_house(poly: &[P2], h: f64) -> bool {
    area2(poly).abs() / 2.0 <= HOUSE_AREA && h <= 9.5 && poly.len() <= 8 && convex(poly)
}

/// Adds a pitched roof over the outline `poly` (metres) from `z` (scene units): a hip roof
/// with a ridge along the longer side over four corners, a tent to the middle over any
/// other outline. It rises a third of the short side, between 1.2 and 3.2 m.
///
/// # Complexity
/// O(n).
fn pitched(roof: &mut Group, poly: &[P2], z: f64, s: f64) {
    let mut ring = poly.to_vec();
    if area2(&ring) < 0.0 {
        ring.reverse();
    }
    let n = ring.len();
    let at = |i: usize| ring.get(i % n.max(1)).copied().unwrap_or([0.0, 0.0]);
    let side = |i: usize| (at(i + 1)[0] - at(i)[0]).hypot(at(i + 1)[1] - at(i)[1]);
    let short = (0..n).map(side).fold(f64::INFINITY, f64::min);
    let rise = (short * 0.33).clamp(1.2, 3.2) * s;
    let eaves: Vec<usize> = ring
        .iter()
        .map(|p| roof.vert(p[0] * s, p[1] * s, z))
        .collect();
    let eave = |i: usize| eaves.get(i % n.max(1)).copied().unwrap_or(0);
    if n == 4 {
        // The ridge joins the middles of the two shorter ends, each drawn in by half the
        // width, so all four faces slope alike.
        let first = usize::from(side(0) + side(2) < side(1) + side(3));
        let mid = |i: usize| {
            [
                (at(i)[0] + at(i + 1)[0]) / 2.0,
                (at(i)[1] + at(i + 1)[1]) / 2.0,
            ]
        };
        let (e, f) = (mid(first + 1), mid(first + 3));
        let long = (f[0] - e[0]).hypot(f[1] - e[1]).max(1e-6);
        let t = (side(first + 1) / 2.0 / long).min(0.45);
        let toward = |a: P2, b: P2| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
        let (re, rf) = (toward(e, f), toward(f, e));
        let top = |p: P2, roof: &mut Group| roof.vert(p[0] * s, p[1] * s, z + rise);
        let (re, rf) = (top(re, roof), top(rf, roof));
        let c = |k: usize| eave(first + k);
        roof.tris
            .extend([[c(0), c(1), re], [c(0), re, rf], [c(1), c(2), re]]);
        roof.tris
            .extend([[c(2), c(3), rf], [c(2), rf, re], [c(3), c(0), rf]]);
    } else {
        let m = shrink(&ring, 0.0).first().copied().unwrap_or([0.0, 0.0]);
        let apex = roof.vert(m[0] * s, m[1] * s, z + rise);
        roof.tris
            .extend((0..n).map(|i| [eave(i), eave(i + 1), apex]));
    }
}

/// Windows on every long wall. A glass tower gets one strip per floor; a house a small window
/// per bay on each of its one or two floors; any other building a shopfront on the ground
/// floor and, above it, one window per bay of 3 m with a pier between the windows, a little
/// in front of the wall.
///
/// # Complexity
/// O(edges * floors * bays).
fn windows(g: &mut Group, poly: &[P2], h: f64, front: Front, s: f64) {
    let glass = front == Front::Glass;
    let mut ring = poly.to_vec();
    if area2(&ring) < 0.0 {
        ring.reverse();
    }
    // (height of the sill, height of the window) of every storey, the ground floor first.
    let mut levels: Vec<(f64, f64)> = Vec::new();
    match front {
        Front::Glass => {
            let floors = (((h - 1.0) / 3.3).floor() as i64).clamp(0, 60);
            levels.extend((0..floors).map(|f| (1.2 + f as f64 * 3.3, 2.4)));
        }
        Front::House => {
            levels.push((0.9, 1.3));
            levels.extend((h >= 5.6).then_some((3.9, 1.2)));
        }
        Front::Shop => {
            if h >= 4.0 {
                levels.push((0.4, 2.6));
            }
            let upper = (((h - 4.3) / 3.3).floor() as i64).clamp(0, 60);
            levels.extend((0..upper).map(|f| (4.3 + f as f64 * 3.3, 1.4)));
        }
    }
    let bay = if glass { f64::INFINITY } else { 3.0 };
    for (i, a) in ring.iter().enumerate() {
        let Some(b) = ring.get((i + 1) % ring.len()) else {
            continue;
        };
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = dx.hypot(dy);
        if len < 5.0 {
            continue;
        }
        let (ux, uy, nx, ny) = (dx / len, dy / len, dy / len * 0.05, -dx / len * 0.05);
        let inset = 0.8;
        let room = len - 2.0 * inset;
        let bays = if glass {
            1
        } else {
            (room / bay).floor().max(1.0) as usize
        };
        let each = room / bays as f64;
        let pane = match front {
            Front::Glass => each,
            Front::Shop => each * 0.6,
            Front::House => each * 0.4,
        };
        for &(z, tall) in &levels {
            if z + tall > h {
                break;
            }
            for k in 0..bays {
                let from = inset + k as f64 * each + (each - pane) / 2.0;
                let mut p = |t: f64, zz: f64| {
                    g.vert((a[0] + ux * t + nx) * s, (a[1] + uy * t + ny) * s, zz * s)
                };
                let (v0, v1, v2, v3) = (
                    p(from, z),
                    p(from + pane, z),
                    p(from + pane, z + tall),
                    p(from, z + tall),
                );
                g.tris.push([v0, v1, v2]);
                g.tris.push([v0, v2, v3]);
            }
        }
    }
}

/// Lifts the vertices of a group from index `from` on by `dz`.
///
/// # Complexity
/// O(V) vertices lifted.
fn raise(g: &mut Group, from: usize, dz: f64) {
    for v in g.verts.iter_mut().skip(from) {
        v[2] += dz;
    }
}

/// Lays every vertex of a group on the land: each gains the height of the ground under it
/// and the small step that keeps paint and paving above the soil.
///
/// # Complexity
/// O(V).
fn drape(g: &mut Group, land: &Terrain, s: f64) {
    for v in &mut g.verts {
        v[2] += land.height(v[0] / s, v[1] / s) * s + LIFT;
    }
}

/// The line with a point at least every `step` metres, so a long straight road bends with
/// the land under it.
///
/// # Complexity
/// O(length / step).
fn dense(pts: &[P2], step: f64) -> Vec<P2> {
    let mut out: Vec<P2> = Vec::with_capacity(pts.len());
    for pair in pts.windows(2) {
        let (Some(a), Some(b)) = (pair.first().copied(), pair.get(1).copied()) else {
            continue;
        };
        let parts = ((a[0] - b[0]).hypot(a[1] - b[1]) / step)
            .ceil()
            .clamp(1.0, 400.0) as usize;
        for k in 0..parts {
            let f = k as f64 / parts as f64;
            out.push([a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]);
        }
    }
    out.extend(pts.last().copied());
    out
}

/// Cuts the triangles of a group from index `from` on into four each, again and again,
/// until none is longer than `max_edge` (at most five times, and never past 40 000
/// triangles): a park that covers a hillside must bend with it, not cut through it.
///
/// # Complexity
/// O(T * 4^levels) for T triangles, bounded by the cap.
fn refine(g: &mut Group, from: usize, max_edge: f64) {
    let at = |g: &Group, i: usize| g.verts.get(i).copied().unwrap_or([0.0; 3]);
    let longest = g
        .tris
        .iter()
        .skip(from)
        .flat_map(|[a, b, c]| [(*a, *b), (*b, *c), (*c, *a)])
        .map(|(a, b)| {
            let (p, q) = (at(g, a), at(g, b));
            (p[0] - q[0]).hypot(p[1] - q[1])
        })
        .fold(0.0, f64::max);
    let (mut levels, mut len, mut made) = (0, longest, g.tris.len().saturating_sub(from));
    while len > max_edge && levels < 5 && made * 4 <= 40_000 {
        len /= 2.0;
        made *= 4;
        levels += 1;
    }
    for _ in 0..levels {
        let old = g.tris.split_off(from.min(g.tris.len()));
        let mut mids: HashMap<(usize, usize), usize> = HashMap::new();
        for [a, b, c] in old {
            let mut mid = |a: usize, b: usize| {
                let key = (a.min(b), a.max(b));
                if let Some(i) = mids.get(&key) {
                    return *i;
                }
                let (p, q) = (at(g, a), at(g, b));
                let i = g.vert(
                    f64::midpoint(p[0], q[0]),
                    f64::midpoint(p[1], q[1]),
                    f64::midpoint(p[2], q[2]),
                );
                mids.insert(key, i);
                i
            };
            let (ab, bc, ca) = (mid(a, b), mid(b, c), mid(c, a));
            g.tris
                .extend([[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]);
        }
    }
}

/// The ground of a place with relief: the grid of the land, each square as the same two
/// triangles [`Terrain::height`] reads, with a flat rim far past the film area.
///
/// # Complexity
/// O(n^2) in the grid side.
fn land_ground(g: &mut Group, land: &Terrain, s: f64) {
    let far = 2000.0_f64.max(land.half + 1.0);
    let mut lines = vec![-far];
    lines.extend((0..land.n).map(|i| land.line(i)));
    lines.push(far);
    let side = lines.len();
    for y in &lines {
        for x in &lines {
            g.vert(x * s, y * s, land.height(*x, *y) * s - 0.005);
        }
    }
    for row in 0..side.saturating_sub(1) {
        for col in 0..side.saturating_sub(1) {
            let i = row * side + col;
            g.tris.push([i, i + 1, i + side + 1]);
            g.tris.push([i, i + side + 1, i + side]);
        }
    }
}

/// The wall colours (steady per building) and the glass tints of towers.
const WALLS: [[f64; 3]; 6] = [
    [0.93, 0.84, 0.70],
    [0.85, 0.56, 0.43],
    [0.82, 0.72, 0.58],
    [0.62, 0.70, 0.78],
    [0.70, 0.80, 0.66],
    [0.90, 0.90, 0.87],
];
/// Tints of tall glass towers.
const GLASS: [[f64; 3]; 3] = [[0.30, 0.55, 0.75], [0.25, 0.50, 0.66], [0.40, 0.65, 0.76]];

/// The meshes of a scene file: buildings by colour, roads, toll roads, footways, rails, water
/// and the ground. A tunnel is left out unless `tunnels` is set.
///
/// # Complexity
/// O(sum of n^2 over building outlines + P) for P road points.
pub fn build_meshes(scene: &Value, s: f64, tunnels: bool) -> Vec<Group> {
    let list = |k: &str| {
        scene
            .get(k)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let mut walls: Vec<Group> = WALLS
        .iter()
        .enumerate()
        .map(|(i, c)| Group::new(&format!("wall{i}"), *c, 0.8))
        .collect();
    let mut glass: Vec<Group> = GLASS
        .iter()
        .enumerate()
        .map(|(i, c)| Group::new(&format!("glass{i}"), *c, 0.35))
        .collect();
    let mut roofs = Group::new("roof", [0.72, 0.45, 0.36], 0.85);
    let mut panes = Group::new("window", [0.16, 0.20, 0.27], 0.2);
    // With relief, everything stands on the land: a building on the lowest ground under its
    // outline, a pole or a tree on the ground at its foot, roads and parks laid over it.
    let land = Terrain::of(scene);
    let ground_at = |p: P2| land.as_ref().map_or(0.0, |l| l.height(p[0], p[1]) * s);
    let follow = |pts: Vec<P2>| {
        if land.is_some() {
            dense(&pts, 3.0)
        } else {
            pts
        }
    };
    for (i, b) in list("buildings").iter().enumerate() {
        let h = b.get("h").and_then(Value::as_f64).unwrap_or(10.0);
        let poly = pts_of(b.get("pts").unwrap_or(&Value::Null));
        if poly.len() < 3 || area2(&poly).abs() < 8.0 {
            continue;
        }
        let tall = h >= 45.0;
        // A house whose height is only a guess is two storeys at most, under a pitched roof.
        let guessed = b.get("h_src").and_then(Value::as_str) == Some("guess");
        let low = if guessed { h.min(HOUSE_TALL) } else { h };
        let house = !tall && is_house(&poly, low);
        let h = if house { low } else { h };
        let base = poly
            .iter()
            .map(|p| ground_at(*p))
            .fold(f64::INFINITY, f64::min);
        let base = if base.is_finite() { base } else { 0.0 };
        let (roof0, pane0) = (roofs.verts.len(), panes.verts.len());
        let pool = if tall { &mut glass } else { &mut walls };
        let n = pool.len();
        if let Some(g) = pool.get_mut(i % n) {
            let wall0 = g.verts.len();
            prism(g, &mut roofs, &poly, 0.0, h * s, s);
            if tall {
                prism(g, &mut roofs, &shrink(&poly, 0.6), h * s, h * 0.07 * s, s);
            }
            raise(g, wall0, base);
        }
        if house {
            // The eaves reach a little over the walls.
            pitched(&mut roofs, &shrink(&poly, 1.08), h * s, s);
        }
        let front = match (tall, house) {
            (true, _) => Front::Glass,
            (_, true) => Front::House,
            _ => Front::Shop,
        };
        windows(&mut panes, &poly, h, front, s);
        if area2(&poly) > 300.0 {
            let c = shrink(&poly, 0.0).first().copied().unwrap_or([0.0, 0.0]);
            boxm(&mut roofs, c, 0.0, [3.0, 3.0, 1.8], h * s / s, s);
        }
        raise(&mut roofs, roof0, base);
        raise(&mut panes, pane0, base);
    }
    // A mid grey: in an upright frame the road fills the lower half of a street shot, and a
    // near-black one reads as a hole in the picture.
    let mut road = Group::new("road", [0.54, 0.55, 0.58], 0.9);
    let mut toll = Group::new("toll", [0.20, 0.24, 0.33], 0.9);
    let mut foot = Group::new("foot", [0.80, 0.76, 0.68], 0.9);
    for r in list("roads") {
        let hidden = field(&r, "tunnel") == true && !tunnels;
        let layer = field(&r, "layer").as_i64().unwrap_or(0).max(0) as f64;
        let pts = follow(pts_of(r.get("pts").unwrap_or(&Value::Null)));
        let w = field(&r, "w").as_f64().unwrap_or(5.0);
        let on_foot = matches!(
            field(&r, "kind").as_str(),
            Some("footway" | "pedestrian" | "path" | "cycleway")
        );
        let (group, lift) = match (field(&r, "toll") == true, on_foot) {
            (true, _) => (&mut toll, 0.0),
            (_, true) => (&mut foot, 0.002),
            _ => (&mut road, 0.0),
        };
        let z = 0.004 + lift + layer * 5.0 * s;
        if hidden {
            continue;
        }
        if land.is_some() && w > 4.0 {
            // Two halves, so a wide road also bends across its width.
            ribbon(group, &offset_line(&pts, -w / 4.0), w / 2.0, z, s);
            ribbon(group, &offset_line(&pts, w / 4.0), w / 2.0, z, s);
        } else {
            ribbon(group, &pts, w, z, s);
        }
    }
    let mut rail = Group::new("rail", [0.45, 0.40, 0.35], 0.9);
    for r in list("rails") {
        if field(&r, "tunnel") != true || tunnels {
            let layer = field(&r, "layer").as_i64().unwrap_or(0).max(0) as f64;
            ribbon(
                &mut rail,
                &follow(pts_of(r.get("pts").unwrap_or(&Value::Null))),
                3.0,
                0.006 + layer * 5.0 * s,
                s,
            );
        }
    }
    let mut water = Group::new("water", [0.25, 0.55, 0.80], 0.3);
    for w in list("water") {
        let pts = pts_of(w.get("pts").unwrap_or(&Value::Null));
        if field(&w, "area") == true && pts.len() > 3 {
            let ring: Vec<P2> = pts.iter().take(pts.len() - 1).copied().collect();
            let tri0 = water.tris.len();
            let base: Vec<usize> = ring
                .iter()
                .map(|p| water.vert(p[0] * s, p[1] * s, 0.003))
                .collect();
            for [a, b, c] in triangulate(&ring) {
                let i = |k: usize| base.get(k).copied().unwrap_or(0);
                water.tris.push([i(a), i(b), i(c)]);
            }
            if land.is_some() {
                refine(&mut water, tri0, 6.0 * s);
            }
        } else {
            ribbon(
                &mut water,
                &follow(pts),
                field(&w, "w").as_f64().unwrap_or(6.0),
                0.003,
                s,
            );
        }
    }
    let mut park = Group::new("park", [0.40, 0.66, 0.34], 0.95);
    for p in list("parks") {
        let pts = pts_of(field(&p, "pts"));
        if pts.len() >= 3 {
            let tri0 = park.tris.len();
            let base: Vec<usize> = pts
                .iter()
                .map(|q| park.vert(q[0] * s, q[1] * s, 0.002))
                .collect();
            for [a, b, c] in triangulate(&pts) {
                let i = |k: usize| base.get(k).copied().unwrap_or(0);
                park.tris.push([i(a), i(b), i(c)]);
            }
            if land.is_some() {
                refine(&mut park, tri0, 6.0 * s);
            }
        }
    }
    let mut paint = Group::new("marking", [0.92, 0.92, 0.90], 0.8);
    for r in list("roads") {
        let lanes = field(&r, "lanes").as_f64().unwrap_or(0.0) as usize;
        if lanes < 2 || field(&r, "tunnel") == true {
            continue;
        }
        let pts = follow(pts_of(field(&r, "pts")));
        let w = field(&r, "w").as_f64().unwrap_or(6.0);
        let z = 0.008 + field(&r, "layer").as_i64().unwrap_or(0).max(0) as f64 * 5.0 * s;
        for k in 1..lanes {
            let d = -w / 2.0 + w * k as f64 / lanes as f64;
            for dash in dashes(&offset_line(&pts, d), 3.0, 6.0) {
                ribbon(&mut paint, &dash, 0.15, z, s);
            }
        }
    }
    for c in list("crossings") {
        let at = pts_of(&json!([field(&c, "at")]))
            .first()
            .copied()
            .unwrap_or([0.0, 0.0]);
        let (ang, w) = (
            field(&c, "ang").as_f64().unwrap_or(0.0),
            field(&c, "w").as_f64().unwrap_or(6.0),
        );
        let (ux, uy) = (ang.cos(), ang.sin());
        let stripes = ((w / 0.9) as i64).clamp(3, 14);
        for k in 0..stripes {
            let off = (k as f64 - (stripes - 1) as f64 / 2.0) * 0.9;
            let centre = [at[0] - uy * off, at[1] + ux * off];
            ribbon(
                &mut paint,
                &[
                    [centre[0] - ux * 1.5, centre[1] - uy * 1.5],
                    [centre[0] + ux * 1.5, centre[1] + uy * 1.5],
                ],
                0.5,
                0.009,
                s,
            );
        }
    }
    let mut poles = Group::new("pole", [0.30, 0.32, 0.35], 0.6);
    let mut shelter = Group::new("shelter", [0.18, 0.45, 0.80], 0.6);
    let mut metro = Group::new("metro", [0.85, 0.25, 0.20], 0.6);
    let mut trunks = Group::new("trunk", [0.42, 0.30, 0.20], 0.9);
    let mut crowns = Group::new("crown", [0.28, 0.58, 0.28], 0.9);
    for l in list("signals") {
        let at = pts_of(&json!([field(&l, "at")]))
            .first()
            .copied()
            .unwrap_or([0.0, 0.0]);
        let from = poles.verts.len();
        boxm(&mut poles, at, 0.0, [0.25, 0.25, 5.5], 0.0, s);
        boxm(&mut poles, [at[0], at[1]], 0.0, [0.5, 0.5, 1.1], 5.0, s);
        raise(&mut poles, from, ground_at(at));
    }
    for l in list("lamps") {
        let at = pts_of(&json!([field(&l, "at")]))
            .first()
            .copied()
            .unwrap_or([0.0, 0.0]);
        let from = poles.verts.len();
        boxm(&mut poles, at, 0.0, [0.2, 0.2, 7.0], 0.0, s);
        raise(&mut poles, from, ground_at(at));
    }
    for b in list("stops") {
        let at = pts_of(&json!([field(&b, "at")]))
            .first()
            .copied()
            .unwrap_or([0.0, 0.0]);
        let from = shelter.verts.len();
        boxm(
            &mut shelter,
            at,
            field(&b, "ang").as_f64().unwrap_or(0.0),
            [3.5, 1.4, 2.6],
            0.0,
            s,
        );
        raise(&mut shelter, from, ground_at(at));
    }
    for e in list("entrances") {
        let at = pts_of(&json!([field(&e, "at")]))
            .first()
            .copied()
            .unwrap_or([0.0, 0.0]);
        let from = metro.verts.len();
        boxm(&mut metro, at, 0.0, [4.0, 3.0, 3.2], 0.0, s);
        raise(&mut metro, from, ground_at(at));
    }
    for t in list("trees") {
        let at = pts_of(&json!([field(&t, "at")]))
            .first()
            .copied()
            .unwrap_or([0.0, 0.0]);
        let (trunk0, crown0) = (trunks.verts.len(), crowns.verts.len());
        boxm(&mut trunks, at, 0.0, [0.4, 0.4, 2.4], 0.0, s);
        cone(&mut crowns, at, 2.2, 2.0, 5.0, 6, s);
        raise(&mut trunks, trunk0, ground_at(at));
        raise(&mut crowns, crown0, ground_at(at));
    }
    let mut ground = Group::new("ground", [0.70, 0.71, 0.60], 0.95);
    if let Some(l) = &land {
        land_ground(&mut ground, l, s);
        for g in [
            &mut road, &mut toll, &mut foot, &mut rail, &mut water, &mut park, &mut paint,
        ] {
            drape(g, l, s);
        }
    } else {
        let e = 2000.0 * s;
        let [c0, c1, c2, c3] =
            [(-e, -e), (e, -e), (e, e), (-e, e)].map(|(x, y)| ground.vert(x, y, -0.005));
        ground.tris.push([c0, c1, c2]);
        ground.tris.push([c0, c2, c3]);
    }
    let mut all = walls;
    all.extend(glass);
    all.push(roofs);
    all.push(panes);
    all.extend([
        road, toll, foot, rail, water, park, paint, poles, shelter, metro, trunks, crowns, ground,
    ]);
    all.retain(|g| !g.tris.is_empty());
    all
}

/// The OBJ text of a group (z up; one object, no materials: Blender colours it).
///
/// # Complexity
/// O(V + T).
pub fn obj_text(g: &Group) -> String {
    let mut text = format!("o {}\n", g.name);
    for v in &g.verts {
        text.push_str(&format!("v {:.4} {:.4} {:.4}\n", v[0], v[1], v[2]));
    }
    for t in &g.tris {
        text.push_str(&format!("f {} {} {}\n", t[0] + 1, t[1] + 1, t[2] + 1));
    }
    text
}

/// Writes every group of a scene as `<dir>/<name>.obj` plus `manifest.json` (file, colour,
/// roughness per group) and returns the manifest path.
///
/// # Complexity
/// O(total mesh size), plus the disk.
pub fn write_meshes(scene: &Value, dir: &Path, s: f64, tunnels: bool) -> Result<String, String> {
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut entries = Vec::new();
    for g in build_meshes(scene, s, tunnels) {
        let file = dir.join(format!("{}.obj", g.name));
        fs::write(&file, obj_text(&g)).map_err(|e| format!("{}: {e}", file.display()))?;
        entries.push(json!({
            "name": g.name, "file": file.display().to_string(),
            "colour": g.colour, "rough": g.rough, "triangles": g.tris.len(),
        }));
    }
    let manifest = dir.join("manifest.json");
    let doc = json!({"groups": entries, "credit": scene.get("credit"), "landmarks": scene.get("landmarks")});
    fs::write(&manifest, doc.to_string()).map_err(|e| format!("{}: {e}", manifest.display()))?;
    Ok(manifest.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sum of the areas of the triangles of a polygon.
    fn covered(poly: &[P2], tris: &[[usize; 3]]) -> f64 {
        let at = |i: usize| poly.get(i).copied().unwrap_or([0.0, 0.0]);
        tris.iter()
            .map(|[a, b, c]| area2(&[at(*a), at(*b), at(*c)]) / 2.0)
            .sum()
    }

    #[test]
    fn a_concave_l_shape_is_filled_exactly_by_n_minus_2_triangles() {
        let l: [P2; 6] = [
            [0.0, 0.0],
            [4.0, 0.0],
            [4.0, 1.0],
            [1.0, 1.0],
            [1.0, 3.0],
            [0.0, 3.0],
        ];
        let tris = triangulate(&l);
        assert_eq!(tris.len(), 4);
        assert!(
            (covered(&l, &tris) - 6.0).abs() < 1e-9,
            "{}",
            covered(&l, &tris)
        );
    }

    #[test]
    fn a_clockwise_outline_gives_the_same_fill() {
        let sq: [P2; 4] = [[0.0, 0.0], [0.0, 2.0], [2.0, 2.0], [2.0, 0.0]];
        let tris = triangulate(&sq);
        assert_eq!(tris.len(), 2);
        assert!((covered(&sq, &tris) - 4.0).abs() < 1e-9);
    }

    /// A scene on a slope that rises one metre every ten metres east.
    fn hillside() -> Value {
        let land = Terrain {
            half: 200.0,
            n: 5,
            h: (0..25)
                .map(|i| ((i % 5) as f64 * 100.0 - 200.0) / 10.0)
                .collect(),
        };
        json!({"terrain": land.to_json(),
            "buildings": [{"pts": [[100, 0], [120, 0], [120, 20], [100, 20]], "h": 10.0}],
            "roads": [{"pts": [[-150, 50], [150, 50]], "w": 9.0, "kind": "primary"}],
            "parks": [{"pts": [[-100, -100], [0, -100], [0, -20], [-100, -20]]}],
            "trees": [{"at": [-50, 0]}]})
    }

    #[test]
    fn on_a_slope_everything_stands_on_the_land() {
        let s = 1.0;
        let groups = build_meshes(&hillside(), s, false);
        let named = |n: &str| {
            groups
                .iter()
                .find(|g| g.name == n)
                .cloned()
                .unwrap_or_default()
        };
        let on_land = |g: &Group, lift: f64| {
            g.verts
                .iter()
                .all(|v| (v[2] - (v[0] / 10.0 + lift)).abs() < 1e-6)
        };
        let road = named("road");
        assert!(
            road.verts.len() > 40,
            "the road has a point every few metres"
        );
        assert!(on_land(&road, 0.004 + LIFT), "the road follows the slope");
        let park = named("park");
        assert!(
            park.tris.len() > 2,
            "the park is cut finer than its outline"
        );
        assert!(on_land(&park, 0.002 + LIFT));
        // The building's foot is the lowest ground under it (x = 100 -> 10 m), its roof flat.
        let low = |g: &Group| g.verts.iter().map(|v| v[2]).fold(f64::INFINITY, f64::min);
        let wall = groups
            .iter()
            .find(|g| g.name.starts_with("wall"))
            .cloned()
            .unwrap_or_default();
        assert!((low(&wall) - 10.0).abs() < 1e-6, "{}", low(&wall));
        assert!(
            (low(&named("trunk")) + 5.0).abs() < 1e-6,
            "the tree at x = -50 stands 5 m down"
        );
        let ground = named("ground");
        assert!(ground.tris.len() > 2);
        assert!(
            ground
                .verts
                .iter()
                .any(|v| (v[2] - (20.0 - 0.005)).abs() < 1e-6)
        );
    }

    #[test]
    fn flat_land_is_built_exactly_as_without_terrain() {
        let mut scene = hillside();
        let flat = scene.clone();
        if let Some(h) = scene.pointer_mut("/terrain/h") {
            *h = json!(vec![0.3; 25]);
        }
        let mut bare = flat;
        if let Some(fields) = bare.as_object_mut() {
            fields.remove("terrain");
        }
        let (a, b) = (
            build_meshes(&scene, 1.0, false),
            build_meshes(&bare, 1.0, false),
        );
        assert_eq!(a.len(), b.len());
        for (x, y) in a.iter().zip(&b) {
            assert_eq!(x.verts, y.verts, "{}", x.name);
        }
    }

    #[test]
    fn a_prism_has_walls_and_a_roof() {
        let mut g = Group::new("t", [1.0; 3], 0.5);
        let mut roof = Group::new("r", [1.0; 3], 0.5);
        let square = [[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]];
        prism(&mut g, &mut roof, &square, 0.0, 3.0, 1.0);
        assert_eq!(g.verts.len(), 8);
        assert_eq!(g.tris.len(), 8, "four walls of two triangles each");
        assert_eq!(
            roof.tris.len(),
            2,
            "a roof of two triangles, in its own group"
        );
        assert!(roof.verts.iter().all(|v| v[2] == 3.0));
        assert!(g.verts.iter().all(|v| v[2] == 0.0 || v[2] == 3.0));
    }

    #[test]
    fn a_ribbon_is_as_wide_as_asked() {
        let mut g = Group::new("t", [1.0; 3], 0.5);
        ribbon(&mut g, &[[0.0, 0.0], [10.0, 0.0]], 4.0, 0.0, 1.0);
        let ys: Vec<f64> = g.verts.iter().map(|v| v[1]).collect();
        assert_eq!(ys.iter().cloned().fold(f64::MIN, f64::max), 2.0);
        assert_eq!(ys.iter().cloned().fold(f64::MAX, f64::min), -2.0);
        assert_eq!(g.tris.len(), 2);
    }

    #[test]
    fn a_scene_becomes_files_and_a_manifest() {
        let scene = json!({
            "buildings": [{"pts": [[0,0],[10,0],[10,10],[0,10]], "h": 60.0}],
            "roads": [{"pts": [[-20,-5],[20,-5]], "w": 8.0, "kind": "primary", "toll": false, "tunnel": false, "layer": 0},
                      {"pts": [[-20,5],[20,5]], "w": 8.0, "kind": "primary", "toll": false, "tunnel": true, "layer": -1}],
            "rails": [], "water": [], "credit": "(c) OSM"});
        let dir = std::env::temp_dir().join(format!("sanggar-mesh-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let manifest = write_meshes(&scene, &dir, 0.1, false).unwrap_or_default();
        assert!(Path::new(&manifest).exists());
        let names: Vec<String> = build_meshes(&scene, 0.1, false)
            .iter()
            .map(|g| g.name.clone())
            .collect();
        assert!(
            names.contains(&"glass0".to_owned()),
            "a 60 m tower is glass: {names:?}"
        );
        assert!(names.contains(&"road".to_owned()) && names.contains(&"ground".to_owned()));
        let roads = build_meshes(&scene, 0.1, false)
            .into_iter()
            .find(|g| g.name == "road");
        assert_eq!(
            roads.map(|g| g.tris.len()),
            Some(2),
            "the tunnel is not drawn on the surface"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn dashes_alternate_paint_and_gap_along_the_line() {
        let ds = dashes(&[[0.0, 0.0], [27.0, 0.0]], 3.0, 6.0);
        assert_eq!(
            ds.len(),
            3,
            "27 m is three periods of 3 m paint and 6 m gap"
        );
        let first = ds.first().and_then(|d| d.first()).copied();
        assert_eq!(first, Some([0.0, 0.0]));
        let end = ds.first().and_then(|d| d.last()).map(|p| p[0]);
        assert!(end.is_some_and(|x| (x - 3.0).abs() < 1e-9), "{end:?}");
    }

    #[test]
    fn a_line_moves_to_its_left_by_the_offset() {
        let moved = offset_line(&[[0.0, 0.0], [10.0, 0.0]], 2.0);
        assert!(moved.iter().all(|p| (p[1] - 2.0).abs() < 1e-9), "{moved:?}");
    }

    #[test]
    fn shrinking_keeps_the_centre_and_scales_the_size() {
        let sq = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        let small = shrink(&sq, 0.5);
        assert!((area2(&small).abs() / 2.0 - 25.0).abs() < 1e-9);
        assert_eq!(small.first().copied(), Some([2.5, 2.5]));
    }

    #[test]
    fn a_small_low_building_is_a_house_under_a_pitched_roof() {
        let block = |w: f64, d: f64, h: f64, how: &str| json!({"pts": [[0.0, 0.0], [w, 0.0], [w, d], [0.0, d]], "h": h, "h_src": how});
        let top = |b: Value| {
            let scene = json!({"buildings": [b], "roads": []});
            build_meshes(&scene, 1.0, false)
                .into_iter()
                .find(|g| g.name == "roof")
                .map_or(0.0, |g| g.verts.iter().map(|v| v[2]).fold(0.0, f64::max))
        };
        // 12 x 8 m and 10 m by guess: two storeys of 6.4 m and a ridge 0.33 * 8 * 1.08 over
        // them (the eaves reach out, so the roof is a little wider than the walls).
        let ridge = top(block(12.0, 8.0, 10.0, "guess"));
        assert!(
            (ridge - (HOUSE_TALL + 8.0 * 1.08 * 0.33)).abs() < 1e-6,
            "{ridge}"
        );
        // A height the map gives is kept, and the house still gets its roof.
        assert!(top(block(12.0, 8.0, 8.0, "tag")) > 8.0 + 1.2);
        // A block of flats, a mall and a tower keep a flat roof at their height.
        assert!((top(block(12.0, 8.0, 14.0, "tag")) - 14.0).abs() < 1e-6);
        assert!(
            (top(block(40.0, 30.0, 10.0, "guess")) - 11.8).abs() < 1e-6,
            "roof box"
        );
        // An L-shaped outline is not given a roof that would hang over its yard.
        let ell = [
            [0.0, 0.0],
            [10.0, 0.0],
            [10.0, 4.0],
            [4.0, 4.0],
            [4.0, 10.0],
            [0.0, 10.0],
        ];
        assert!(!convex(&ell) && !is_house(&ell, 6.0));
        assert!(is_house(
            &[[0.0, 0.0], [12.0, 0.0], [12.0, 8.0], [0.0, 8.0]],
            6.4
        ));
        // A house has one small window per bay on each floor, not a shopfront.
        let plan = [[0.0, 0.0], [20.0, 0.0], [20.0, 4.0], [0.0, 4.0]];
        let mut g = Group::new("w", [0.2; 3], 0.2);
        windows(&mut g, &plan, 6.4, Front::House, 1.0);
        assert_eq!(
            g.tris.len(),
            2 * 2 * 6 * 2,
            "two walls, two floors, six bays"
        );
        let widest = g
            .verts
            .chunks(4)
            .filter_map(|q| Some(q.get(1)?[0] - q.first()?[0]));
        assert!(widest.fold(0.0, f64::max) < 1.4, "a house window is narrow");
    }

    #[test]
    fn a_hip_roof_has_a_ridge_and_a_tent_roof_a_point() {
        let mut hip = Group::new("r", [0.5; 3], 0.5);
        pitched(
            &mut hip,
            &[[0.0, 0.0], [12.0, 0.0], [12.0, 6.0], [0.0, 6.0]],
            5.0,
            1.0,
        );
        // Four eaves and the two ends of the ridge, 3 m in from each short side, 0.33 * 6 up.
        assert_eq!((hip.verts.len(), hip.tris.len()), (6, 6));
        let ridge: Vec<[f64; 3]> = hip.verts.iter().filter(|v| v[2] > 5.0).copied().collect();
        assert_eq!(ridge.len(), 2);
        assert!(
            ridge
                .iter()
                .all(|v| (v[1] - 3.0).abs() < 1e-9 && (v[2] - 6.98).abs() < 1e-9)
        );
        let ends: Vec<f64> = ridge.iter().map(|v| v[0]).collect();
        assert!(ends.contains(&3.0) && ends.contains(&9.0), "{ends:?}");
        // Every face looks up: seen from above its corners run counter-clockwise.
        let up = |g: &Group| {
            g.tris.iter().all(|t| {
                let p = |i: usize| g.verts.get(i).copied().unwrap_or([0.0; 3]);
                let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
                (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]) > 0.0
            })
        };
        assert!(up(&hip));
        let mut tent = Group::new("r", [0.5; 3], 0.5);
        let five = [[0.0, 0.0], [6.0, 0.0], [8.0, 4.0], [3.0, 7.0], [-2.0, 4.0]];
        pitched(&mut tent, &five, 5.0, 1.0);
        assert_eq!((tent.verts.len(), tent.tris.len()), (6, 5));
        assert!(up(&tent));
    }

    #[test]
    fn a_wall_gets_a_shopfront_and_a_window_per_bay_on_each_floor_above() {
        let mut g = Group::new("w", [0.2; 3], 0.2);
        // 20 x 4 m footprint, 10 m tall: a shopfront and floor((10 - 4.3) / 3.3) = one upper
        // floor, on two long walls of floor(18.4 / 3) = six bays each.
        let plan = [[0.0, 0.0], [20.0, 0.0], [20.0, 4.0], [0.0, 4.0]];
        windows(&mut g, &plan, 10.0, Front::Shop, 1.0);
        assert_eq!(
            g.tris.len(),
            2 * 2 * 6 * 2,
            "two walls, two storeys, six bays, two triangles"
        );
        let mut tower = Group::new("t", [0.2; 3], 0.2);
        windows(&mut tower, &plan, 10.0, Front::Glass, 1.0);
        assert_eq!(
            tower.tris.len(),
            2 * 2 * 2,
            "a glass tower keeps one strip per floor"
        );
    }

    #[test]
    fn a_crossing_paints_stripes_across_the_road() {
        let scene = json!({"buildings": [], "roads": [], "rails": [], "water": [],
            "crossings": [{"at": [0.0, 0.0], "ang": 0.0, "w": 9.0}]});
        let meshes = build_meshes(&scene, 1.0, false);
        let paint = meshes.iter().find(|g| g.name == "marking");
        assert_eq!(
            paint.map(|g| g.tris.len()),
            Some(10 * 2),
            "9 m of road gets ten stripes"
        );
    }

    #[test]
    fn street_things_and_trees_become_objects() {
        let scene = json!({"buildings": [], "roads": [], "rails": [], "water": [],
            "signals": [{"at": [0.0, 0.0]}], "stops": [{"at": [5.0, 0.0], "ang": 0.0}],
            "entrances": [{"at": [9.0, 0.0]}], "trees": [{"at": [12.0, 0.0]}]});
        let names: Vec<String> = build_meshes(&scene, 1.0, false)
            .into_iter()
            .map(|g| g.name)
            .collect();
        for want in ["pole", "shelter", "metro", "trunk", "crown"] {
            assert!(
                names.contains(&want.to_owned()),
                "{want} missing in {names:?}"
            );
        }
    }
}
