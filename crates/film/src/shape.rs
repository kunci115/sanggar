//! The shape of a ready-made model, read from its file.
//!
//! A model from a pack or from Sketchfab is fitted to the size its thing is said to have, and
//! the film is planned from that size: where the thing stands, how far the camera is. But a
//! model has its own proportions. A house that is as tall as it is long, fitted to the length
//! of a row of shops, stood 25 m tall in the film and filled the frame with one wall. So the
//! box of the model is read from the file itself (glTF keeps the smallest and largest corner
//! of every mesh), and the size the film plans with is the size the model really has.

use serde_json::Value;
use std::path::Path;

/// A placement in space without its last row: three rows of (x, y, z, moved by).
type Rows = [[f64; 4]; 3];

/// The placement that changes nothing.
const SAME: Rows = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
];

/// The most nodes of one model that are walked: a file that names a node as its own
/// grandchild would be walked forever.
const MOST_NODES: usize = 200_000;

/// How much taller than it is said to be a thing fitted by its length may stand before it is
/// fitted by its height instead. The toy cars of the packs are a quarter taller than real
/// ones and are left as they are; a house fitted to the length of a street is not.
const TALLER: f64 = 1.5;

/// `outer` after `inner`: what `inner` places is placed again by `outer`.
///
/// # Complexity
/// O(1).
fn after(outer: &Rows, inner: &Rows) -> Rows {
    let [i0, i1, i2] = *inner;
    outer.map(|[x, y, z, moved]| {
        [
            x * i0[0] + y * i1[0] + z * i2[0],
            x * i0[1] + y * i1[1] + z * i2[1],
            x * i0[2] + y * i1[2] + z * i2[2],
            x * i0[3] + y * i1[3] + z * i2[3] + moved,
        ]
    })
}

/// The numbers of a list in a glTF file.
///
/// # Complexity
/// O(n).
fn numbers(list: Option<&Value>) -> Vec<f64> {
    list.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_f64)
        .collect()
}

/// How a node places what hangs under it: its `matrix` (sixteen numbers, a column at a time),
/// else its `translation`, `rotation` (a quaternion x, y, z, w) and `scale`, each left out
/// when it changes nothing.
///
/// # Complexity
/// O(1).
fn placed(node: &Value) -> Rows {
    if let [a, b, c, _, d, e, f, _, g, h, i, _, x, y, z, _] = numbers(node.get("matrix")).as_slice()
    {
        return [[*a, *d, *g, *x], [*b, *e, *h, *y], [*c, *f, *i, *z]];
    }
    let three = |key: &str, same: f64| match numbers(node.get(key)).as_slice() {
        [x, y, z] => [*x, *y, *z],
        _ => [same; 3],
    };
    let ([tx, ty, tz], [sx, sy, sz]) = (three("translation", 0.0), three("scale", 1.0));
    let (x, y, z, w) = match numbers(node.get("rotation")).as_slice() {
        [x, y, z, w] => (*x, *y, *z, *w),
        _ => (0.0, 0.0, 0.0, 1.0),
    };
    [
        [
            (1.0 - 2.0 * (y * y + z * z)) * sx,
            2.0 * (x * y - z * w) * sy,
            2.0 * (x * z + y * w) * sz,
            tx,
        ],
        [
            2.0 * (x * y + z * w) * sx,
            (1.0 - 2.0 * (x * x + z * z)) * sy,
            2.0 * (y * z - x * w) * sz,
            ty,
        ],
        [
            2.0 * (x * z - y * w) * sx,
            2.0 * (y * z + x * w) * sy,
            (1.0 - 2.0 * (x * x + y * y)) * sz,
            tz,
        ],
    ]
}

/// The eight corners of the box of every part of mesh `mesh`, as the file keeps them (the
/// `min` and `max` of the positions of each part).
///
/// # Complexity
/// O(p) for p parts of the mesh.
fn corners(gltf: &Value, mesh: u64) -> Vec<[f64; 3]> {
    let part_box = |part: &Value| {
        let positions = part.pointer("/attributes/POSITION")?.as_u64()?;
        let kept = gltf
            .get("accessors")?
            .get(usize::try_from(positions).ok()?)?;
        match (
            numbers(kept.get("min")).as_slice(),
            numbers(kept.get("max")).as_slice(),
        ) {
            ([a, b, c], [d, e, f]) => Some(([*a, *b, *c], [*d, *e, *f])),
            _ => None,
        }
    };
    usize::try_from(mesh)
        .ok()
        .and_then(|i| gltf.get("meshes")?.get(i)?.get("primitives")?.as_array())
        .into_iter()
        .flatten()
        .filter_map(part_box)
        .flat_map(|(low, high)| {
            let pick = move |high_x: bool, high_y: bool, high_z: bool| {
                [
                    if high_x { high[0] } else { low[0] },
                    if high_y { high[1] } else { low[1] },
                    if high_z { high[2] } else { low[2] },
                ]
            };
            (0..8_u8).map(move |n| pick(n & 1 == 1, n & 2 == 2, n & 4 == 4))
        })
        .collect()
}

