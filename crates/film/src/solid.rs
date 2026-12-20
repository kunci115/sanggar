//! The solid a piece's recipe describes, built in Rust: every part becomes a closed shell of
//! triangles at its true size, placed, repeated, mirrored and turned as the recipe says
//! (see [`crate::recipe::clean_piece`], whose output this reads). From the shells come the
//! files a piece is handed over as (a glTF binary with its materials, an STL to print) and
//! what is measured of it. Nothing here reads or writes a file: the caller keeps the bytes.

use std::collections::BTreeMap;
use std::f64::consts::PI;

use serde_json::{Value, json};

use crate::along::{Point, SPAN_STEPS, Station, rounded, spaced, stations};

/// The most shells a piece is built of; what would take it past this is left out.
pub const MOST_SHELLS: usize = 2000;
/// How many sides a round thing is drawn with.
const SIDES: usize = 24;
/// Faces that meet at less than this many degrees are shaded as one curved surface.
const CREASE: f64 = 40.0;

/// One part as built: a closed surface of triangles.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shell {
    /// Where each vertex is, in the recipe's unit, z up.
    pub positions: Vec<Point>,
    /// The three vertices of each face, counted anticlockwise from outside.
    pub triangles: Vec<[usize; 3]>,
    /// Whether every face is shaded flat (a box, a cut stone) and not as a curved surface.
    pub flat: bool,
}

/// Everything of one material.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Group {
    /// The material as the recipe gives it: name, color, rough, metal, glow.
    pub material: Value,
    /// The parts of this material, every copy of a repeated or mirrored part by itself.
    pub shells: Vec<Shell>,
}

/// A piece as built.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Solid {
    /// The unit of every position: "m" or "mm".
    pub units: String,
    /// One group for each material of the recipe, in the recipe's order.
    pub groups: Vec<Group>,
    /// The id of every part that could not be built and so is not in the piece.
    pub left_out: Vec<String>,
}

