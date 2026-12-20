# Pieces: small things at their true size

A *piece* is a thing made to be held, printed or cast: a ring, a pendant, a small product. A film object only
has to look right in a shot; a piece has to be the right size to a tenth of a millimetre and come out as a
model another program can open. Started 2026-12-20 on the branch `feat/precision-recipes`, from a ring that
was first built by a Python script outside this repository and is kept here as the example recipe.

The rule of the split: **Rust makes the shapes, Blender only draws them.** A film object's recipe is untouched
(five shapes, metres, built by `helpers/film/recipe_build.py`). A piece has its own cleaner and its own builder.

## What is there

| Part | Where | State |
| --- | --- | --- |
| Recipe of a piece: `units` mm or m, shapes box, cylinder, sphere, cone, torus, sweep, gem; `repeat.turn` | `recipe::clean_piece`, `PIECE_SHAPES`, `piece_schema`, `PIECE_SKILL` in `crates/film/src/recipe.rs` | done, tested |
| Builder: every part a closed shell of triangles; placed, repeated, mirrored, turned | `crates/film/src/solid.rs` (`build`) | done, tested (each shape closed, outward, volume against the formula) |
| Measures: size, lowest point, parts, triangles, volume of the parts of each material | `solid::measured` | done; **the volume counts overlaps twice** |
| Files: `recipe.json`, `measured.json`, `piece.glb` (metres, y up, materials, normals), `piece.stl` (recipe's unit, z up) | `solid::files`, `solid::glb`, `solid::stl` | done, tested |
| Parameters: `"params"` in the recipe, any number a formula of them (`"=r + 0.75"`; `+ - * /`, brackets, `sin`, `cos` of degrees, `sqrt`), worked out before cleaning | `crates/film/src/formula.rs` (`resolved`, `value`, `settings`) | done, tested; the ring hangs on `inner_diameter` and is built at 14, 16.5, 19 and 22 mm |
| Command: `sanggar film piece <recipe.json> <out> [--set name=number] [--no-pictures]` | `piece()` in `crates/cli/src/main.rs` | done; run by hand on the ring |
| Pictures from three sides of the glb | `helpers/film/recipe_build.py` given a `.glb` | done; plain daylight, not a jeweller's light |
| Example | `helpers/film/recipes/ring.json` (31 parts, 46 with both shoulders) | builds to 19.5 x 9.57 x 23.46 mm |

How a part is placed: built about its own origin, turned by `rot` (degrees, x then y then z), moved to
`at + step * i`, mirrored across `mirror`, then turned by `repeat.turn * i` about the origin of the piece.
A polar path is `[angle, radius, along]` about `axis`, added to `at`; about y the angle starts at +z and turns
towards +x. A sweep's profile is `rect`, `round` or `dome` (flat underneath, the section of a band).

## What is not there yet, in the order it is worth doing

1. **One body of metal.** The shells overlap and are not joined, so the STL is not yet fit to print or cast and
   the weight is only an upper bound. Needs a boolean union (a Rust crate for it, or our own) and then a check
   that the result is closed. The Python original used manifold3d and got 223 mm3 where the parts add up to 253.
2. **The model writes the recipe.** `PIECE_SKILL` and `piece_schema` exist but nothing calls them. Wire a
   `film piece "<what>" <out> --ref picture` that asks the model, builds, draws, and has the model review the
   pictures against the reference, as `film object` does in rounds (see `object()` in the CLI and the review in
   `recipe.rs`). Never run for a ring: how well a local model writes a 30-part recipe in millimetres is unknown.
3. **A light a jewel is seen in.** Dark ground, many small lamps, Cycles for the stone. The pictures now are
   for checking the shape only; a cut stone looks like white plastic in them.
4. **Parts along a path.** Sixteen small stones are eight hand-placed parts today; `repeat` should be able to
   set copies every so many millimetres along a polar or xyz path.
5. **Talking it over first.** A chat that turns "a ring like this, but rose gold and an oval stone" into the
   brief (sizes, counts, what was guessed) before any recipe is written.
6. **Beyond the CLI.** The API, the web page and MCP know nothing of pieces. A film could also use a
   Rust-built glb in place of a recipe built in Blender.
7. **More of the ring on parameters.** Only the finger's size moves today. The stone's size, the band's
   width and thickness and the number of small stones are still plain numbers; the head does not grow with
   the stone. The model is not yet told about `params` (`PIECE_SKILL`, `piece_schema` take numbers only).
8. Smaller: stones are not let into the metal (no seats), a torus is always round, a gem has one cut,
   text is not a shape of a piece.

## Checked, and how

- `cargo test -p sanggar-film`: the recipe and solid tests, including the example ring built whole.
- `sanggar film piece helpers/film/recipes/ring.json <out>`: measured 19.5 x 9.571 x 23.455 mm, 46 shells,
  34 378 triangles; the three pictures looked at by eye and show the ring with its stone, claws and shoulders.
- `--set inner_diameter=14` and `=22`: 17.0 x 9.571 x 20.955 and 25.0 x 9.571 x 28.955 mm; the front pictures
  looked at by eye, head and shoulders still sit on the band. The small stones keep their angles, so on a
  wide ring they stand a little further apart.
- A film recipe from before (a becak of 41 parts) still builds to the same size through the Blender builder.
- Not checked: the glb in a viewer other than Blender, the STL in a slicer.
