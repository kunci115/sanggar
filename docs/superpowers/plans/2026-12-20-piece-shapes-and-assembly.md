# Piece Shapes and Assembly Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let a piece's recipe describe things other than the one ring: free outlines, turned shapes, tapering bars, groups of parts, and copies set along a path, proven by three new example recipes.

**Architecture:** Everything stays in `crates/film`: `recipe.rs` cleans what a recipe may say, `solid.rs` turns parts into closed shells, and two new pure modules hold the geometry that is not about shells (`outline.rs` for 2D outlines, `along.rs` for paths and their stations). Rust makes every shape; Blender still only draws. A film object's recipe (`clean_recipe`, `SHAPES`, `RECIPE_SKILL`) does not change.

**Tech Stack:** Rust (workspace lints: no `unsafe`, `unwrap`, `expect`, `panic!`, `[]` indexing outside tests), `serde_json` with `preserve_order`. No new dependency.

**Spec:** `docs/PLAN-pieces.md` (items 4, 7 and 8 of "What is not there yet"), and the gap list agreed on 2026-12-20: free profile, turned shape, section that changes along a path, groups, repeat along a path, copy counts from formulas.

**Not in this plan** (each gets its own plan, in this order):
1. *One body*: boolean union and cut (holes, seats, a printable STL). Needs a decision on a crate or our own code first.
2. *The model writes the recipe*: `film piece "<what>" --ref picture`, with `params`, review rounds, and checks computed from the mesh (floating or piercing parts).
3. *Finish*: text and engraving, rounded edges, clear materials, more gem cuts, a jeweller's light.

## Global Constraints

- Test first: the failing test is its own commit `test(red): ...`; it must compile (add stubs) and at least one test must fail. Then `feat(film): ...` makes it pass.
- Every function, private and in tests, has `/// # Complexity` followed by `O(...)` and what `n` is, counting library calls (a `BTreeMap` lookup is O(log n)).
- Anything O(n^2) or worse states its reason in the doc comment.
- No `unwrap`, `expect`, `panic!`, `todo!`, `[]` indexing outside tests; return `Option`/`Result`. Use `.get()`.
- Conventional commits, subject at most 72 characters. Never `--no-verify`. Do not push.
- Before cargo: `. scripts/env.sh`. Test command: `cargo test -p sanggar-film --locked <filter>`. A commit runs fmt, clippy `-D warnings`, the complexity check and tests, and takes a few minutes.
- A recipe is repaired, not refused: an unknown value falls back to a usual one; only a recipe with no buildable part is an error. A part that cannot be built is left out **and named** (Task 2).
- Recipe numbers: millimetres for a piece with `"units": "mm"` (sizes 0.05 to 500), degrees for angles, z up.
- Every new recipe field is added to `piece_schema()` and explained in `PIECE_SKILL` in the task that adds it; the test `the_model_is_told_every_shape_a_piece_may_have_and_the_film_only_its_own` gets the new word.
- Existing tests in `recipe.rs`, `solid.rs`, `formula.rs` keep passing unchanged unless a task says otherwise; the ring still measures 19.5 x 9.571 x 23.455 mm at `inner_diameter` 16.5.

## Review Focus

1. An outline that crosses itself, or has fewer than 3 points: the part is left out and its id is in `measured.json` under `left_out`; no broken shell, no panic. (Task 2)
2. Copies multiplying (a part repeated 40 times in a group repeated 40 times, mirrored twice): the piece stops at 2000 shells and names what was left out, instead of eating memory. (Task 5)
3. A spacing along a path that is longer than the path, or nearly zero: one copy at the middle, or at most 200 copies. (Task 6)
4. A copy count that comes from a formula as 7.6, -3 or 1e9: rounded to the nearest whole number and held to 1..=40. (Task 1)
5. A turned shape whose outline goes to the wrong side of its axis (negative radius): the radius is held at 0, the shell stays closed and faces outward. (Task 3)

## File Structure

