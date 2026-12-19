//! Geometry of a real place, made in Rust: buildings extruded from their outlines, roads and
//! rails as flat ribbons, water as flat shapes. The result is a few OBJ files (one per
//! colour, so thousands of buildings stay fast) and a manifest; Blender only imports them and
//! gives each its colour. Coordinates are z up, in scene units (`scale` units per metre).

use std::fs;
use std::path::Path;

use serde_json::{Value, json};

/// A point in the plane.
type P2 = [f64; 2];

/// Units per metre in the film scenes (a 4.4 m car is 0.58 units).
pub const SCALE: f64 = 0.132;

/// One mesh with one material.
#[derive(Debug, Default, Clone)]
pub struct Group {
    /// File and material name.
    pub name: String,
    /// Base colour, 0 to 1.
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
            colour,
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

/// Adds a prism: the outline `poly` (metres) from `z0` up by `h`, walls and a flat roof.
///
/// # Complexity
/// O(n^2) for n corners.
fn prism(g: &mut Group, poly: &[P2], z0: f64, h: f64, s: f64) {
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
    for [a, b, c] in triangulate(&pts) {
        let up = |i: usize| top.get(i).copied().unwrap_or(0);
        g.tris.push([up(a), up(b), up(c)]);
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

/// The wall colours (steady per building) and the glass tints of towers.
const WALLS: [[f64; 3]; 6] = [
    [0.93, 0.86, 0.74],
    [0.88, 0.78, 0.66],
    [0.80, 0.84, 0.88],
    [0.92, 0.80, 0.72],
    [0.84, 0.88, 0.78],
    [0.95, 0.93, 0.88],
];
/// Tints of tall glass towers.
const GLASS: [[f64; 3]; 3] = [[0.52, 0.74, 0.88], [0.45, 0.68, 0.82], [0.60, 0.80, 0.86]];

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
    for (i, b) in list("buildings").iter().enumerate() {
        let h = b.get("h").and_then(Value::as_f64).unwrap_or(10.0);
        let poly = pts_of(b.get("pts").unwrap_or(&Value::Null));
        if poly.len() < 3 || area2(&poly).abs() < 8.0 {
            continue;
        }
        let pool = if h >= 45.0 { &mut glass } else { &mut walls };
        let n = pool.len();
        if let Some(g) = pool.get_mut(i % n) {
            prism(g, &poly, 0.0, h * s, s);
        }
    }
    let mut road = Group::new("road", [0.20, 0.21, 0.24], 0.9);
    let mut toll = Group::new("toll", [0.15, 0.17, 0.24], 0.9);
    let mut foot = Group::new("foot", [0.78, 0.76, 0.72], 0.9);
    for r in list("roads") {
        let hidden = field(&r, "tunnel") == true && !tunnels;
        let layer = field(&r, "layer").as_i64().unwrap_or(0).max(0) as f64;
        let pts = pts_of(r.get("pts").unwrap_or(&Value::Null));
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
        if !hidden {
            ribbon(group, &pts, w, 0.004 + lift + layer * 5.0 * s, s);
        }
    }
    let mut rail = Group::new("rail", [0.38, 0.34, 0.30], 0.9);
    for r in list("rails") {
        if field(&r, "tunnel") != true || tunnels {
            let layer = field(&r, "layer").as_i64().unwrap_or(0).max(0) as f64;
            ribbon(
                &mut rail,
                &pts_of(r.get("pts").unwrap_or(&Value::Null)),
                3.0,
                0.006 + layer * 5.0 * s,
                s,
            );
        }
    }
    let mut water = Group::new("water", [0.30, 0.58, 0.82], 0.3);
    for w in list("water") {
        let pts = pts_of(w.get("pts").unwrap_or(&Value::Null));
        if field(&w, "area") == true && pts.len() > 3 {
            let ring: Vec<P2> = pts.iter().take(pts.len() - 1).copied().collect();
            let base: Vec<usize> = ring
                .iter()
                .map(|p| water.vert(p[0] * s, p[1] * s, 0.003))
                .collect();
            for [a, b, c] in triangulate(&ring) {
                let i = |k: usize| base.get(k).copied().unwrap_or(0);
                water.tris.push([i(a), i(b), i(c)]);
            }
        } else {
            ribbon(
                &mut water,
                &pts,
                field(&w, "w").as_f64().unwrap_or(6.0),
                0.003,
                s,
            );
        }
    }
    let mut ground = Group::new("ground", [0.62, 0.70, 0.52], 0.95);
    let e = 2000.0 * s;
    let [c0, c1, c2, c3] =
        [(-e, -e), (e, -e), (e, e), (-e, e)].map(|(x, y)| ground.vert(x, y, -0.005));
    ground.tris.push([c0, c1, c2]);
    ground.tris.push([c0, c2, c3]);
    let mut all = walls;
    all.extend(glass);
    all.extend([road, toll, foot, rail, water, ground]);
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

    #[test]
    fn a_prism_has_walls_and_a_roof() {
        let mut g = Group::new("t", [1.0; 3], 0.5);
        prism(
            &mut g,
            &[[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]],
            0.0,
            3.0,
            1.0,
        );
        assert_eq!(g.verts.len(), 8);
        assert_eq!(
            g.tris.len(),
            8 + 2,
            "four walls of two triangles, and a roof of two"
        );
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
}