/// The sum of two points.
///
/// # Complexity
/// O(1).
pub(crate) fn add(a: Point, b: Point) -> Point {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// From `b` to `a`.
///
/// # Complexity
/// O(1).
pub(crate) fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// `a`, `k` times as long.
///
/// # Complexity
/// O(1).
pub(crate) fn scaled(a: Point, k: f64) -> Point {
    [a[0] * k, a[1] * k, a[2] * k]
}

/// The dot product.
///
/// # Complexity
/// O(1).
pub(crate) fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The cross product.
///
/// # Complexity
/// O(1).
pub(crate) fn cross(a: Point, b: Point) -> Point {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// `a` at length one; `a` itself when it has no length.
///
/// # Complexity
/// O(1).
pub(crate) fn unit(a: Point) -> Point {
    let length = dot(a, a).sqrt();
    if length > 1e-12 {
        scaled(a, 1.0 / length)
    } else {
        a
    }
}

/// `p` turned by `degrees` about x, then y, then z (the order Blender turns an object in).
///
/// # Complexity
/// O(1).
fn turned(p: Point, degrees: Point) -> Point {
    let [x, y, z] = p;
    let (s, c) = degrees[0].to_radians().sin_cos();
    let (y, z) = (y * c - z * s, y * s + z * c);
    let (s, c) = degrees[1].to_radians().sin_cos();
    let (x, z) = (x * c + z * s, z * c - x * s);
    let (s, c) = degrees[2].to_radians().sin_cos();
    [x * c - y * s, x * s + y * c, z]
}

/// Three numbers of `value`; zero where one is missing.
///
/// # Complexity
/// O(1).
fn point(value: Option<&Value>) -> Point {
    let at = |i: usize| {
        value
            .and_then(|v| v.get(i))
            .and_then(Value::as_f64)
            .unwrap_or(0.0)
    };
    [at(0), at(1), at(2)]
}

/// Which of x, y, z an axis name stands for; z for anything else.
///
/// # Complexity
/// O(1).
fn axis_of(part: &Value) -> usize {
    match part.get("axis").and_then(Value::as_str) {
        Some("x") => 0,
        Some("y") => 1,
        _ => 2,
    }
}

/// The two directions across an axis and the one along it. A polar angle starts at the first
/// and turns towards the second: about z from +x to +y, about x from +y to +z, about y from
/// +z to +x.
///
/// # Complexity
/// O(1).
pub(crate) fn basis(axis: usize) -> (Point, Point, Point) {
    let x = [1.0, 0.0, 0.0];
    let y = [0.0, 1.0, 0.0];
    let z = [0.0, 0.0, 1.0];
    match axis {
        0 => (y, z, x),
        1 => (z, x, y),
        _ => (x, y, z),
    }
}

impl Shell {
    /// Where vertex `i` is; the origin when there is none.
    ///
    /// # Complexity
    /// O(1).
    fn corner(&self, i: usize) -> Point {
        self.positions.get(i).copied().unwrap_or_default()
    }

    /// The three corners of a face.
    ///
    /// # Complexity
    /// O(1).
    fn face(&self, [a, b, c]: [usize; 3]) -> [Point; 3] {
        [self.corner(a), self.corner(b), self.corner(c)]
    }

    /// What the shell encloses, in cubic units: positive when its faces look outward.
    ///
    /// # Complexity
    /// O(t) for t triangles.
    pub fn volume(&self) -> f64 {
        self.triangles
            .iter()
            .map(|&t| {
                let [a, b, c] = self.face(t);
                dot(a, cross(b, c)) / 6.0
            })
            .sum()
    }

    /// The shell with every vertex moved by `to`.
    ///
    /// # Complexity
    /// O(v) for v vertices.
    fn moved(&self, to: impl Fn(Point) -> Point) -> Self {
        Self {
            positions: self.positions.iter().map(|&p| to(p)).collect(),
            triangles: self.triangles.clone(),
            flat: self.flat,
        }
    }

    /// The shell with its faces looking outward: all of them are turned over when it encloses
    /// a negative volume, as it does after it was mirrored.
    ///
    /// # Complexity
    /// O(t) for t triangles.
    fn outward(mut self) -> Self {
        if self.volume() < 0.0 {
            for [_, b, c] in &mut self.triangles {
                std::mem::swap(b, c);
            }
        }
        self
    }

    /// Every face with the direction each of its corners is lit from. A flat shell is lit by
    /// the face alone; on a curved one a corner takes the faces around it that meet this one
    /// at less than [`CREASE`] degrees, so a tube is round and its cut end stays sharp.
    ///
    /// # Complexity
    /// O(t * d) for t triangles and d faces around a vertex (6 on these shells, more at the
    /// pole of a sphere and the centre of a cap).
    fn lit(&self) -> Vec<[(Point, Point); 3]> {
        let normals: Vec<Point> = self
            .triangles
            .iter()
            .map(|&t| {
                let [a, b, c] = self.face(t);
                cross(sub(b, a), sub(c, a))
            })
            .collect();
        let mut around: Vec<Vec<usize>> = vec![Vec::new(); self.positions.len()];
        for (t, tri) in self.triangles.iter().enumerate() {
            for &v in tri {
                if let Some(faces) = around.get_mut(v) {
                    faces.push(t);
                }
            }
        }
        let limit = CREASE.to_radians().cos();
        self.triangles
            .iter()
            .zip(&normals)
            .map(|(tri, &own)| {
                let flat = unit(own);
                tri.map(|v| {
                    let soft = around.get(v).filter(|_| !self.flat).map(|faces| {
                        faces
                            .iter()
                            .filter_map(|&f| normals.get(f).copied())
                            .filter(|&n| dot(unit(n), flat) > limit)
                            .fold([0.0; 3], add)
                    });
                    (self.corner(v), soft.map_or(flat, unit))
                })
            })
            .collect()
    }
}

/// The cut of a convex outline of `m` points into triangles: a fan from the first point.
///
/// # Complexity
/// O(m).
fn fan(m: usize) -> Vec<[usize; 3]> {
    (1..m.saturating_sub(1)).map(|k| [0, k, k + 1]).collect()
}

/// A shell through `rings`, each of the same number of points: every ring is joined to the
/// next, the last to the first when `closed`, and the two ends are capped with the triangles
/// of `cap` (indices into a ring, turning as its points do) when it is not. Empty when there
/// is nothing to join.
///
/// # Complexity
/// O(n * m) for n rings of m points.
fn lofted(rings: &[Vec<Point>], closed: bool, flat: bool, cap: &[[usize; 3]]) -> Shell {
    let (n, m) = (rings.len(), rings.first().map_or(0, Vec::len));
    if n < 2 || m < 3 || rings.iter().any(|ring| ring.len() != m) {
        return Shell::default();
    }
    let mut triangles = Vec::new();
    for i in 0..if closed { n } else { n - 1 } {
        let j = (i + 1) % n;
        for k in 0..m {
            let l = (k + 1) % m;
            let (a, b, c, d) = (i * m + k, i * m + l, j * m + l, j * m + k);
            triangles.extend([[a, b, c], [a, c, d]]);
        }
    }
    if !closed {
        let end = (n - 1) * m;
        for &[a, b, c] in cap {
            triangles.extend([[a, c, b], [end + a, end + b, end + c]]);
        }
    }
    Shell {
        positions: rings.iter().flatten().copied().collect(),
        triangles,
        flat,
    }
}

/// A point of a shape drawn in a box of side one with its axis on z, as it lies in a part of
/// `size` whose axis is `axis`.
///
/// # Complexity
/// O(1).
fn fitted([x, y, z]: Point, axis: usize, size: Point) -> Point {
    let [sx, sy, sz] = size;
    match axis {
        0 => [z * sx, x * sy, y * sz],
        1 => [x * sx, z * sy, y * sz],
        _ => [x * sx, y * sy, z * sz],
    }
}

/// A circle of [`SIDES`] points of `radius` at height `z`, about the z axis.
///
/// # Complexity
/// O(SIDES).
fn circle(radius: f64, z: f64) -> Vec<Point> {
    (0..SIDES)
        .map(|i| {
            let (s, c) = (2.0 * PI * i as f64 / SIDES as f64).sin_cos();
            [radius * c, radius * s, z]
        })
        .collect()
}

/// A box, a cylinder, a cone or a sphere of the part's size, centred on the origin.
///
/// # Complexity
/// O(SIDES^2) for a sphere, O(SIDES) for a cylinder or cone, O(1) for a box.
fn simple(shape: &str, part: &Value) -> Shell {
    let (axis, size) = (axis_of(part), point(part.get("size")));
    let fit = |shell: Shell| shell.moved(|p| fitted(p, axis, size));
    match shape {
        "box" => {
            let square = |z: f64| {
                vec![
                    [-0.5, -0.5, z],
                    [0.5, -0.5, z],
                    [0.5, 0.5, z],
                    [-0.5, 0.5, z],
                ]
            };
            lofted(&[square(-0.5), square(0.5)], false, true, &fan(4)).moved(|p| fitted(p, 2, size))
        }
        "cylinder" => fit(lofted(
            &[circle(0.5, -0.5), circle(0.5, 0.5)],
            false,
            false,
            &fan(SIDES),
        )),
        "cone" => {
            let mut positions = circle(0.5, -0.5);
            positions.push([0.0, 0.0, 0.5]);
            let mut triangles = Vec::new();
            for k in 0..SIDES {
                triangles.push([k, (k + 1) % SIDES, SIDES]);
                if k > 0 && k + 1 < SIDES {
                    triangles.push([0, k + 1, k]);
                }
            }
            fit(Shell {
                positions,
                triangles,
                flat: false,
            })
        }
        _ => {
            let rows = SIDES / 2;
            let mut positions = vec![[0.0, 0.0, -0.5]];
            for row in 1..rows {
                let (s, c) = (PI * row as f64 / rows as f64).sin_cos();
                positions.extend(circle(0.5 * s, -0.5 * c));
            }
            positions.push([0.0, 0.0, 0.5]);
            let (ring, top) = (
                |row: usize, k: usize| 1 + (row - 1) * SIDES + k % SIDES,
                positions.len() - 1,
            );
            let mut triangles = Vec::new();
            for k in 0..SIDES {
                triangles.push([0, ring(1, k + 1), ring(1, k)]);
                triangles.push([top, ring(rows - 1, k), ring(rows - 1, k + 1)]);
                for row in 1..rows - 1 {
                    let (a, b) = (ring(row, k), ring(row, k + 1));
                    let (c, d) = (ring(row + 1, k + 1), ring(row + 1, k));
                    triangles.extend([[a, b, c], [a, c, d]]);
                }
            }
            fit(Shell {
                positions,
                triangles,
                flat: false,
            })
        }
    }
}

/// An outline as it is drawn: its points across and up, whether it is shaded flat, and the
/// triangles that cut its two ends.
type Outline = (Vec<[f64; 2]>, bool, Vec<[usize; 3]>);

/// The outline a swept part is drawn with: its points across and up, whether it is shaded
/// flat, and how its two ends are cut into triangles. A dome is flat underneath and rounded
/// on top: the section of a ring's band. A `points` outline is cut by
/// [`crate::outline::triangulated`]; `None` when it cannot be (it crosses itself).
///
/// # Complexity
/// O(1) for the plain kinds (at most 15 points); O(n^2) for a free outline of n points, at
/// most 64, because it is cut into triangles by ear clipping.
fn outline(profile: Option<&Value>) -> Option<Outline> {
    let side = |key: &str| {
        profile
            .and_then(|p| p.get(key))
            .and_then(Value::as_f64)
            .unwrap_or(1.0)
    };
    let (w, h) = (side("width"), side("height"));
    let convex = |points: Vec<[f64; 2]>, flat: bool| {
        let cap = fan(points.len());
        Some((points, flat, cap))
    };
    match profile.and_then(|p| p.get("kind")).and_then(Value::as_str) {
        Some("rect") => convex(
            vec![
                [-w / 2.0, -h / 2.0],
                [w / 2.0, -h / 2.0],
                [w / 2.0, h / 2.0],
                [-w / 2.0, h / 2.0],
            ],
            true,
        ),
        Some("dome") => {
            let foot = h * 0.27;
            let mut points = vec![[-w / 2.0, -h / 2.0], [w / 2.0, -h / 2.0]];
            points.extend((0..=12).map(|i| {
                let (s, c) = (PI * f64::from(i) / 12.0).sin_cos();
                [w / 2.0 * c, -h / 2.0 + foot + (h - foot) * s]
            }));
            convex(points, false)
        }
        Some("points") => {
            let points: Vec<[f64; 2]> = profile
                .and_then(|p| p.get("points"))
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(|p| {
                    let at = |i: usize| p.get(i).and_then(Value::as_f64).unwrap_or(0.0);
                    [at(0), at(1)]
                })
                .collect();
            let cap = crate::outline::triangulated(&points)?;
            Some((points, true, cap))
        }
        _ => convex(
            (0..12)
                .map(|i| {
                    let (s, c) = (2.0 * PI * f64::from(i) / 12.0).sin_cos();
                    [w / 2.0 * c, h / 2.0 * s]
                })
                .collect(),
            false,
        ),
    }
}

/// A swept part: its outline carried along its path, scaled from the first factor of its
/// `taper` to the second by the distance covered (a closed sweep is not tapered).
///
/// # Complexity
/// O(s) for s stations: the points of the path, times [`crate::along::SPAN_STEPS`] when it is smooth, or
/// the degrees a polar path turns.
fn sweep(part: &Value) -> Shell {
    let path: Vec<Point> = part
        .get("path")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|p| point(Some(p)))
        .collect();
    let flag = |key: &str| part.get(key).and_then(Value::as_bool) == Some(true);
    let closed = flag("closed");
    let polar = part.get("coords").and_then(Value::as_str) == Some("polar");
    let stations = stations(&path, polar, axis_of(part), closed, flag("smooth"));
    let Some((points, flat, cap)) = outline(part.get("profile")) else {
        return Shell::default();
    };
    let taper = if closed {
        (1.0, 1.0)
    } else {
        let at = |i: usize| {
            part.pointer(&format!("/taper/{i}"))
                .and_then(Value::as_f64)
                .unwrap_or(1.0)
        };
        (at(0), at(1))
    };
    let mut run = 0.0;
    let mut last: Option<Point> = None;
    let along: Vec<f64> = stations
        .iter()
        .map(|&(at, _, _)| {
            run += last.map_or(0.0, |l| dot(sub(at, l), sub(at, l)).sqrt());
            last = Some(at);
            run
        })
        .collect();
    let length = along.last().copied().unwrap_or(0.0);
    let rings: Vec<Vec<Point>> = stations
        .iter()
        .zip(&along)
        .map(|(&(at, across, up), &d)| {
            let t = if length > 1e-12 { d / length } else { 0.0 };
            let k = taper.0 + (taper.1 - taper.0) * t;
            points
                .iter()
                .map(|&[x, y]| add(at, add(scaled(across, x * k), scaled(up, y * k))))
                .collect()
        })
        .collect();
    lofted(&rings, closed, flat, &cap)
}

/// How many sides a turned shape is drawn with.
const TURNED_SIDES: usize = 48;

/// A shape turned about the part's axis from its `outline` of [radius, height] points,
/// heights counted from the origin. A point on the axis is one vertex (a pole), not a
/// ring of coincident ones; an open outline is closed to the axis by a disc at each end that
/// is not already a point; a closed one is joined last to first and has no ends.
///
/// # Complexity
/// O(n * TURNED_SIDES) for n outline points, times [`crate::along::SPAN_STEPS`] when it is smooth.
fn lathe(part: &Value) -> Shell {
    let flag = |key: &str| part.get(key).and_then(Value::as_bool) == Some(true);
    let closed = flag("closed");
    let given: Vec<Point> = part
        .get("outline")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|p| {
            let at = |i: usize| p.get(i).and_then(Value::as_f64).unwrap_or(0.0);
            [at(0).max(0.0), at(1), 0.0]
        })
        .collect();
    let curve = if flag("smooth") {
        // The curve may overshoot a corner; each of its points is held between the two outline
        // points its span runs between, so a thin stem next to a wide bowl stays a stem.
        let count = given.len();
        let held: Vec<Point> = rounded(&given, closed)
            .into_iter()
            .enumerate()
            .map(|(k, p)| {
                let span = k / SPAN_STEPS;
                let a = given.get(span.min(count.saturating_sub(1))).copied();
                let b = given.get((span + 1) % count.max(1)).copied().or(a);
                match (a, b) {
                    (Some(a), Some(b)) => {
                        let b = if closed || span + 1 < count { b } else { a };
                        [
                            p[0].clamp(a[0].min(b[0]), a[0].max(b[0])),
                            p[1].clamp(a[1].min(b[1]), a[1].max(b[1])),
                            0.0,
                        ]
                    }
                    _ => p,
                }
            })
            .collect();
        held
    } else {
        given
    };
    let n = curve.len();
    if n < 2 {
        return Shell::default();
    }
    let (mut positions, mut first, mut pole) = (Vec::new(), Vec::new(), Vec::new());
    for &[r, h, _] in &curve {
        first.push(positions.len());
        let on_axis = r < 1e-9;
        pole.push(on_axis);
        if on_axis {
            positions.push([0.0, 0.0, h]);
        } else {
            positions.extend((0..TURNED_SIDES).map(|k| {
                let (sin, cos) = (2.0 * PI * k as f64 / TURNED_SIDES as f64).sin_cos();
                [r * cos, r * sin, h]
            }));
        }
    }
    let at = |i: usize, k: usize| {
        let base = first.get(i).copied().unwrap_or(0);
        if pole.get(i) == Some(&true) {
            base
        } else {
            base + k % TURNED_SIDES
        }
    };
    let on = |i: usize| pole.get(i) == Some(&true);
    let mut triangles = Vec::new();
    for i in 0..if closed { n } else { n - 1 } {
        let j = (i + 1) % n;
        for k in 0..TURNED_SIDES {
            let (a, b, c, d) = (at(i, k), at(i, k + 1), at(j, k + 1), at(j, k));
            match (on(i), on(j)) {
                (false, false) => triangles.extend([[a, b, c], [a, c, d]]),
                (true, false) => triangles.push([a, c, d]),
                (false, true) => triangles.push([a, b, c]),
                (true, true) => {}
            }
        }
    }
    if !closed {
        for (end, start) in [(0, true), (n - 1, false)] {
            if on(end) {
                continue;
            }
            let height = curve.get(end).map_or(0.0, |p| p[1]);
            let centre = positions.len();
            positions.push([0.0, 0.0, height]);
            for k in 0..TURNED_SIDES {
                let (a, b) = (at(end, k), at(end, k + 1));
                triangles.push(if start {
                    [centre, b, a]
                } else {
                    [centre, a, b]
                });
            }
        }
    }
    let axis = axis_of(part);
    Shell {
        positions: positions
            .into_iter()
            .map(|p| fitted(p, axis, [1.0; 3]))
            .collect(),
        triangles,
        flat: false,
    }
}