| File | Responsibility |
| --- | --- |
| `crates/film/src/recipe.rs` (modify) | What a piece's recipe may say: new shape `lathe`, profile kind `points`, `taper`, `groups`, `repeat.along`; schema and skill text |
| `crates/film/src/outline.rs` (create) | 2D outlines: signed area, triangulation of a simple polygon |
| `crates/film/src/along.rs` (create) | A path's stations (moved out of `solid.rs`) and points at equal distances along them |
| `crates/film/src/solid.rs` (modify) | Shells: caps from `outline`, `lathe`, taper, group placement, copies along a path, `left_out` |
| `crates/film/src/formula.rs` (modify) | Functions `floor` and `round` |
| `helpers/film/recipes/{pendant,goblet,stool}.json` (create), `ring.json` (modify) | Example recipes, each built whole by a test |
| `docs/PLAN-pieces.md`, `README.md` (modify) | What is there now |

---

### Task 1: A pendant from today's shapes, and whole numbers from formulas

Proves the format is not ring-only before anything is added, and fixes the one known hole: `clean_part` reads `repeat.count` with `as_u64`, so a count worked out by a formula (always an `f64`) silently becomes 1.

**Files:**
- Create: `helpers/film/recipes/pendant.json`
- Modify: `crates/film/src/recipe.rs` (`clean_part`, the `count` lines ~388), `crates/film/src/formula.rs` (`FUNCTIONS`, `Reader::factor`)
- Test: in `recipe.rs`, `formula.rs`, `solid.rs` test modules

**Interfaces:**
- Produces: formulas may call `floor(x)` and `round(x)`; `repeat.count` accepts any finite number.

- [ ] **Step 1: Write `pendant.json`** with today's shapes only: `"units": "mm"`, `"params": {"drop": 14.0, "stone": 6.0}`, materials `gold` (metal 1.0) and `stone`; parts: a `frame` (closed polar sweep about `y`, dome profile 1.2 x 1.0, radius `"=drop / 2"`), a `centre` gem of size `["=stone", "=stone", "=stone * 0.6"]` turned to face +y, four `claw` spheres, a `bail` torus on top with its hole along x, standing on z = 0. Follow `ring.json` for the fields every part has.

- [ ] **Step 2: Write the tests**

```rust
// solid.rs
#[test]
fn a_pendant_is_built_whole_and_follows_its_drop() {
    let pendant: Value = serde_json::from_str(include_str!("../../../helpers/film/recipes/pendant.json")).unwrap_or_default();
    for (drop, parts) in [(14.0, 7), (20.0, 7)] {
        let made = files(&pendant, &[("drop".to_owned(), drop)]).unwrap_or_default();
        let facts: Value = made.get(1).and_then(|(_, b)| serde_json::from_slice(b).ok()).unwrap_or_default();
        assert_eq!(facts["parts"], parts);
        assert!((facts["size"][0].as_f64().unwrap_or(0.0) - (drop + 1.0)).abs() < 0.05, "frame radius drop/2, profile 1.0 high");
        assert!(facts["lowest"].as_f64().unwrap_or(1.0).abs() < 0.01);
    }
}
// recipe.rs
#[test]
fn a_count_may_be_any_number_and_is_made_whole() {
    let part = |count: Value| json!({"object": "row", "units": "mm", "parts": [{"id": "p", "shape": "box",
        "size": [1, 1, 1], "at": [0, 0, 0], "repeat": {"count": count, "step": [2, 0, 0]}}]});
    for (given, kept) in [(json!(7.6), 8), (json!(3.0), 3), (json!(-3), 1), (json!(1e9), 40), (json!("many"), 1)] {
        assert_eq!(clean_piece(&part(given)).unwrap_or_default()["parts"][0]["repeat"]["count"], kept);
    }
}
// formula.rs, added to a_formula_is_worked_out_as_it_would_be_on_paper
is("floor(7.9)", 7.0); is("round(7.5)", 8.0); is("floor(15.708 / 2) + 1", 8.0);
```

- [ ] **Step 3: Run** `cargo test -p sanggar-film --locked -- pendant count formula`. Expected: the count and formula tests FAIL (`7.6` gives 1; `no function floor`); the pendant test passes or shows a real gap to note in `docs/PLAN-pieces.md`.
- [ ] **Step 4: Commit** `test(red): a pendant builds and counts come from formulas`
- [ ] **Step 5: Implement.** `count`: read `as_f64`, keep finite, `.round()`, clamp 1.0..=40.0, emit as integer (the film path too: `count: 500` still gives 40 in the existing test). Add `"floor"`, `"round"` to `FUNCTIONS` and to the `match` in `Reader::factor`.
- [ ] **Step 6: Run** the same command. Expected: PASS. Run `target/debug/sanggar film piece helpers/film/recipes/pendant.json <scratch>` and look at `front.png`.
- [ ] **Step 7: Commit** `feat(film): counts from formulas, floor and round, a pendant`