/// How far the model of a glTF file reaches, as it stands in the film: across (x), in depth
/// (y) and up (z), in the units of the file. glTF has y up; the film has z up. `None` when the
/// file has no scene or no mesh with a box.
///
/// # Complexity
/// O(n + p) for n nodes and p mesh parts.
pub fn extents_of(gltf: &Value) -> Option<[f64; 3]> {
    let first = gltf.get("scene").and_then(Value::as_u64).unwrap_or(0);
    let roots = gltf
        .get("scenes")?
        .get(usize::try_from(first).ok()?)?
        .get("nodes")?
        .as_array()?;
    let nodes = gltf.get("nodes")?.as_array()?;
    let mut waiting: Vec<(u64, Rows)> = roots
        .iter()
        .filter_map(Value::as_u64)
        .map(|root| (root, SAME))
        .collect();
    let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    let mut walked = 0_usize;
    while let Some((index, above)) = waiting.pop() {
        walked += 1;
        if walked > MOST_NODES {
            return None;
        }
        let Some(node) = usize::try_from(index).ok().and_then(|i| nodes.get(i)) else {
            continue;
        };
        let here = after(&above, &placed(node));
        if let Some(mesh) = node.get("mesh").and_then(Value::as_u64) {
            for [x, y, z] in corners(gltf, mesh) {
                let at = here.map(|[a, b, c, moved]| a * x + b * y + c * z + moved);
                low = [low[0].min(at[0]), low[1].min(at[1]), low[2].min(at[2])];
                high = [high[0].max(at[0]), high[1].max(at[1]), high[2].max(at[2])];
            }
        }
        let children = node.get("children").and_then(Value::as_array);
        waiting.extend(
            children
                .into_iter()
                .flatten()
                .filter_map(Value::as_u64)
                .map(|child| (child, here)),
        );
    }
    let reach = [high[0] - low[0], high[2] - low[2], high[1] - low[1]];
    reach.iter().all(|r| r.is_finite()).then_some(reach)
}

/// The description of a model file: a `.gltf` file is it, a `.glb` file carries it as its
/// first part, after a header of twenty bytes that gives its length.
///
/// # Complexity
/// O(b) for b bytes of the file.
fn described(file: &Path) -> Option<Value> {
    let bytes = std::fs::read(file).ok()?;
    if bytes.get(..4) != Some(b"glTF".as_slice()) {
        return serde_json::from_slice(&bytes).ok();
    }
    let length = bytes
        .get(12..16)
        .and_then(|four| <[u8; 4]>::try_from(four).ok())?;
    let length = usize::try_from(u32::from_le_bytes(length)).ok()?;
    serde_json::from_slice(bytes.get(20..20_usize.checked_add(length)?)?).ok()
}

/// How far the model in `file` reaches ([`extents_of`]). `None` when the file cannot be read
/// as glTF.
///
/// # Complexity
/// O(b + n + p) for b bytes, n nodes and p mesh parts.
pub fn extents(file: &Path) -> Option<[f64; 3]> {
    extents_of(&described(file)?)
}