/// A ring about the part's axis: the size along the axis is its thickness, the larger of the
/// other two its outer diameter.
///
/// # Complexity
/// O(360 / ARC_STEP).
fn torus(part: &Value) -> Shell {
    let (axis, size) = (axis_of(part), point(part.get("size")));
    let thick = size.get(axis).copied().unwrap_or(0.0);
    let outer = size
        .iter()
        .enumerate()
        .filter(|&(i, _)| i != axis)
        .map(|(_, &v)| v)
        .fold(0.0, f64::max);
    let radius = ((outer - thick) / 2.0).max(thick * 0.05);
    let name = ["x", "y", "z"].get(axis).copied().unwrap_or("z");
    sweep(&json!({"coords": "polar", "closed": true, "axis": name,
        "profile": {"kind": "round", "width": thick, "height": thick},
        "path": [[0.0, radius, 0.0], [120.0, radius, 0.0], [240.0, radius, 0.0]]}))
}

/// A brilliant-cut stone filling the part's size: the table up (+z), eight crown mains and
/// eight pavilion mains, a keel under a long stone. Width on x, length on y, depth on z.
///
/// # Complexity
/// O(1): 91 points, 178 faces.
fn gem(part: &Value) -> Shell {
    let [sx, sy, sz] = point(part.get("size"));
    let (top, edge, low) = (0.5, 0.25, 0.215);
    let keel = (sy - sx).max(0.0) * 0.22;
    let ring = |count: usize, shift: f64, wide: f64, z: f64, pull: f64| -> Vec<Point> {
        (0..count)
            .map(|i| {
                let (s, c) = (2.0 * PI * (i as f64 + shift) / count as f64).sin_cos();
                [sx * wide * s, sy * wide * c + pull * c.signum(), z * sz]
            })
            .collect()
    };
    // Girdle above and below (0, 32), table (64), crown break (72), pavilion break (80).
    let mut positions = ring(32, 0.0, 0.5, edge, 0.0);
    positions.extend(ring(32, 0.0, 0.5, low, 0.0));
    positions.extend(ring(8, 0.0, 0.275, top, 0.0));
    positions.extend(ring(8, 0.5, 0.395, edge + 0.25 * 0.58, 0.0));
    positions.extend(ring(8, 0.5, 0.18, low - (low + 0.5) * 0.7, keel * 0.5));
    positions.extend([
        [0.0, keel, -0.5 * sz],
        [0.0, -keel, -0.5 * sz],
        [0.0, 0.0, top * sz],
    ]);
    let (above, below) = (|j: usize| j % 32, |j: usize| 32 + j % 32);
    let (table, crown, pavilion) = (
        |i: usize| 64 + i % 8,
        |i: usize| 72 + i % 8,
        |i: usize| 80 + i % 8,
    );
    // The half of the stone a pavilion point lies in decides which end of the keel it runs to.
    let culet = |i: usize| {
        if keel > 0.0 && (2..6).contains(&(i % 8)) {
            89
        } else {
            88
        }
    };
    let mut triangles = Vec::new();
    for i in 0..8 {
        triangles.push([90, table(i), table(i + 1)]);
        triangles.push([table(i), crown(i), table(i + 1)]);
        triangles.push([crown(i), crown(i + 1), table(i + 1)]);
        triangles.push([crown(i), above(4 * i + 4), crown(i + 1)]);
        triangles.push([pavilion(i), below(4 * i + 4), pavilion(i + 1)]);
        triangles.push([pavilion(i), pavilion(i + 1), culet(i)]);
        if culet(i) != culet(i + 1) {
            triangles.push([pavilion(i + 1), culet(i + 1), culet(i)]);
        }
        for j in 4 * i..4 * i + 4 {
            triangles.push([crown(i), above(j), above(j + 1)]);
            triangles.push([pavilion(i), below(j), below(j + 1)]);
        }
    }
    for j in 0..32 {
        triangles.push([above(j), below(j), below(j + 1)]);
        triangles.push([above(j), below(j + 1), above(j + 1)]);
    }
    let mut shell = Shell {
        positions,
        triangles: Vec::new(),
        flat: true,
    };
    // The stone is seen whole from its middle, so each face is turned to look away from it.
    shell.triangles = triangles
        .into_iter()
        .map(|[a, b, c]| {
            let [p, q, r] = shell.face([a, b, c]);
            if dot(p, cross(sub(q, p), sub(r, p))) < 0.0 {
                [a, c, b]
            } else {
                [a, b, c]
            }
        })
        .collect();
    shell
}

/// One part about its own origin; `None` for a shape that cannot be built or is empty.
///
/// # Complexity
/// O(v) for the v vertices of the part.
fn shell_of(part: &Value) -> Option<Shell> {
    let shell = match part.get("shape").and_then(Value::as_str)? {
        shape @ ("box" | "cylinder" | "cone" | "sphere") => simple(shape, part),
        "torus" => torus(part),
        "sweep" => sweep(part),
        "lathe" => lathe(part),
        "gem" => gem(part),
        _ => return None,
    };
    (!shell.triangles.is_empty() && shell.volume().abs() > 1e-9).then_some(shell)
}

/// How a part or a group is placed: turned by `rot`, moved to `at + step * i`, mirrored across
/// an axis, and each copy turned once more about the origin of the piece by `turn * i`.
struct Placing {
    /// Degrees about x, y, z.
    rot: Point,
    /// Where it is put.
    at: Point,
    /// What each further copy is moved by.
    step: Point,
    /// What each further copy is turned by about the origin, in degrees.
    turn: Point,
    /// How many copies, 1 to 40.
    count: usize,
    /// The axis (0 for x, 1 for y) a mirrored copy is reflected across.
    across: Option<usize>,
    /// Stations the copies are set on instead of being repeated by `step` and `turn`: each
    /// copy stands there with its z along the direction up, its y across the path and its x
    /// completing the three.
    along: Option<Vec<Station>>,
}

impl Placing {
    /// The placing a part or a group of the recipe asks for.
    ///
    /// # Complexity
    /// O(1) without `repeat.along`; with it O(s + c) for s stations of the path (a polar path of
    /// 64 points may turn ten times over) and c copies (at most 200).
    fn of(holder: &Value) -> Self {
        Self {
            rot: point(holder.get("rot")),
            at: point(holder.get("at")),
            step: point(holder.pointer("/repeat/step")),
            turn: point(holder.pointer("/repeat/turn")),
            count: holder
                .pointer("/repeat/count")
                .and_then(Value::as_u64)
                .unwrap_or(1)
                .clamp(1, 40) as usize,
            across: match holder.get("mirror").and_then(Value::as_str) {
                Some("x") => Some(0),
                Some("y") => Some(1),
                _ => None,
            },
            along: holder.pointer("/repeat/along").map(Self::stations_of),
        }
    }

    /// The stations a `repeat.along` of the recipe asks for: the stations of its path (a
    /// closed one comes back to where it began), and from them those that are `spacing` apart,
    /// or `count` of them.
    ///
    /// # Complexity
    /// O(s + c) for s stations of the path and c copies (at most 200).
    fn stations_of(along: &Value) -> Vec<Station> {
        let path: Vec<Point> = along
            .get("path")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|p| point(Some(p)))
            .collect();
        let flag = |key: &str| along.get(key).and_then(Value::as_bool) == Some(true);
        let polar = along.get("coords").and_then(Value::as_str) == Some("polar");
        let mut all = stations(&path, polar, axis_of(along), flag("closed"), flag("smooth"));
        if let (true, Some(&first)) = (flag("closed"), all.first()) {
            all.push(first);
        }
        let spacing = along.get("spacing").and_then(Value::as_f64).unwrap_or(0.0);
        let count = along.get("count").and_then(Value::as_u64).unwrap_or(1) as usize;
        spaced(&all, spacing, count, flag("closed"))
    }

    /// Every copy of every shell in `shells`, placed. Stops at `limit` copies; the answer says
    /// whether more were asked for. Each copy faces outward, mirrored or not.
    ///
    /// # Complexity
    /// O(c * v) for c copies (at most `limit`) of shells of v vertices each.
    fn place(&self, shells: &[Shell], limit: usize) -> (Vec<Shell>, bool) {
        let sides = if self.across.is_some() { 2 } else { 1 };
        let count = self.along.as_ref().map_or(self.count, Vec::len);
        let asked = shells.len() * count * sides;
        let mut out = Vec::new();
        'all: for mirrored in [false, true] {
            if mirrored && self.across.is_none() {
                break;
            }
            for i in 0..count {
                for shell in shells {
                    if out.len() >= limit {
                        break 'all;
                    }
                    let i = i as f64;
                    out.push(
                        shell
                            .moved(|p| {
                                let mut q =
                                    match self.along.as_ref().and_then(|a| a.get(i as usize)) {
                                        Some(&(on, across, up)) => {
                                            let [x, y, z] = turned(p, self.rot);
                                            let side = cross(across, up);
                                            add(
                                                add(on, self.at),
                                                add(
                                                    add(scaled(side, x), scaled(across, y)),
                                                    scaled(up, z),
                                                ),
                                            )
                                        }
                                        None => add(
                                            turned(p, self.rot),
                                            add(self.at, scaled(self.step, i)),
                                        ),
                                    };
                                if let (true, Some(slot)) =
                                    (mirrored, self.across.and_then(|k| q.get_mut(k)))
                                {
                                    *slot = -*slot;
                                }
                                if self.along.is_some() {
                                    q
                                } else {
                                    turned(q, scaled(self.turn, i))
                                }
                            })
                            .outward(),
                    );
                }
            }
        }
        (out, asked > limit)
    }
}