---

### Task 2: A free outline for a swept part

**Files:**
- Create: `crates/film/src/outline.rs`; add `pub mod outline;` to `crates/film/src/lib.rs`
- Modify: `recipe.rs` (`PROFILES`, `clean_profile`, `schema_of`, `PIECE_SKILL`), `solid.rs` (`Solid`, `outline`, `lofted`, `build`, `measured`)

**Interfaces:**
- Produces in `outline.rs`:
  - `pub fn area(points: &[[f64; 2]]) -> f64`: signed, positive when anticlockwise.
  - `pub fn triangulated(points: &[[f64; 2]]) -> Option<Vec<[usize; 3]>>`: `n - 2` triangles of indices into `points`, each anticlockwise when `points` is; `None` for fewer than 3 points, an area under 1e-9, or an outline that crosses itself. Ear clipping, O(n^2), reason: n is at most 64 and no dependency is added.
- Produces in `recipe.rs`: `PROFILES = ["rect", "round", "dome", "points"]`; a cleaned profile of kind `points` has `"points": [[x, y], ...]` (3 to `MOST_POINTS`, each held within `limits.reach`), fewer than 3 valid points falls back to `round`.
- Produces in `solid.rs`: `Solid` gains `pub left_out: Vec<String>` (ids of parts that could not be built); `measured` gains `"left_out"`; `lofted(rings, closed, flat, cap: &[[usize; 3]])` caps both ends with `cap` (reversed on the first end) instead of a fan.

- [ ] **Step 1: Write the tests**

```rust
// outline.rs
#[test]
fn an_outline_with_a_notch_is_cut_into_triangles_that_stay_inside() {
    let l = [[0.0, 0.0], [4.0, 0.0], [4.0, 1.0], [1.0, 1.0], [1.0, 3.0], [0.0, 3.0]];
    assert!((area(&l) - 6.0).abs() < 1e-12);
    let cut = triangulated(&l).unwrap_or_default();
    assert_eq!(cut.len(), 4);
    let each: Vec<f64> = cut.iter().map(|t| area(&[l[t[0]], l[t[1]], l[t[2]]])).collect();
    assert!(each.iter().all(|a| *a > 0.0), "a fan from the first corner would turn one over: {each:?}");
    assert!((each.iter().sum::<f64>() - 6.0).abs() < 1e-9);
    let mut clockwise = l; clockwise.reverse();
    assert!(area(&clockwise) < 0.0 && triangulated(&clockwise).is_some_and(|c| c.len() == 4));
}
#[test]
fn an_outline_that_cannot_be_a_surface_is_refused() {
    assert_eq!(triangulated(&[[0.0, 0.0], [2.0, 2.0], [2.0, 0.0], [0.0, 2.0]]), None, "a bow tie crosses itself");
    assert_eq!(triangulated(&[[0.0, 0.0], [1.0, 0.0]]), None);
    assert_eq!(triangulated(&[[0.0, 0.0], [1.0, 1.0], [2.0, 2.0]]), None, "no area");
}
// solid.rs
#[test]
fn a_part_swept_with_a_free_outline_is_closed_and_one_that_crosses_itself_is_named() {
    let bracket = part("sweep", [1.0; 3], json!({"path": [[0, 0, 0], [0, 0, 2]],
        "profile": {"kind": "points", "points": [[0, 0], [4, 0], [4, 1], [1, 1], [1, 3], [0, 3]]}}));
    let tie = part("sweep", [1.0; 3], json!({"id": "tie", "path": [[0, 0, 0], [0, 0, 2]],
        "profile": {"kind": "points", "points": [[0, 0], [2, 2], [2, 0], [0, 2]]}}));
    let solid = piece(json!([bracket, tie]));
    let shell = shells(&solid)[0].clone();
    assert!(closed(&shell) && shell.flat && (shell.volume() - 12.0).abs() < 1e-6);
    assert_eq!(solid.left_out, ["tie"]);
    assert_eq!(measured(&solid)["left_out"], json!(["tie"]));
    assert_eq!(measured(&solid)["parts"], 1);
}
```
Also extend the recipe test for swept parts: a `points` profile with 2 points becomes `round`; with 70 points keeps 64.