/// The size a model really has in the film, in metres, as (long, wide, tall): `shape` is how
/// far it reaches in its own units ([`extents`]) and `stated` the size its thing is said to
/// have. It is fitted as the film builds it: a tall thing (a lamp) by its height, anything
/// else by its longer side on the ground, unless it would then stand much taller than it is
/// said to be: then by its height too. `stated` itself comes back when either has no size.
///
/// # Complexity
/// O(1).
pub fn fitted(stated: [f64; 3], shape: [f64; 3]) -> [f64; 3] {
    let (length, height) = (stated[0].max(stated[1]), stated[2]);
    let (long, wide, tall) = (shape[0].max(shape[1]), shape[0].min(shape[1]), shape[2]);
    if !(length > 0.0 && height > 0.0 && long > 0.0 && tall > 0.0) {
        return stated;
    }
    let by_height = height / tall;
    let by_length = length / long;
    let fit = if height >= length || tall * by_length > height * TALLER {
        by_height
    } else {
        by_length
    };
    [long * fit, wide * fit, tall * fit].map(|metres| (metres * 1000.0).round() / 1000.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A model of one mesh: a box from (-1, 0, -2) to (1, 3, 2), so 2 across, 3 up and 4 deep
    /// as glTF counts (y up).
    fn boxed(nodes: Value) -> Value {
        json!({
            "scenes": [{"nodes": [0]}],
            "nodes": nodes,
            "meshes": [{"primitives": [{"attributes": {"POSITION": 0}}]}],
            "accessors": [{"min": [-1.0, 0.0, -2.0], "max": [1.0, 3.0, 2.0]}]
        })
    }

    fn near(got: Option<[f64; 3]>, want: [f64; 3]) -> bool {
        got.is_some_and(|g| g.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-9))
    }

    #[test]
    fn the_box_of_a_model_is_read_with_the_way_its_parts_are_placed() {
        // As it is: 2 across, 4 deep, 3 up in the film (z up).
        let plain = extents_of(&boxed(json!([{"mesh": 0}])));
        assert!(near(plain, [2.0, 4.0, 3.0]), "{plain:?}");
        // Sketchfab hangs every model under a node that lays it on its back (its z becomes
        // the file's y), and under that often one that scales it.
        let turned = extents_of(&boxed(json!([
            {"children": [1], "matrix": [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0,
                                         0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0]},
            {"children": [2], "scale": [10.0, 10.0, 10.0]},
            {"mesh": 0, "translation": [5.0, 0.0, 0.0]}
        ])));
        assert!(near(turned, [20.0, 30.0, 40.0]), "{turned:?}");
        // A quarter turn about the upright axis swaps across and deep.
        let half = std::f64::consts::FRAC_1_SQRT_2;
        let spun = extents_of(&boxed(
            json!([{"mesh": 0, "rotation": [0.0, half, 0.0, half]}]),
        ));
        assert!(near(spun, [4.0, 2.0, 3.0]), "{spun:?}");
        // Two parts side by side reach as far as both together.
        let mut two = boxed(json!([{"children": [1, 2]}, {"mesh": 0},
            {"mesh": 0, "translation": [10.0, 0.0, 0.0]}]));
        assert!(near(extents_of(&two), [12.0, 4.0, 3.0]));
        // A file that has no box for its mesh, or a node that is its own child, has no size.
        two["accessors"] = json!([{}]);
        assert_eq!(extents_of(&two), None);
        assert_eq!(
            extents_of(&boxed(json!([{"mesh": 0, "children": [0]}]))),
            None
        );
        assert_eq!(extents_of(&json!({"nodes": []})), None);
    }

    #[test]
    fn a_model_file_is_read_as_text_or_from_its_packed_form() {
        let dir = std::env::temp_dir().join(format!("sanggar-shape-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let text = boxed(json!([{"mesh": 0}])).to_string();
        let plain = dir.join("scene.gltf");
        let _ = std::fs::write(&plain, &text);
        assert!(near(extents(&plain), [2.0, 4.0, 3.0]));
        // Packed: "glTF", a version, the whole length, then the length and kind of the first
        // part and the part itself.
        let length = u32::try_from(text.len()).unwrap_or(0);
        let mut packed = b"glTF".to_vec();
        packed.extend(2_u32.to_le_bytes());
        packed.extend((20 + length).to_le_bytes());
        packed.extend(length.to_le_bytes());
        packed.extend(b"JSON");
        packed.extend(text.as_bytes());
        let glb = dir.join("model.glb");
        let _ = std::fs::write(&glb, &packed);
        assert!(near(extents(&glb), [2.0, 4.0, 3.0]));
        // A packed file cut short, and a file that is not there, have no size.
        let _ = std::fs::write(&glb, packed.get(..30).unwrap_or(&[]));
        assert_eq!(extents(&glb), None);
        assert_eq!(extents(&dir.join("missing.glb")), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_model_keeps_its_own_proportions_inside_the_size_it_is_said_to_have() {
        // A toy car of a pack, said to be 4.5 m long and 1.5 m tall: fitted by its length,
        // and a quarter taller than said, as it always was.
        assert_eq!(
            fitted([4.5, 1.75, 1.5], [1.5, 3.1, 1.3]),
            [4.5, 2.177, 1.887]
        );
        // A lamp is fitted by its height: its arm reaches as far as the model's does.
        assert_eq!(
            fitted([1.5, 0.3, 7.0], [0.05, 0.225, 0.675]),
            [2.333, 0.519, 7.0]
        );
        // A house as tall as it is long, said to be a row of shops 30 m long and 9 m tall:
        // fitted by its height, 10.7 m long and not 30 m long and 25 m tall.
        assert_eq!(
            fitted([30.0, 12.0, 9.0], [1.459, 1.496, 1.262]),
            [10.669, 10.405, 9.0]
        );
        // A thing with no size keeps what it was said to have.
        assert_eq!(fitted([4.0, 2.0, 0.0], [1.0, 1.0, 1.0]), [4.0, 2.0, 0.0]);
        assert_eq!(fitted([4.0, 2.0, 1.0], [0.0, 0.0, 1.0]), [4.0, 2.0, 1.0]);
    }
}