/// The piece a cleaned recipe describes: a group for each material, a shell for each copy of
/// each part, a part that belongs to a group of the recipe placed and repeated with it. A part
/// of an unknown shape or material is left out, and so is what would make more than
/// [`MOST_SHELLS`] shells; each is named in `left_out`.
///
/// # Complexity
/// O(p * log (m + g) + s + v) for p parts, m materials, g groups, s stations along paths and v
/// vertices in all (at most [`MOST_SHELLS`] shells).
pub fn build(recipe: &Value) -> Solid {
    let mut groups: Vec<Group> = recipe
        .get("materials")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|material| Group {
            material: material.clone(),
            shells: Vec::new(),
        })
        .collect();
    let named: BTreeMap<String, usize> = groups
        .iter()
        .enumerate()
        .filter_map(|(i, g)| Some((g.material.get("name")?.as_str()?.to_owned(), i)))
        .collect();
    let together: BTreeMap<&str, Placing> = recipe
        .get("groups")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|g| Some((g.get("id")?.as_str()?, Placing::of(g))))
        .collect();
    let (mut left_out, mut made) = (Vec::new(), 0);
    for part in recipe
        .get("parts")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let id = part
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("part")
            .to_owned();
        let group = part
            .get("material")
            .and_then(Value::as_str)
            .and_then(|name| named.get(name))
            .and_then(|&i| groups.get_mut(i));
        let room = MOST_SHELLS - made;
        let (Some(group), Some(shell), true) = (group, shell_of(part), room > 0) else {
            left_out.push(id);
            continue;
        };
        let (mut placed, mut cut) = Placing::of(part).place(&[shell], room);
        if let Some(around) = part
            .get("group")
            .and_then(Value::as_str)
            .and_then(|name| together.get(name))
        {
            let (all, more) = around.place(&placed, room);
            (placed, cut) = (all, cut || more);
        }
        made += placed.len();
        group.shells.extend(placed);
        if cut {
            left_out.push(id);
        }
    }
    Solid {
        units: recipe
            .get("units")
            .and_then(Value::as_str)
            .unwrap_or("m")
            .to_owned(),
        groups,
        left_out,
    }
}

/// What can be measured of a piece: its unit, its extent on x, y, z, how low it reaches, how
/// many shells and triangles it has, the parts left out and, for each material, the volume of its shells added
/// up. Shells that overlap are counted twice there, so that volume is an upper bound.
///
/// # Complexity
/// O(v + t) for v vertices and t triangles in all.
pub fn measured(solid: &Solid) -> Value {
    let shells = || solid.groups.iter().flat_map(|g| &g.shells);
    let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in shells().flat_map(|s| &s.positions) {
        for ((l, h), v) in low.iter_mut().zip(&mut high).zip(p) {
            *l = l.min(*v);
            *h = h.max(*v);
        }
    }
    let empty = shells().all(|s| s.positions.is_empty());
    let round = |v: f64| (v * 1000.0).round() / 1000.0;
    let size: Vec<f64> = low
        .iter()
        .zip(&high)
        .map(|(l, h)| if empty { 0.0 } else { round(h - l) })
        .collect();
    let volume: serde_json::Map<String, Value> = solid
        .groups
        .iter()
        .filter_map(|g| {
            let name = g.material.get("name")?.as_str()?.to_owned();
            Some((name, json!(round(g.shells.iter().map(Shell::volume).sum()))))
        })
        .collect();
    json!({"units": solid.units, "size": size,
        "lowest": if empty { 0.0 } else { round(low[2]) },
        "parts": shells().count(), "left_out": solid.left_out,
        "triangles": shells().map(|s| s.triangles.len()).sum::<usize>(),
        "volume_of_parts": volume})
}

/// The piece as a glTF binary: a mesh for each material with its colour, metal and
/// roughness, positions in metres with y up (what the format asks for), every corner with
/// the direction it is lit from.
///
/// # Complexity
/// O(t * d) for t triangles and d faces around a vertex.
pub fn glb(solid: &Solid) -> Vec<u8> {
    let scale = if solid.units == "mm" { 0.001 } else { 1.0 };
    let (mut bin, mut views, mut accessors) = (Vec::<u8>::new(), Vec::new(), Vec::new());
    let (mut meshes, mut nodes, mut materials) = (Vec::new(), Vec::new(), Vec::new());
    for group in &solid.groups {
        let corners: Vec<(Point, Point)> =
            group.shells.iter().flat_map(Shell::lit).flatten().collect();
        if corners.is_empty() {
            continue;
        }
        let upright = |[x, y, z]: Point, k: f64| [(x * k) as f32, (z * k) as f32, (-y * k) as f32];
        let places: Vec<[f32; 3]> = corners.iter().map(|&(p, _)| upright(p, scale)).collect();
        let lights: Vec<[f32; 3]> = corners.iter().map(|&(_, n)| upright(n, 1.0)).collect();
        let (mut low, mut high) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
        for p in &places {
            for ((l, h), v) in low.iter_mut().zip(&mut high).zip(p) {
                *l = l.min(*v);
                *h = h.max(*v);
            }
        }
        for (list, range) in [(&places, Some((low, high))), (&lights, None)] {
            let start = bin.len();
            bin.extend(list.iter().flatten().flat_map(|v| v.to_le_bytes()));
            let mut accessor = json!({"bufferView": views.len(), "componentType": 5126,
                "count": list.len(), "type": "VEC3"});
            if let (Some((low, high)), Some(map)) = (range, accessor.as_object_mut()) {
                map.insert("min".to_owned(), json!(low));
                map.insert("max".to_owned(), json!(high));
            }
            views.push(json!({"buffer": 0, "byteOffset": start, "byteLength": bin.len() - start, "target": 34962}));
            accessors.push(accessor);
        }
        let level = |key: &str, usual: f64| {
            group
                .material
                .get(key)
                .and_then(Value::as_f64)
                .unwrap_or(usual)
        };
        let [r, g, b] = point(group.material.get("color"));
        let glow = level("glow", 0.0).clamp(0.0, 1.0);
        let name = group
            .material
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("material");
        materials.push(json!({"name": name,
            "pbrMetallicRoughness": {"baseColorFactor": [r, g, b, 1.0],
                "metallicFactor": level("metal", 0.0), "roughnessFactor": level("rough", 0.6)},
            "emissiveFactor": [r * glow, g * glow, b * glow]}));
        nodes.push(json!({"name": name, "mesh": meshes.len()}));
        meshes.push(
            json!({"name": name, "primitives": [{"mode": 4, "material": materials.len() - 1,
            "attributes": {"POSITION": accessors.len() - 2, "NORMAL": accessors.len() - 1}}]}),
        );
    }
    let mut document = json!({"asset": {"version": "2.0", "generator": "sanggar"},
        "scene": 0, "scenes": [{"nodes": (0..nodes.len()).collect::<Vec<_>>()}], "nodes": nodes});
    if let (false, Some(map)) = (bin.is_empty(), document.as_object_mut()) {
        map.insert("meshes".to_owned(), json!(meshes));
        map.insert("materials".to_owned(), json!(materials));
        map.insert("accessors".to_owned(), json!(accessors));
        map.insert("bufferViews".to_owned(), json!(views));
        map.insert("buffers".to_owned(), json!([{"byteLength": bin.len()}]));
    }
    let mut text = document.to_string().into_bytes();
    text.resize(text.len().div_ceil(4) * 4, b' ');
    bin.resize(bin.len().div_ceil(4) * 4, 0);
    let chunk = |kind: &[u8; 4], body: &[u8]| -> Vec<u8> {
        let mut out = (body.len() as u32).to_le_bytes().to_vec();
        out.extend(kind);
        out.extend(body);
        out
    };
    let mut body = chunk(b"JSON", &text);
    if !bin.is_empty() {
        body.extend(chunk(b"BIN\0", &bin));
    }
    let mut file = b"glTF".to_vec();
    file.extend(2u32.to_le_bytes());
    file.extend((12 + body.len() as u32).to_le_bytes());
    file.extend(body);
    file
}

/// The piece as a binary STL, in the recipe's own unit with z up: what a printer or a
/// jeweller's program reads. It has no colours, and every shell is written as it is: shells
/// that overlap are not yet joined into one body.
///
/// # Complexity
/// O(t) for t triangles.
pub fn stl(solid: &Solid) -> Vec<u8> {
    let faces: Vec<[Point; 3]> = solid
        .groups
        .iter()
        .flat_map(|g| &g.shells)
        .flat_map(|s| s.triangles.iter().map(|&t| s.face(t)))
        .collect();
    let mut file = vec![0u8; 80];
    file.extend((faces.len() as u32).to_le_bytes());
    for [a, b, c] in faces {
        let normal = unit(cross(sub(b, a), sub(c, a)));
        for p in [normal, a, b, c] {
            file.extend(p.iter().flat_map(|&v| (v as f32).to_le_bytes()));
        }
        file.extend([0u8, 0]);
    }
    file
}