- [ ] **Step 2: Run** `cargo test -p sanggar-film --locked -- outline solid recipe`. Expected: FAIL.
- [ ] **Step 3: Commit** `test(red): a free outline for a swept part` (stubs: `area` 0.0, `triangulated` None, `left_out` field present and empty)
- [ ] **Step 4: Implement** `outline.rs`; `clean_profile`; in `solid.rs` make `outline()` return the points oriented anticlockwise plus its cap triangles (`rect`, `round`, `dome` are convex: their cap is the fan 0, k, k+1), have `sweep` return `None` when a `points` outline has no triangulation, and have `build` push the part's id to `left_out` whenever `shell_of` gives `None`.
- [ ] **Step 5: Run** the same command. Expected: PASS, every older shape test unchanged.
- [ ] **Step 6: Commit** `feat(film): swept parts take a free outline`

---

### Task 3: A turned shape (lathe)

**Files:**
- Modify: `recipe.rs` (`PIECE_SHAPES` to 8 with `"lathe"`, `shape_fields`, `schema_of`, `PIECE_SKILL`), `solid.rs` (`shell_of`, new `fn lathe(part: &Value) -> Option<Shell>`)

**Interfaces:**
- Produces: a cleaned `lathe` part has `"outline": [[radius, height], ...]` (2 to `MOST_POINTS` points; radius held to 0..=reach, height to ±reach), `"closed"` and `"smooth"` booleans. The outline is turned about the part's `axis` through `at`, heights measured from `at` (not centred); `size` is ignored. Open outline: each end is joined to the axis (a point there when its radius is 0, a flat disc otherwise). Closed outline: a ring with that section and no caps (a hollow cup is a closed outline of its wall). `smooth` runs a Catmull-Rom curve through the points. 48 steps round. Fewer than 2 valid points: the part is dropped by the cleaner.

- [ ] **Step 1: Write the tests** (in `solid.rs`, with the helpers there)

```rust
#[test]
fn a_turned_shape_holds_what_its_outline_sweeps_out() {
    let turned = |more: Value| part("lathe", [1.0; 3], more);
    let cases = [
        ("rod", turned(json!({"outline": [[0, 0], [2, 0], [2, 5], [0, 5]]})), 20.0 * PI),
        ("open ends are closed to the axis", turned(json!({"outline": [[2, 0], [2, 5]]})), 20.0 * PI),
        ("cone", turned(json!({"outline": [[3, 0], [0, 4]]})), 12.0 * PI),
        ("cup wall", turned(json!({"closed": true, "outline": [[2, 0], [3, 0], [3, 5], [2, 5]]})), 25.0 * PI),
        ("wrong side of the axis", turned(json!({"outline": [[-1, 0], [2, 0], [2, 5], [-4, 5]]})), 20.0 * PI),
    ];
    for (name, part, volume) in cases {
        let shell = shells(&piece(json!([part]))).into_iter().next().unwrap_or_default();
        assert!(closed(&shell), "{name}");
        assert!((shell.volume() - volume).abs() <= volume * 0.01, "{name}: {}", shell.volume());
    }
    let lying = turned(json!({"axis": "x", "at": [0, 0, 3], "outline": [[3, 0], [3, 10]]}));
    assert_eq!(measured(&piece(json!([lying])))["size"], json!([10.0, 6.0, 6.0]));
}
```
Recipe test: a `lathe` with one outline point is dropped; a film recipe (`clean_recipe`) drops every `lathe`.

- [ ] **Step 2: Run** `cargo test -p sanggar-film --locked -- turned recipe`. Expected: FAIL.
- [ ] **Step 3: Commit** `test(red): a turned shape from an outline`
- [ ] **Step 4: Implement.** Rings of 48 points per outline point, joined by `lofted`-style quads along the outline; a point on the axis is one vertex, not 48 (no zero-area faces at a pole). Orient with `Shell::outward`.
- [ ] **Step 5: Run** the same command. Expected: PASS.
- [ ] **Step 6: Commit** `feat(film): a turned shape for vases, knobs and cups`

---

### Task 4: A swept part that tapers

**Files:**
- Modify: `recipe.rs` (`shape_fields` for `sweep`, schema, skill), `solid.rs` (`sweep`)

**Interfaces:**
- Produces: a cleaned sweep has `"taper": [start, end]`, each held to 0.05..=20.0, `[1.0, 1.0]` when missing or not two numbers. The outline is scaled about the path by a factor that goes evenly, by distance along the path, from `start` at the first station to `end` at the last. A closed sweep ignores it.

