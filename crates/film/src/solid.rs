//! The solid a piece's recipe describes, built in Rust: every part becomes a closed shell of
//! triangles at its true size, placed, repeated, mirrored and turned as the recipe says
//! (see [`crate::recipe::clean_piece`], whose output this reads). From the shells come the
//! files a piece is handed over as (a glTF binary with its materials, an STL to print) and
//! what is measured of it. Nothing here reads or writes a file: the caller keeps the bytes.

use serde_json::{Value, json};

/// A place or a direction: x, y, z.
type Point = [f64; 3];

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
}

impl Shell {
    /// What the shell encloses. Not measured yet.
    ///
    /// # Complexity
    /// O(1).
    pub fn volume(&self) -> f64 {
        0.0
    }
}

/// The piece a cleaned recipe describes. Not built yet.
///
/// # Complexity
/// O(1).
pub fn build(_recipe: &Value) -> Solid {
    Solid::default()
}

/// What can be measured of a piece. Not measured yet.
///
/// # Complexity
/// O(1).
pub fn measured(_solid: &Solid) -> Value {
    json!({})
}

/// The piece as a glTF binary. Not written yet.
///
/// # Complexity
/// O(1).
pub fn glb(_solid: &Solid) -> Vec<u8> {
    Vec::new()
}

/// The piece as a binary STL. Not written yet.
///
/// # Complexity
/// O(1).
pub fn stl(_solid: &Solid) -> Vec<u8> {
    Vec::new()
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
        let solid = build(&clean_piece(&ring).unwrap_or_default());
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
}