/// Every file a piece is handed over as, by name: the recipe as cleaned, what was measured
/// of it, the glTF binary with its materials and the STL in the recipe's unit. The recipe's
/// parameters are settled first, `set` taking the place of what it says (see
/// [`crate::formula::resolved`]); the recipe that is written has them as plain numbers. The
/// recipe is refused when a formula cannot be worked out or no part of it can be built (the
/// error names the parts left out).
///
/// # Complexity
/// O(v * c * log p + t * d) for v values in the recipe, formulas of c characters, p
/// parameters, t triangles and d faces around a vertex.
pub fn files(raw: &Value, set: &[(String, f64)]) -> Result<Vec<(&'static str, Vec<u8>)>, String> {
    let settled = crate::formula::resolved(raw, set)?;
    let mut clean = crate::recipe::clean_piece(&settled)?;
    if let (Some(fields), Some(params)) = (clean.as_object_mut(), settled.get("params")) {
        fields.insert("params".to_owned(), params.clone());
    }
    let built = build(&clean);
    if built.groups.iter().all(|g| g.shells.is_empty()) {
        return Err(format!(
            "no part of the recipe could be built; left out: {}",
            built.left_out.join(", ")
        ));
    }
    let pretty = |value: &Value| {
        serde_json::to_vec_pretty(value).map_err(|e| format!("the piece cannot be written: {e}"))
    };
    Ok(vec![
        ("recipe.json", pretty(&clean)?),
        ("measured.json", pretty(&measured(&built))?),
        ("piece.glb", glb(&built)),
        ("piece.stl", stl(&built)),
    ])
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::f64::consts::PI;

    use super::*;
    use crate::recipe::clean_piece;

    /// A recipe in millimetres of the given parts, all of one material unless they say so.
    ///
    /// # Complexity
    /// O(v) for the v vertices built.
    fn piece(parts: Value) -> Solid {
        let raw = json!({"object": "test", "units": "mm",
            "materials": [{"name": "gold", "color": [0.9, 0.7, 0.3], "metal": 1.0, "rough": 0.2},
                {"name": "stone", "color": [1.0, 1.0, 1.0]}],
            "parts": parts});
        build(&clean_piece(&raw).unwrap_or_default())
    }

    /// Every shell of the first material.
    ///
    /// # Complexity
    /// O(v) for the v vertices copied.
    fn shells(solid: &Solid) -> Vec<Shell> {
        solid
            .groups
            .first()
            .map(|g| g.shells.clone())
            .unwrap_or_default()
    }

    /// Whether every edge of the shell is walked once each way: a surface without a hole.
    ///
    /// # Complexity
    /// O(t) expected for t triangles: a hash map of their edges.
    fn closed(shell: &Shell) -> bool {
        let mut edges: HashMap<(usize, usize), i32> = HashMap::new();
        for &[a, b, c] in &shell.triangles {
            for (from, to) in [(a, b), (b, c), (c, a)] {
                *edges.entry((from, to)).or_default() += 1;
            }
        }
        !edges.is_empty()
            && edges
                .iter()
                .all(|(&(from, to), &n)| n == 1 && edges.get(&(to, from)) == Some(&1))
    }

    /// A part of `shape` and `size` at the origin, with whatever `more` adds or replaces.
    ///
    /// # Complexity
    /// O(1).
    fn part(shape: &str, size: [f64; 3], more: Value) -> Value {
        let mut part =
            json!({"id": shape, "shape": shape, "size": size, "at": [0, 0, 0], "material": "gold"});
        if let (Some(part), Some(more)) = (part.as_object_mut(), more.as_object()) {
            part.extend(more.clone());
        }
        part
    }

    #[test]
    fn a_box_is_built_at_its_size_and_stands_where_the_recipe_puts_it() {
        let solid = piece(json!([part(
            "box",
            [2.0, 3.0, 4.0],
            json!({"at": [0, 0, 2]})
        )]));
        let facts = measured(&solid);
        assert_eq!(facts["units"], "mm");
        assert_eq!(facts["size"], json!([2.0, 3.0, 4.0]));
        assert_eq!(facts["lowest"], 0.0);
        assert_eq!(
            (&facts["parts"], &facts["triangles"]),
            (&json!(1), &json!(12))
        );
        assert_eq!(facts["volume_of_parts"]["gold"], 24.0);
        assert!(shells(&solid)[0].flat);
    }

    #[test]
    fn every_shape_is_a_closed_surface_that_faces_outward_and_holds_what_it_should() {
        let tube = json!({"profile": {"kind": "round", "width": 1.0, "height": 1.0}});
        let with = |more: Value| {
            let mut all = tube.clone();
            if let (Some(all), Some(more)) = (all.as_object_mut(), more.as_object()) {
                all.extend(more.clone());
            }
            all
        };
        let r = 0.5_f64;
        let cases = [
            (
                "cylinder",
                part("cylinder", [2.0, 2.0, 5.0], json!({})),
                PI * 5.0,
                0.02,
            ),
            (
                "cylinder on x",
                part("cylinder", [5.0, 2.0, 2.0], json!({"axis": "x"})),
                PI * 5.0,
                0.02,
            ),
            ("cone", part("cone", [2.0, 2.0, 3.0], json!({})), PI, 0.02),
            (
                "sphere",
                part("sphere", [2.0, 2.0, 2.0], json!({})),
                4.0 / 3.0 * PI,
                0.05,
            ),
            // A ring of 10 across and 1 thick: its middle circle has a radius of 4.5.
            (
                "torus",
                part("torus", [10.0, 10.0, 1.0], json!({})),
                2.0 * PI * PI * 4.5 * r * r,
                0.06,
            ),
            (
                "straight sweep",
                part(
                    "sweep",
                    [1.0; 3],
                    with(json!({"path": [[0, 0, 0], [0, 0, 6]]})),
                ),
                PI * r * r * 6.0,
                0.06,
            ),
            (
                "bent sweep",
                part(
                    "sweep",
                    [1.0; 3],
                    with(
                        json!({"smooth": true, "path": [[0, 0, 0], [0, 0, 3], [2, 0, 5], [2, 3, 5]]}),
                    ),
                ),
                0.0,
                0.0,
            ),
            (
                "band",
                part(
                    "sweep",
                    [1.0; 3],
                    json!({"axis": "y", "coords": "polar", "closed": true,
                "profile": {"kind": "rect", "width": 2.0, "height": 1.0},
                "path": [[0, 9.0, 0], [120, 9.0, 0], [240, 9.0, 0]]}),
                ),
                2.0 * PI * 9.0 * 2.0,
                0.01,
            ),
            ("gem", part("gem", [5.6, 8.0, 3.4], json!({})), 0.0, 0.0),
        ];
        for (name, part, volume, slack) in cases {
            let solid = piece(json!([part]));
            let shell = shells(&solid).into_iter().next().unwrap_or_default();
            assert!(
                closed(&shell),
                "{name} has a hole or a face the wrong way round"
            );
            let got = shell.volume();
            assert!(got > 0.0, "{name} is inside out: {got}");
            if volume > 0.0 {
                assert!(
                    (got - volume).abs() <= volume * slack,
                    "{name} holds {got}, not about {volume}"
                );
            }
        }
    }

    #[test]
    fn a_band_swept_about_y_is_as_wide_as_its_radius_and_its_profile_say() {
        let band = part(
            "sweep",
            [1.0; 3],
            json!({"at": [0, 0, 9.75], "axis": "y", "coords": "polar", "closed": true,
            "profile": {"kind": "dome", "width": 2.2, "height": 1.5},
            "path": [[0, 9.0, 0], [120, 9.0, 0], [240, 9.0, 0]]}),
        );
        let facts = measured(&piece(json!([band])));
        // Radius 9 to the middle of a profile 1.5 high: 19.5 across, 2.2 along the finger.
        assert_eq!(facts["size"], json!([19.5, 2.2, 19.5]));
        assert_eq!(facts["lowest"], 0.0);
    }

    #[test]
    fn a_strand_runs_in_an_arc_from_its_first_polar_point_to_its_last() {
        let strand = part(
            "sweep",
            [1.0; 3],
            json!({"axis": "y", "coords": "polar",
            "profile": {"kind": "rect", "width": 0.1, "height": 0.1}, "path": [[0, 10.0, 0], [90, 10.0, 3.0]]}),
        );
        let shell = shells(&piece(json!([strand])))
            .into_iter()
            .next()
            .unwrap_or_default();
        let ends = (shell.positions.first(), shell.positions.last());
        let (start, end) = (
            ends.0.copied().unwrap_or_default(),
            ends.1.copied().unwrap_or_default(),
        );
        // The angle starts at +z and turns towards +x; the strand has moved 3 along y by its end.
        assert!(
            (start[2] - 10.0).abs() < 0.1 && start[0].abs() < 0.1,
            "{start:?}"
        );
        assert!(
            (end[0] - 10.0).abs() < 0.1 && end[2].abs() < 0.1 && (end[1] - 3.0).abs() < 0.1,
            "{end:?}"
        );
        assert!(closed(&shell));
    }

    #[test]
    fn a_part_is_repeated_mirrored_and_turned_about_the_piece() {
        let turned = part(
            "box",
            [1.0; 3],
            json!({"at": [5, 1, 0], "repeat": {"count": 2, "step": [0, 0, 0], "turn": [0, 0, 180]}}),
        );
        let facts = measured(&piece(json!([turned])));
        assert_eq!(facts["parts"], 2);
        assert_eq!(
            facts["size"],
            json!([11.0, 3.0, 1.0]),
            "the copy is half a turn away, at (-5, -1)"
        );
        let row = part(
            "box",
            [1.0; 3],
            json!({"at": [0, 4, 0], "mirror": "y", "repeat": {"count": 3, "step": [2, 0, 0]}}),
        );
        let solid = piece(json!([row]));
        assert_eq!(measured(&solid)["size"], json!([5.0, 9.0, 1.0]));
        assert_eq!(measured(&solid)["parts"], 6);
        let claw = part(
            "sweep",
            [1.0; 3],
            json!({"mirror": "x", "smooth": true,
            "profile": {"kind": "round", "width": 0.8, "height": 0.8}, "path": [[1, 0, 0], [2, 0, 2], [2, 1, 4]]}),
        );
        for shell in shells(&piece(json!([claw]))) {
            assert!(
                shell.volume() > 0.0 && closed(&shell),
                "a mirrored part still faces outward"
            );
        }
        let tilted = part("cylinder", [1.0, 1.0, 4.0], json!({"rot": [0, 90, 0]}));
        assert_eq!(
            measured(&piece(json!([tilted])))["size"],
            json!([4.0, 1.0, 1.0])
        );
    }

    #[test]
    fn a_cut_stone_fills_its_size_and_is_shaded_face_by_face() {
        let solid = piece(json!([part(
            "gem",
            [5.6, 8.0, 3.4],
            json!({"at": [0, 0, 1.7], "material": "stone"})
        )]));
        let facts = measured(&solid);
        assert_eq!(facts["size"], json!([5.6, 8.0, 3.4]));
        let shell = solid.groups[1].shells[0].clone();
        assert!(shell.flat && closed(&shell));
        let top = shell
            .positions
            .iter()
            .filter(|p| (p[2] - 3.4).abs() < 1e-9)
            .count();
        assert_eq!(
            top, 9,
            "the table is flat on top: eight corners and its middle"
        );
        let round = piece(json!([part("gem", [1.1, 1.1, 0.7], json!({}))]));
        assert!(
            closed(&shells(&round)[0]),
            "a round stone has one point underneath, not a keel"
        );
    }

    #[test]
    fn the_glb_is_in_metres_with_y_up_and_a_mesh_for_each_material() {
        let solid = piece(json!([
            part("box", [2.0, 3.0, 4.0], json!({"at": [0, 0, 2]})),
            part(
                "gem",
                [1.0, 1.0, 0.6],
                json!({"at": [0, 0, 5], "material": "stone"})
            )
        ]));
        let file = glb(&solid);
        assert_eq!(&file[..4], b"glTF");
        let word = |at: usize| {
            u32::from_le_bytes(file[at..at + 4].try_into().unwrap_or_default()) as usize
        };
        assert_eq!((word(4), word(8)), (2, file.len()));
        assert_eq!(&file[16..20], b"JSON");
        let text: Value = serde_json::from_slice(&file[20..20 + word(12)]).unwrap_or_default();
        assert_eq!(
            text["materials"][0]["pbrMetallicRoughness"]["metallicFactor"],
            1.0
        );
        assert_eq!(text["materials"][1]["name"], "stone");
        assert_eq!(text["meshes"].as_array().map(Vec::len), Some(2));
        let positions = &text["accessors"][0];
        assert_eq!(
            positions["count"], 36,
            "twelve faces, each with its own three corners"
        );
        let max: Vec<f64> = positions["max"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_f64)
            .collect();
        assert!(
            (max[0] - 0.001).abs() < 1e-7
                && (max[1] - 0.004).abs() < 1e-7
                && (max[2] - 0.0015).abs() < 1e-7,
            "2 x 3 x 4 mm standing on z is 4 mm tall on y in metres: {max:?}"
        );
        let bin = 20 + word(12);
        assert_eq!(&file[bin + 4..bin + 8], b"BIN\0");
        assert_eq!(
            word(bin),
            text["buffers"][0]["byteLength"]
                .as_u64()
                .unwrap_or(0)
                .div_ceil(4) as usize
                * 4
        );
        // A normal of the box: of length one and along an axis.
        let view = &text["bufferViews"][1];
        let start = bin + 8 + view["byteOffset"].as_u64().unwrap_or(0) as usize;
        let normal: Vec<f32> = (0..3)
            .map(|i| {
                f32::from_le_bytes(
                    file[start + i * 4..start + i * 4 + 4]
                        .try_into()
                        .unwrap_or_default(),
                )
            })
            .collect();
        assert!((normal.iter().map(|v| v * v).sum::<f32>() - 1.0).abs() < 1e-5);
        assert_eq!(
            normal.iter().filter(|v| v.abs() > 0.99).count(),
            1,
            "{normal:?}"
        );
        assert_eq!(
            &glb(&Solid::default())[..4],
            b"glTF",
            "an empty piece is still a file"
        );
    }

    #[test]
    fn the_stl_holds_every_triangle_in_the_units_of_the_recipe() {
        let solid = piece(json!([part(
            "box",
            [2.0, 3.0, 4.0],
            json!({"at": [0, 0, 2]})
        )]));
        let file = stl(&solid);
        assert_eq!(file.len(), 84 + 12 * 50);
        assert_eq!(
            u32::from_le_bytes(file[80..84].try_into().unwrap_or_default()),
            12
        );
        let number =
            |at: usize| f32::from_le_bytes(file[at..at + 4].try_into().unwrap_or_default());
        let heights: Vec<f32> = (0..12)
            .flat_map(|f| (0..3).map(move |c| 84 + f * 50 + 12 + c * 12 + 8))
            .map(number)
            .collect();
        assert!(
            heights.iter().all(|&z| z == 0.0 || z == 4.0),
            "millimetres, z up: {heights:?}"
        );
    }

    #[test]
    fn the_example_ring_is_built_whole_at_the_size_of_a_finger() {
        let ring: Value =
            serde_json::from_str(include_str!("../../../helpers/film/recipes/ring.json"))
                .unwrap_or_default();
        let settled = crate::formula::resolved(&ring, &[]).unwrap_or_default();
        let solid = build(&clean_piece(&settled).unwrap_or_default());
        let facts = measured(&solid);
        let size: Vec<f64> = facts["size"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_f64)
            .collect();
        // 16.5 mm inside and a band 1.5 mm thick: 19.5 across. The stone's table is 23.4 mm up.
        assert!(
            (size[0] - 19.5).abs() < 0.05
                && (size[1] - 9.57).abs() < 0.1
                && (size[2] - 23.45).abs() < 0.1,
            "{size:?}"
        );
        assert!(
            facts["lowest"].as_f64().unwrap_or(1.0).abs() < 0.01,
            "it stands on the ground"
        );
        assert_eq!(facts["parts"], 46, "31 parts, 15 of them on both shoulders");
        let gold = facts["volume_of_parts"]["rose_gold"]
            .as_f64()
            .unwrap_or(0.0);
        assert!(
            (200.0..320.0).contains(&gold),
            "about a quarter of a cubic centimetre of gold: {gold}"
        );
        for shell in solid.groups.iter().flat_map(|g| &g.shells) {
            assert!(closed(shell) && shell.volume() > 0.0);
        }
        assert_eq!(
            solid.groups[1].shells.len(),
            17,
            "the centre stone and sixteen small ones"
        );
    }

    #[test]
    fn a_piece_is_handed_over_as_its_recipe_its_measures_and_two_models() {
        let ring: Value =
            serde_json::from_str(include_str!("../../../helpers/film/recipes/ring.json"))
                .unwrap_or_default();
        let made = files(&ring, &[]).unwrap_or_default();
        let names: Vec<&str> = made.iter().map(|(name, _)| *name).collect();
        assert_eq!(
            names,
            ["recipe.json", "measured.json", "piece.glb", "piece.stl"]
        );
        let read = |i: usize| -> Value {
            made.get(i)
                .and_then(|(_, bytes)| serde_json::from_slice(bytes).ok())
                .unwrap_or_default()
        };
        assert_eq!(read(0)["units"], "mm", "the recipe as cleaned");
        assert_eq!(read(1)["parts"], 46);
        assert_eq!(made.get(2).map(|(_, b)| b.starts_with(b"glTF")), Some(true));
        assert_eq!(
            made.get(3).map(|(_, b)| b.len()),
            Some(84 + 50 * read(1)["triangles"].as_u64().unwrap_or(0) as usize)
        );
        let nothing = files(&json!({"object": "air", "units": "mm", "parts": []}), &[]);
        assert!(
            nothing.is_err(),
            "a recipe with nothing to build is refused"
        );
    }

    #[test]
    fn the_ring_follows_the_size_of_the_finger_it_is_set_to() {
        let ring: Value =
            serde_json::from_str(include_str!("../../../helpers/film/recipes/ring.json"))
                .unwrap_or_default();
        let mut gold_before = 0.0;
        for inner in [14.0, 16.5, 19.0, 22.0] {
            let set = [("inner_diameter".to_owned(), inner)];
            let made = files(&ring, &set).unwrap_or_default();
            let read = |i: usize| -> Value {
                made.get(i)
                    .and_then(|(_, bytes)| serde_json::from_slice(bytes).ok())
                    .unwrap_or_default()
            };
            let (recipe, facts) = (read(0), read(1));
            assert_eq!(recipe["params"]["inner_diameter"], inner);
            let size: Vec<f64> = facts["size"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_f64)
                .collect();
            // The band is 1.5 thick on both sides; the head rides up with the top of the band.
            assert!((size[0] - (inner + 3.0)).abs() < 0.05, "{inner}: {size:?}");
            assert!(
                (size[1] - 9.57).abs() < 0.1,
                "the head keeps its size: {size:?}"
            );
            assert!((size[2] - (inner + 6.955)).abs() < 0.1, "{inner}: {size:?}");
            let parts = facts["parts"].as_u64().unwrap_or(0);
            assert!(
                (40..=52).contains(&parts),
                "30 parts and the stones that fit: {parts}"
            );
            let gold = facts["volume_of_parts"]["rose_gold"]
                .as_f64()
                .unwrap_or(0.0);
            assert!(gold > gold_before, "a wider ring takes more gold: {gold}");
            gold_before = gold;
            for shell in build(&recipe).groups.iter().flat_map(|g| &g.shells) {
                assert!(closed(shell) && shell.volume() > 0.0);
            }
            // The inside of the band is the finger: nothing of the band comes nearer its axis.
            let band = build(&recipe).groups[0].shells[0].clone();
            let centre = inner / 2.0 + 1.5;
            let nearest = band
                .positions
                .iter()
                .map(|p| p[0].hypot(p[2] - centre))
                .fold(f64::INFINITY, f64::min);
            assert!((nearest - inner / 2.0).abs() < 0.02, "{inner}: {nearest}");
        }
        assert!(files(&ring, &[("finger".to_owned(), 17.0)]).is_err());
    }

    #[test]
    fn a_pendant_is_built_whole_and_follows_its_drop() {
        let pendant: Value =
            serde_json::from_str(include_str!("../../../helpers/film/recipes/pendant.json"))
                .unwrap_or_default();
        for drop in [14.0, 20.0] {
            let made = files(&pendant, &[("drop".to_owned(), drop)]).unwrap_or_default();
            let facts: Value = made
                .get(1)
                .and_then(|(_, b)| serde_json::from_slice(b).ok())
                .unwrap_or_default();
            assert_eq!(facts["parts"], 7);
            let wide = facts["size"][0].as_f64().unwrap_or(0.0);
            assert!((wide - (drop + 1.0)).abs() < 0.05, "{drop}: {wide}");
            assert!(facts["lowest"].as_f64().unwrap_or(1.0).abs() < 0.01);
        }
    }

    #[test]
    fn a_part_swept_with_a_free_outline_is_closed_and_one_that_crosses_itself_is_named() {
        let bracket = part(
            "sweep",
            [1.0; 3],
            json!({"path": [[0, 0, 0], [0, 0, 2]],
            "profile": {"kind": "points", "points": [[0, 0], [4, 0], [4, 1], [1, 1], [1, 3], [0, 3]]}}),
        );
        let tie = part(
            "sweep",
            [1.0; 3],
            json!({"id": "tie", "path": [[0, 0, 0], [0, 0, 2]],
            "profile": {"kind": "points", "points": [[0, 0], [2, 2], [2, 0], [0, 2]]}}),
        );
        let solid = piece(json!([bracket, tie]));
        let shell = shells(&solid).into_iter().next().unwrap_or_default();
        assert!(closed(&shell) && shell.flat);
        assert!((shell.volume() - 12.0).abs() < 1e-6, "{}", shell.volume());
        assert_eq!(solid.left_out, ["tie"]);
        assert_eq!(measured(&solid)["left_out"], json!(["tie"]));
        assert_eq!(measured(&solid)["parts"], 1);
    }

    #[test]
    fn a_turned_shape_holds_what_its_outline_sweeps_out() {
        let turned = |more: Value| part("lathe", [1.0; 3], more);
        let cases = [
            (
                "rod",
                turned(json!({"outline": [[0, 0], [2, 0], [2, 5], [0, 5]]})),
                20.0 * PI,
            ),
            (
                "open ends are closed to the axis",
                turned(json!({"outline": [[2, 0], [2, 5]]})),
                20.0 * PI,
            ),
            (
                "cone",
                turned(json!({"outline": [[3, 0], [0, 4]]})),
                12.0 * PI,
            ),
            (
                "cup wall",
                turned(json!({"closed": true, "outline": [[2, 0], [3, 0], [3, 5], [2, 5]]})),
                25.0 * PI,
            ),
            (
                "wrong side of the axis",
                turned(json!({"outline": [[-1, 0], [2, 0], [2, 5], [-4, 5]]})),
                20.0 * PI,
            ),
            (
                "smooth",
                turned(json!({"smooth": true, "outline": [[0, 0], [2, 0], [2, 5], [0, 5]]})),
                0.0,
            ),
        ];
        for (name, part, volume) in cases {
            let shell = shells(&piece(json!([part])))
                .into_iter()
                .next()
                .unwrap_or_default();
            assert!(closed(&shell), "{name}");
            assert!(shell.volume() > 0.0, "{name} is inside out");
            if volume > 0.0 {
                let got = shell.volume();
                assert!((got - volume).abs() <= volume * 0.01, "{name}: {got}");
            }
        }
        let lying = turned(json!({"axis": "x", "at": [0, 0, 3], "outline": [[3, 0], [3, 10]]}));
        let facts = measured(&piece(json!([lying])));
        assert_eq!(facts["size"], json!([10.0, 6.0, 6.0]));
        assert_eq!(facts["lowest"], 0.0);
    }

    #[test]
    fn a_swept_part_may_taper_from_one_end_to_the_other() {
        let leg = |taper: Value| {
            part(
                "sweep",
                [1.0; 3],
                json!({"path": [[0, 0, 0], [0, 0, 6]], "taper": taper,
                "profile": {"kind": "rect", "width": 2.0, "height": 2.0}}),
            )
        };
        let volume = |taper: Value| {
            shells(&piece(json!([leg(taper)])))
                .first()
                .map_or(0.0, Shell::volume)
        };
        // A frustum of a square: h / 3 * (a^2 + a * b + b^2).
        assert!((volume(json!([1.0, 0.5])) - 14.0).abs() < 1e-6);
        assert!((volume(json!([1.0, 1.0])) - 24.0).abs() < 1e-6);
        assert!((volume(json!("thin")) - 24.0).abs() < 1e-6, "no taper");
        assert!(volume(json!([1.0, 0.0])) > 8.0, "held at 0.05, not a point");
        let solid = piece(json!([leg(json!([1.0, 0.5]))]));
        assert!(closed(&shells(&solid)[0]));
        let band = part(
            "sweep",
            [1.0; 3],
            json!({"axis": "y", "coords": "polar", "closed": true, "taper": [1.0, 0.2],
            "profile": {"kind": "rect", "width": 2.0, "height": 1.0},
            "path": [[0, 9.0, 0], [120, 9.0, 0], [240, 9.0, 0]]}),
        );
        let wide = measured(&piece(json!([band])));
        assert_eq!(
            wide["size"],
            json!([19.0, 2.0, 19.0]),
            "a closed sweep ignores the taper"
        );
    }

    /// A piece of the given groups and parts: a recipe in millimetres like [`piece`]'s.
    ///
    /// # Complexity
    /// O(v) for the v vertices built.
    fn piece_with(groups: Value, parts: Value) -> Solid {
        let raw = json!({"object": "test", "units": "mm", "groups": groups,
            "materials": [{"name": "gold", "color": [0.9, 0.7, 0.3], "metal": 1.0, "rough": 0.2}],
            "parts": parts});
        build(&clean_piece(&raw).unwrap_or_default())
    }

    #[test]
    fn a_group_places_and_repeats_its_parts_together() {
        let legs = json!([{"id": "legs", "at": [0, 0, 10],
            "repeat": {"count": 4, "step": [0, 0, 0], "turn": [0, 0, 90]}}]);
        let leg = part("box", [1.0; 3], json!({"at": [5, 0, 0], "group": "legs"}));
        let foot = part(
            "sphere",
            [1.0; 3],
            json!({"at": [5, 0, -1], "group": "legs"}),
        );
        let facts = measured(&piece_with(legs.clone(), json!([leg, foot])));
        assert_eq!(facts["parts"], 8);
        assert_eq!(facts["size"], json!([11.0, 11.0, 2.0]));
        assert_eq!(facts["lowest"], 8.5);
        let stray = part("box", [1.0; 3], json!({"at": [5, 0, 0], "group": "arms"}));
        let alone = measured(&piece_with(legs.clone(), json!([stray])));
        assert_eq!(
            alone["size"],
            json!([1.0, 1.0, 1.0]),
            "an unknown group is no group"
        );
        let side = part("box", [1.0; 3], json!({"at": [5, 0, 0], "group": "legs"}));
        let mirrored = json!([{"id": "legs", "mirror": "x"}]);
        let solid = piece_with(mirrored, json!([side]));
        assert_eq!(measured(&solid)["parts"], 2);
        for shell in shells(&solid) {
            assert!(
                shell.volume() > 0.0 && closed(&shell),
                "a mirrored group still faces outward"
            );
        }
    }

    #[test]
    fn a_piece_stops_at_two_thousand_shells_and_says_what_it_left_out() {
        let many = json!([{"id": "g", "repeat": {"count": 40, "step": [0, 3, 0]}}]);
        let rows: Vec<Value> = (0..3)
            .map(|i| {
                part(
                    "box",
                    [1.0; 3],
                    json!({"id": format!("row{i}"), "group": "g",
                    "at": [0, 0, f64::from(i) * 3.0], "repeat": {"count": 40, "step": [3, 0, 0]}}),
                )
            })
            .collect();
        let solid = piece_with(many, json!(rows));
        assert_eq!(measured(&solid)["parts"], MOST_SHELLS);
        assert_eq!(
            solid.left_out,
            ["row1", "row2"],
            "row0 made 1600; row1 was cut short"
        );
    }

    #[test]
    fn copies_are_set_along_a_path_and_stand_away_from_its_axis() {
        let studs = |along: Value| {
            part(
                "cone",
                [1.0, 1.0, 2.0],
                json!({"repeat": {"count": 1, "step": [0, 0, 0], "along": along}}),
            )
        };
        let arc = |more: Value| {
            let mut a =
                json!({"coords": "polar", "axis": "y", "path": [[0, 10.0, 0], [90, 10.0, 0]]});
            if let (Some(a), Some(m)) = (a.as_object_mut(), more.as_object()) {
                a.extend(m.clone());
            }
            a
        };
        // A quarter of a circle of radius 10 is 15.708 long.
        for (more, copies) in [
            (json!({"spacing": 2.0}), 8),
            (json!({"count": 5}), 5),
            (json!({"spacing": 100.0}), 1),
            (json!({"spacing": 0.05}), 200),
        ] {
            let solid = piece(json!([studs(arc(more.clone()))]));
            assert_eq!(shells(&solid).len(), copies, "{more}");
            for shell in shells(&solid) {
                let tip = shell
                    .positions
                    .iter()
                    .map(|p| p[0].hypot(p[2]))
                    .fold(0.0, f64::max);
                assert!(
                    (tip - 11.0).abs() < 0.01,
                    "the tip points away from the axis: {tip}"
                );
                assert!(closed(&shell) && shell.volume() > 0.0);
            }
        }
        let one = shells(&piece(json!([studs(arc(json!({"spacing": 100.0})))])));
        let sum = one[0]
            .positions
            .iter()
            .fold([0.0; 3], |a, p| [a[0] + p[0], a[1] + p[1], a[2] + p[2]]);
        assert!(
            (sum[0] - sum[2]).abs() < 1e-6,
            "the one copy is at 45 degrees"
        );
        let moved = part(
            "cone",
            [1.0, 1.0, 2.0],
            json!({"at": [0, 0, 5], "repeat": {"count": 1, "step": [0, 0, 0],
                "along": arc(json!({"count": 2}))}}),
        );
        assert_eq!(
            measured(&piece(json!([moved])))["lowest"],
            4.5,
            "the part's `at` moves every copy"
        );
    }

    /// The text of an example recipe, read as JSON.
    ///
    /// # Complexity
    /// O(n) for n bytes of the recipe.
    fn example(text: &str) -> Value {
        serde_json::from_str(text).unwrap_or_default()
    }

    /// An example built with its parameters set as given: what `files` measured of it.
    ///
    /// # Complexity
    /// O(t) for t triangles built.
    fn measured_with(recipe: &Value, set: &[(&str, f64)]) -> Value {
        let set: Vec<(String, f64)> = set.iter().map(|(n, v)| ((*n).to_owned(), *v)).collect();
        let made = files(recipe, &set).unwrap_or_default();
        made.get(1)
            .and_then(|(_, bytes)| serde_json::from_slice(bytes).ok())
            .unwrap_or_default()
    }

    #[test]
    fn every_example_recipe_is_built_whole_with_nothing_left_out() {
        for (name, text) in [
            (
                "ring",
                include_str!("../../../helpers/film/recipes/ring.json"),
            ),
            (
                "pendant",
                include_str!("../../../helpers/film/recipes/pendant.json"),
            ),
            (
                "goblet",
                include_str!("../../../helpers/film/recipes/goblet.json"),
            ),
            (
                "stool",
                include_str!("../../../helpers/film/recipes/stool.json"),
            ),
        ] {
            let settled = crate::formula::resolved(&example(text), &[]).unwrap_or_default();
            let solid = build(&clean_piece(&settled).unwrap_or_default());
            assert!(solid.left_out.is_empty(), "{name}: {:?}", solid.left_out);
            let all = solid.groups.iter().flat_map(|g| &g.shells);
            assert!(all.clone().count() > 3, "{name}");
            assert!(
                all.into_iter().all(|s| closed(s) && s.volume() > 0.0),
                "{name}"
            );
            let lowest = measured(&solid)["lowest"].as_f64().unwrap_or(1.0);
            assert!(lowest.abs() < 0.01, "{name} stands on the ground: {lowest}");
        }
    }

    #[test]
    fn the_goblet_and_the_stool_follow_their_parameters() {
        let goblet = example(include_str!("../../../helpers/film/recipes/goblet.json"));
        for (height, bowl) in [(120.0, 70.0), (150.0, 70.0), (120.0, 90.0)] {
            let facts = measured_with(&goblet, &[("height", height), ("bowl", bowl)]);
            let size = |i: usize| facts["size"][i].as_f64().unwrap_or(0.0);
            assert!((size(2) - height).abs() < 0.5, "{height}: {facts}");
            assert!((size(0) - bowl).abs() < 0.5, "{bowl}: {facts}");
            // The bowl is a wall 1.5 thick: far less than a solid cylinder of the same size.
            let solid_bowl = PI * (bowl / 2.0).powi(2) * (height * 0.6);
            let wall = facts["volume_of_parts"]["crystal"]
                .as_f64()
                .unwrap_or(f64::MAX);
            assert!(
                wall > 0.0 && wall < solid_bowl / 3.0,
                "{wall} against {solid_bowl}"
            );
            assert_eq!(
                facts["parts"], 14,
                "foot and stem, the bowl and twelve beads"
            );
        }
        let stool = example(include_str!("../../../helpers/film/recipes/stool.json"));
        let tall = measured_with(&stool, &[("height", 480.0)]);
        assert!(
            (tall["size"][2].as_f64().unwrap_or(0.0) - 480.0).abs() < 0.5,
            "{tall}"
        );
        let wide = measured_with(&stool, &[("seat", 400.0)]);
        assert!(
            (wide["size"][0].as_f64().unwrap_or(0.0) - 400.0).abs() < 1.0,
            "{wide}"
        );
        for facts in [&tall, &wide] {
            assert_eq!(
                facts["parts"], 10,
                "a seat, four legs, four braces and a ring"
            );
        }
    }

    #[test]
    fn a_wider_ring_takes_more_small_stones_and_none_touch() {
        let ring = example(include_str!("../../../helpers/film/recipes/ring.json"));
        let mut before = 0;
        for inner in [14.0, 16.5, 22.0] {
            let set = [("inner_diameter".to_owned(), inner)];
            let settled = crate::formula::resolved(&ring, &set).unwrap_or_default();
            let solid = build(&clean_piece(&settled).unwrap_or_default());
            let stones = solid
                .groups
                .get(1)
                .map(|g| g.shells.clone())
                .unwrap_or_default();
            assert!(
                stones.len() % 2 == 1,
                "the centre stone and the same on both shoulders"
            );
            assert!(stones.len() > before, "{inner}: {}", stones.len());
            before = stones.len();
            let each = (stones.len() - 1) / 2;
            let centres: Vec<Point> = stones
                .iter()
                .skip(1)
                .map(|s| {
                    let n = s.positions.len() as f64;
                    let sum = s.positions.iter().fold([0.0; 3], |a, p| add(a, *p));
                    scaled(sum, 1.0 / n)
                })
                .collect();
            for shoulder in centres.chunks(each) {
                for pair in shoulder.windows(2) {
                    let gap = dot(sub(pair[0], pair[1]), sub(pair[0], pair[1])).sqrt();
                    assert!(gap > 1.12, "{inner}: stones {gap} apart");
                }
            }
            if inner == 16.5 {
                assert_eq!(
                    stones.len(),
                    17,
                    "eight to a shoulder, as drawn by hand before"
                );
                let facts = measured(&solid);
                let size: Vec<f64> = facts["size"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_f64)
                    .collect();
                assert!(
                    (size[0] - 19.5).abs() < 0.05
                        && (size[1] - 9.571).abs() < 0.1
                        && (size[2] - 23.455).abs() < 0.1,
                    "{size:?}"
                );
            }
        }
    }

    /// The centre of a shell: the mean of its vertices.
    ///
    /// # Complexity
    /// O(v) for v vertices.
    fn centre(shell: &Shell) -> Point {
        let sum = shell.positions.iter().fold([0.0; 3], |a, p| add(a, *p));
        scaled(sum, 1.0 / shell.positions.len().max(1) as f64)
    }

    /// The smallest distance between the centres of any two of `shells`.
    ///
    /// # Complexity
    /// O(n^2 + v) for n shells of v vertices in all: every pair is compared, n is a few dozen
    /// here.
    fn nearest_pair(shells: &[Shell]) -> f64 {
        let centres: Vec<Point> = shells.iter().map(centre).collect();
        let mut least = f64::INFINITY;
        for (i, a) in centres.iter().enumerate() {
            for b in centres.iter().skip(i + 1) {
                least = least.min(dot(sub(*a, *b), sub(*a, *b)).sqrt());
            }
        }
        least
    }

    #[test]
    fn copies_round_a_closed_path_do_not_double_up_at_the_seam() {
        let ring = |more: Value| {
            let mut along = json!({"coords": "polar", "axis": "z", "closed": true,
                "path": [[0, 10.0, 0], [120, 10.0, 0], [240, 10.0, 0]]});
            if let (Some(a), Some(m)) = (along.as_object_mut(), more.as_object()) {
                a.extend(m.clone());
            }
            part(
                "sphere",
                [1.0; 3],
                json!({"repeat": {"count": 1, "step": [0, 0, 0], "along": along}}),
            )
        };
        let counted = shells(&piece(json!([ring(json!({"count": 12}))])));
        assert_eq!(counted.len(), 12);
        assert!(nearest_pair(&counted) > 5.0, "{}", nearest_pair(&counted));
        let spaced = shells(&piece(json!([ring(json!({"spacing": 7.0}))])));
        assert_eq!(spaced.len(), 8, "62.8 round, 7 apart: eight fit");
        assert!(nearest_pair(&spaced) > 7.0, "{}", nearest_pair(&spaced));
    }

    #[test]
    fn a_path_that_turns_a_right_angle_or_repeats_a_point_keeps_its_stations() {
        let square = json!([[0, 0, 0], [10, 0, 0], [10, 10, 0], [0, 10, 0]]);
        let at_corners = part(
            "box",
            [1.0; 3],
            json!({"repeat": {"count": 1, "step": [0, 0, 0],
                "along": {"closed": true, "path": square, "count": 4}}}),
        );
        for shell in shells(&piece(json!([at_corners]))) {
            assert!((shell.volume() - 1.0).abs() < 1e-9, "{}", shell.volume());
        }
        let frame = part(
            "sweep",
            [1.0; 3],
            json!({"closed": true, "path": square, "profile": {"kind": "rect", "width": 1.0, "height": 1.0}}),
        );
        let volume = shells(&piece(json!([frame])))
            .first()
            .map_or(0.0, Shell::volume);
        // A corner is not mitred: the section at it is square to the bisector, so the frame
        // is thinner there (here 40 * cos 45 degrees) but whole, not collapsed.
        assert!(
            (20.0..45.0).contains(&volume),
            "a square frame of 40 round: {volume}"
        );
        let twice = part(
            "sweep",
            [1.0; 3],
            json!({"path": [[0, 0, 0], [0, 0, 0], [10, 0, 0]], "profile": {"kind": "rect", "width": 1.0, "height": 1.0}}),
        );
        let volume = shells(&piece(json!([twice])))
            .first()
            .map_or(0.0, Shell::volume);
        assert!(
            (volume - 10.0).abs() < 1e-6,
            "a doubled first point: {volume}"
        );
        let dot_only = part(
            "sweep",
            [1.0; 3],
            json!({"id": "dot", "path": [[1, 1, 1], [1, 1, 1]]}),
        );
        assert_eq!(
            piece(json!([dot_only])).left_out,
            ["dot"],
            "a sweep of no length is named"
        );
    }

    #[test]
    fn a_smooth_turned_shape_stays_in_one_piece_and_inside_its_outline() {
        let vase = part(
            "lathe",
            [1.0; 3],
            json!({"smooth": true, "outline": [[0, 0], [35, 0], [35, 3], [3, 8], [3, 50], [35, 90]]}),
        );
        let solid = piece(json!([vase]));
        let shell = shells(&solid).into_iter().next().unwrap_or_default();
        assert!(closed(&shell) && shell.volume() > 0.0);
        for p in shell.positions.iter().filter(|p| p[0].hypot(p[1]) < 1e-6) {
            assert!(
                p[2].abs() < 1e-6 || (p[2] - 90.0).abs() < 1e-6,
                "a pole in the stem: {p:?}"
            );
        }
        let size = measured(&solid)["size"].clone();
        assert!(
            (size[0].as_f64().unwrap_or(0.0) - 70.0).abs() < 0.5,
            "{size}"
        );
        assert!(
            (size[2].as_f64().unwrap_or(0.0) - 90.0).abs() < 0.5,
            "{size}"
        );
    }

    #[test]
    fn an_outline_that_repeats_a_point_is_still_built() {
        let bar = |points: Value| {
            part(
                "sweep",
                [1.0; 3],
                json!({"path": [[0, 0, 0], [0, 0, 2]], "profile": {"kind": "points", "points": points}}),
            )
        };
        let closing = piece(json!([bar(json!([
            [0, 0],
            [4, 0],
            [4, 3],
            [0, 3],
            [0, 0]
        ]))]));
        let twice = piece(json!([bar(json!([
            [0, 0],
            [4, 0],
            [4, 0],
            [4, 3],
            [0, 3]
        ]))]));
        for solid in [closing, twice] {
            assert!(solid.left_out.is_empty(), "{:?}", solid.left_out);
            let volume = shells(&solid).first().map_or(0.0, Shell::volume);
            assert!((volume - 24.0).abs() < 1e-6, "{volume}");
        }
    }

    #[test]
    fn a_piece_with_nothing_built_is_refused_and_says_what_was_left_out() {
        let tie = json!({"object": "tie", "units": "mm", "materials": [{"name": "m", "color": [1, 1, 1]}],
            "parts": [{"id": "tie", "shape": "sweep", "size": [1, 1, 1], "at": [0, 0, 0], "path": [[0, 0, 0], [0, 0, 2]],
                "profile": {"kind": "points", "points": [[0, 0], [2, 2], [2, 0], [0, 2]]}}]});
        let refused = files(&tie, &[]);
        assert!(
            refused.is_err_and(|e| e.contains("tie")),
            "an empty piece is not a result"
        );
    }
}