- [ ] **Step 1: Write the test**

```rust
#[test]
fn a_swept_part_may_taper_from_one_end_to_the_other() {
    let leg = |taper: Value| part("sweep", [1.0; 3], json!({"path": [[0, 0, 0], [0, 0, 6]], "taper": taper,
        "profile": {"kind": "rect", "width": 2.0, "height": 2.0}}));
    let volume = |taper: Value| shells(&piece(json!([leg(taper)]))).first().map_or(0.0, Shell::volume);
    // A frustum of a square: h/3 * (a^2 + a*b + b^2).
    assert!((volume(json!([1.0, 0.5])) - 14.0).abs() < 1e-6);
    assert!((volume(json!([1.0, 1.0])) - 24.0).abs() < 1e-6);
    assert!((volume(json!("thin")) - 24.0).abs() < 1e-6, "not two numbers: no taper");
    assert!(volume(json!([1.0, 0.0])) > 8.0, "a point is held at 0.05, so the shell stays closed");
    let solid = piece(json!([leg(json!([1.0, 0.5]))]));
    assert!(closed(&shells(&solid)[0]));
}
```

- [ ] **Step 2: Run** `cargo test -p sanggar-film --locked -- taper`. Expected: FAIL. **Step 3: Commit** `test(red): a swept part that tapers`
- [ ] **Step 4: Implement** in `sweep`: cumulative distance over the stations gives each ring its factor. **Step 5: Run**, expected PASS. **Step 6: Commit** `feat(film): swept parts may taper`

---

### Task 5: Groups of parts

**Files:**
- Modify: `recipe.rs` (`clean`, `clean_part`, new `fn clean_group`, schema, skill, `pub const MOST_GROUPS: usize = 16`), `solid.rs` (`build`, `copies`, `pub const MOST_SHELLS: usize = 2000`)

**Interfaces:**
- Produces: a cleaned piece has top-level `"groups": [{"id", "at", "rot", "repeat": {"count", "step", "turn"}, "mirror"}]` (same limits as a part's fields, at most `MOST_GROUPS`, ids unique: a second group of the same id is dropped) and every part has `"group": "<id>"` or `""` (an unknown id becomes `""`). No group inside a group.
- Placement: a part's own copies are made as today, in the group's frame; then each is turned by the group's `rot`, moved to the group's `at + step * j`, mirrored across the group's `mirror`, and turned by the group's `turn * j` about the origin of the piece. A mirrored shell is turned outward again.
- `build` stops adding shells at `MOST_SHELLS`; the id of every part not fully placed goes to `left_out`.

- [ ] **Step 1: Write the tests**

```rust
// solid.rs: `piece_with(groups, parts)` is `piece` with a "groups" field
#[test]
fn a_group_places_and_repeats_its_parts_together() {
    let legs = json!([{"id": "legs", "at": [0, 0, 10], "repeat": {"count": 4, "step": [0, 0, 0], "turn": [0, 0, 90]}}]);
    let leg = part("box", [1.0; 3], json!({"at": [5, 0, 0], "group": "legs"}));
    let foot = part("sphere", [1.0; 3], json!({"at": [5, 0, -1], "group": "legs"}));
    let facts = measured(&piece_with(legs.clone(), json!([leg.clone(), foot])));
    assert_eq!(facts["parts"], 8);
    assert_eq!(facts["size"], json!([11.0, 11.0, 2.0]));
    assert_eq!(facts["lowest"], 8.5);
    let stray = part("box", [1.0; 3], json!({"at": [5, 0, 0], "group": "arms"}));
    assert_eq!(measured(&piece_with(legs, json!([stray])))["size"], json!([1.0, 1.0, 1.0]), "an unknown group is no group");
}
#[test]
fn a_piece_stops_at_two_thousand_shells_and_says_what_it_left_out() {
    let many = json!([{"id": "g", "repeat": {"count": 40, "step": [0, 3, 0]}}]);
    let rows: Vec<Value> = (0..3).map(|i| part("box", [1.0; 3], json!({"id": format!("row{i}"), "group": "g",
        "at": [0, 0, f64::from(i) * 3.0], "repeat": {"count": 40, "step": [3, 0, 0]}}))).collect();
    let solid = piece_with(many, json!(rows));
    assert_eq!(measured(&solid)["parts"], MOST_SHELLS);
    assert_eq!(solid.left_out, ["row1", "row2"], "row0 made 1600; row1 was cut short, row2 never started");
}
```
Recipe test: 20 groups keep 16; a duplicate id is dropped; a film recipe has no `groups` and no `group`.

- [ ] **Step 2: Run** `cargo test -p sanggar-film --locked -- group shells recipe`. Expected: FAIL. **Step 3: Commit** `test(red): groups of parts placed and repeated together`
- [ ] **Step 4: Implement.** Look groups up by id in a `BTreeMap` built once in `build` (O(log g) per part). **Step 5: Run**, expected PASS. **Step 6: Commit** `feat(film): groups of parts`

---

### Task 6: Copies set along a path

**Files:**
- Create: `crates/film/src/along.rs`; add `pub mod along;` to `lib.rs`
- Modify: `solid.rs` (move `polar_stations`, `straight_stations`, `rounded` and the station part of `sweep` into `along.rs`; `copies`; make `Point` `pub(crate)`), `recipe.rs` (`clean_part`, schema, skill, `pub const MOST_COPIES: usize = 200`)

**Interfaces:**
- Produces in `along.rs`:
  - `pub type Station = (Point, Point, Point);` where it stands, the direction across, the direction up (away from the axis of a polar path).
  - `pub fn stations(path: &[Point], polar: bool, axis: usize, closed: bool, smooth: bool) -> Vec<Station>`: what `sweep` uses today, unchanged in result.
  - `pub fn spaced(stations: &[Station], spacing: f64, count: usize) -> Vec<Station>`: with `spacing > 0`, `floor(length / spacing) + 1` stations that far apart, centred on the path (equal margins), at most `MOST_COPIES`, one at the middle when the path is shorter than the spacing; otherwise `count` stations from the first to the last, ends included (one: the middle). Positions and directions are interpolated between neighbouring stations.
- Produces in `recipe.rs`: a cleaned part's `repeat` may have `"along": {"coords", "axis", "closed", "smooth", "path", "spacing", "count"}` (path cleaned by `clean_path`, `spacing` 0 or within `limits.size`, `count` 1..=`MOST_COPIES`; dropped when the path has fewer than 2 points). When present, the part's `repeat.count`, `step` and `turn` are not used: symmetry comes from `mirror` or a group.
- Placement: each copy is the part about its own origin, turned by `rot`, then set on its station with local z along `up`, local x along the path and local y along `across`, then moved by the part's `at`.

- [ ] **Step 1: Write the tests** (in `solid.rs`)

```rust
#[test]
fn copies_are_set_along_a_path_and_stand_away_from_its_axis() {
    let studs = |along: Value| part("cone", [1.0, 1.0, 2.0], json!({"repeat": {"count": 1, "step": [0, 0, 0], "along": along}}));
    let arc = |more: Value| { let mut a = json!({"coords": "polar", "axis": "y", "path": [[0, 10.0, 0], [90, 10.0, 0]]});
        if let (Some(a), Some(m)) = (a.as_object_mut(), more.as_object()) { a.extend(m.clone()); } a };
    // A quarter of a circle of radius 10 is 15.708 long.
    for (more, copies) in [(json!({"spacing": 2.0}), 8), (json!({"count": 5}), 5), (json!({"spacing": 100.0}), 1), (json!({"spacing": 0.05}), 200)] {
        let solid = piece(json!([studs(arc(more.clone()))]));
        assert_eq!(shells(&solid).len(), copies, "{more}");
        for shell in shells(&solid) {
            let tip = shell.positions.iter().map(|p| p[0].hypot(p[2])).fold(0.0, f64::max);
            assert!((tip - 11.0).abs() < 0.01, "the tip of each cone points away from the axis: {tip}");
            assert!(closed(&shell) && shell.volume() > 0.0);
        }
    }
    let one = shells(&piece(json!([studs(arc(json!({"spacing": 100.0})))])));
    let middle = one[0].positions.iter().fold([0.0; 3], |a, p| [a[0] + p[0], a[1] + p[1], a[2] + p[2]]);
    assert!((middle[0] - middle[2]).abs() < 1e-6, "the one copy is at 45 degrees");
}
```
And in `along.rs`: `spaced` on a straight path of length 10 with spacing 4 gives 3 stations at 1, 5 and 9; with count 3 at 0, 5 and 10.

- [ ] **Step 2: Run** `cargo test -p sanggar-film --locked -- along copies_are_set solid`. Expected: the new tests FAIL, every older solid test passes (the move must not change a number). **Step 3: Commit** `test(red): copies set along a path`
- [ ] **Step 4: Implement.** **Step 5: Run**, expected PASS. **Step 6: Commit** `feat(film): copies of a part set along a path`

---

### Task 7: Three recipes that use it all, and the docs

**Files:**
- Create: `helpers/film/recipes/goblet.json`, `helpers/film/recipes/stool.json`
- Modify: `helpers/film/recipes/ring.json`, `docs/PLAN-pieces.md`, `README.md`
- Test: `solid.rs`

**Interfaces:**
- Consumes: everything above.

- [ ] **Step 1: Write the recipes.**
  - `goblet.json`: mm, `params` `height` 120 and `bowl` 70; one closed smooth `lathe` for the hollow bowl wall, one `lathe` for stem and foot, a ring of 12 small spheres on the stem by a group turned 30 degrees.
  - `stool.json`: mm, `params` `seat` 320 and `height` 450; a `lathe` seat, four tapered legs (`taper` [1.0, 0.6]) in a group of count 4 turned 90, one stretcher ring (torus), and a free-outline bracket under the seat in the same group.
  - `ring.json`: replace `pave_1`..`pave_8` with one `pave` gem whose `repeat.along` is a polar path on top of the pave strand (the strand's radii + 0.5) with `"spacing": "=pave_gap"` and a new parameter `pave_gap` 1.22; keep both shoulders with `repeat.turn`'s job moved to a group `shoulder` (count 2, turn [0, 0, 180]). Trim the path's first angle until 16.5 mm gives 8 stones a shoulder.

- [ ] **Step 2: Write the tests**

```rust
#[test]
fn every_example_recipe_is_built_whole_with_nothing_left_out() {
    for (name, text) in [("ring", include_str!("../../../helpers/film/recipes/ring.json")),
        ("pendant", include_str!("../../../helpers/film/recipes/pendant.json")),
        ("goblet", include_str!("../../../helpers/film/recipes/goblet.json")),
        ("stool", include_str!("../../../helpers/film/recipes/stool.json"))] {
        let raw: Value = serde_json::from_str(text).unwrap_or_default();
        let settled = crate::formula::resolved(&raw, &[]).unwrap_or_default();
        let solid = build(&clean_piece(&settled).unwrap_or_default());
        assert!(solid.left_out.is_empty(), "{name}: {:?}", solid.left_out);
        assert!(solid.groups.iter().flat_map(|g| &g.shells).all(|s| closed(s) && s.volume() > 0.0), "{name}");
        assert!(measured(&solid)["lowest"].as_f64().unwrap_or(1.0).abs() < 0.01, "{name} stands on the ground");
    }
}
#[test]
fn the_goblet_and_the_stool_follow_their_parameters() {
    // goblet: --set height=150 gives size z 150 (±0.5); the bowl wall is hollow: its volume is under a third of a solid bowl's.
    // stool: --set height=600 gives size z 600 (±0.5) and still 4 legs; --set seat=400 gives size x 400 (±1).
}
#[test]
fn a_wider_ring_takes_more_small_stones_and_none_touch() {
    // inner_diameter 16.5: 17 diamond shells and the size 19.5 x 9.571 x 23.455 as before (±0.05, ±0.1, ±0.1);
    // inner_diameter 22: more than 17; at every size neighbouring stone centres on a shoulder are at least 1.12 apart.
}
```
Write the two commented tests out with those exact numbers. Update `the_example_ring_is_built_whole_at_the_size_of_a_finger` only where it names 31 parts.

- [ ] **Step 3: Run** `cargo test -p sanggar-film --locked -- example goblet ring`. Expected: FAIL (files missing or ring unchanged). **Step 4: Commit** `test(red): four example pieces built whole`
- [ ] **Step 5: Make them pass**, then run `sanggar film piece` on each recipe and look at all three pictures of each; fix the recipe, not the test, when a part floats or pierces another.
- [ ] **Step 6: Update the docs**: in `docs/PLAN-pieces.md` move items 4, 7 (parameters) and the count note to "What is there", add the new fields to the placement paragraph, list the three follow-up plans; one line in `README.md` naming the example recipes.
- [ ] **Step 7: Commit** `feat(film): goblet, stool and a ring whose stones follow its size`
