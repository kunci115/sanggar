---
name: scripted-film
description: Make a narrated explainer video (any topic) from SCRIPTED 3D in Blender, with no AI video model. Use when asked for a news-style or explainer video in the low-poly cartoon look (title bar on top, 3D picture, one-sentence subtitles, narrator voice). The topic changes; the workflow, file layout and checks stay the same.
---

# Scripted film: topic in, narrated 3D explainer out

Everything is code: a JSON **spec** names assets and builders, Blender renders frames, ffmpeg and Pillow add the title bar, subtitles and sound.
Nothing in a spec is executed; it can only name things registered in `helpers/film/kit.py`.

## Layout (all under `helpers/film/` in the Sanggar repo)

| File | Role |
| --- | --- |
| `kit.py` | Blender-side library: assets by name, `person()`, builders (`cutaway`, `tbm`, `cloverleaf`, `mall`, `viaduct`, `bus`, `station_canopy`, `tower_crane`, `route_map`, `label`), `outline()`, `camera()`, `move()`, `spin()` |
| `scenes.py` | Plain Python set-pieces that return prop lists: `people`, `skyline`, `street`, `tracks`, `train`, `palms`, `cam` |
| `render_spec.py` | `blender -b -P render_spec.py -- spec.json out_dir [shot ids] [--still] [--size WxH]` |
| `build_film.py` | narrate (TTS) -> resolve timing -> render -> overlay -> join -> loudness |
| `specs/<topic>.py` | Generator that writes `specs/<topic>.json` (one per film) |

Assets live OUTSIDE the repo in `$SANGGAR_ASSETS` (default `~/Documents/Projects_/sanggar-assets`): Kenney packs (CC0: train-kit, city-kit-commercial/roads/industrial, car-kit, nature-kit) and Quaternius (CC0: Universal Base Characters [Standard], Universal Animation Library [Standard]).
To list the asset names a spec may use: `find $SANGGAR_ASSETS/kenney -name '*.glb' | sed 's#.*/##;s#\.glb##' | sort -u` (the same names `kit.INDEX` holds).

## The workflow (same for every topic)

1. **Brief.** One sentence: topic, audience, length, language. Narration language = the audience's. Prompts and code stay English.
2. **Research with sources.** Separate what is built from what is only planned. Every unbuilt thing is said as "rencana"/"planned"; never state a plan as done. Keep a facts list with the source URL beside each fact. For incidents or people: neutral, brief, no casualty numbers or names.
3. **Script.** About 2.3 spoken words per second. One idea per shot, 12-16 words, one or two sentences. Five chapters of 8-12 shots suit 5 minutes. The last chapter says what is still uncertain.
4. **Shot list as a generator** `specs/<topic>.py`: each shot = narration + props (from `scenes.py` set-pieces and builders) + one camera move. Chapter title = three short lines shown on the top bar. Keep reusing 8-10 set-pieces with different seeds and cameras; that is what keeps a long film cheap.
5. **Stills first.** `render_spec.py ... --still --size 270x480` renders one frame per shot in about a second each. Tile them into a contact sheet and LOOK before any animation. Fix framing here, not later.
6. **Narrate.** `build_film.py spec.json out --stage narrate` (ElevenLabs TTS via `curl`, cached by text). Shot length = max(min_seconds, audio + 0.6 s). Sum the lengths: that is the real runtime.
7. **Render.** Frames only, resumable. Split shot ids over two Blender processes (about 0.45 s per frame at 540x960, 20 fps; 5 minutes is about 6000 frames).
8. **Assemble.** `--stage assemble`: title bar PNG, one subtitle piece at a time (at most 6 words, split at sentence ends, commas, then evenly), timed by character share, audio delayed 0.3 s, concat, `loudnorm=I=-14`.
9. **QA before saying done.** Watch it. Check: faces toward camera, no empty ground filling the frame, no label cut off, no spoken claim stronger than the source, runtime within 10% of target, audio not clipped. Report limits honestly (generic buildings, stiff faces, voice accent).

## The beat loop (universal pipeline)

For every topic, in this order. Nothing is rendered until the gate passes.

1. **Story**: write the script (facts with sources; unbuilt things always "rencana").
2. **Beats**: Rust `film::beats::split_beats` cuts it into beats of at most 6 words (the subtitle unit).
3. **Extract**: per beat, `film::objects::extract` lists the things, processes and amounts it names (vehicle, building, train, tunnel, crowd, year, map...). A word that names a concrete thing but is not in `crates/film/src/objects.rs` `REGISTRY` / `WATCH` is a gap.
4. **Make missing objects**: research the real thing first (write it in `reference/REFERENCES.md` with source), then add a builder to `kit.py`, wire it in `render_spec.BUILD`, add a registry entry. Never fall back to a raw stock asset (a car, a building) when the story names a specific Indonesian thing.
5. **Compose**: the spec places the objects for the beat(s) of a shot, with a camera that keeps them in view and moves.
6. **Test**: `cargo test -p sanggar-film` and `sanggar film check <spec.json> --fail` (no Blender needed) fails when a beat names something the shot does not contain, a builder is unwired, or a watch word has no registry entry. `render_spec.py --report` additionally checks the object is inside the camera frame.
7. **Look**: render stills, read each against its sentence; fix the beat; next beat.
8. Only then narrate, render, assemble, QA.

Maps use real geography: `crates/film/src/mapdata.rs` (real station coordinates + OpenStreetMap tiles; `sanggar film resolve` turns `basemap`+`stops` into points); never a drawn blob.

## Words must match pictures (the grounding check)

Every noun and process in a shot's narration has to be visible in that shot. Run it before rendering anything:

1. `python3 ground.py specs/<topic>.json` lists what the narration says but the spec does not contain (tunnel with no cutaway, "crowded" with 3 people, "digging" with no machine, a year with no label).
2. `python3 -b render_spec.py ... --report` (Blender) writes `visibility.json`: for the first, middle and last frame, which props are actually inside the camera frame. A prop that exists but is never in view counts as missing.
3. Fix the spec (add the object, move it into frame, add people) until both are quiet, then look at stills.
4. New topic = new words in `LEXICON` in ground.py (word pattern -> required builder/asset/people/label). Data, not code.

## People must have a purpose

- Standing people face what they wait for: `people(..., face_y=<rail y>)` or `person(face=(x, y))`. Never a random heading.
- Walkers use `Walk_Formal_Loop` (commuter look) and face where they walk (`rot=90` for +x).
- Hands only do something that makes sense: `Idle_Loop` (arms at sides) for waiting, `Fixing_Kneeling` for workers beside machinery, `Sitting_*` only with a seat. Avoid `Idle_Talking_Loop` for crowds (waving arms read as nonsense).
- The vehicle a crowd waits for must be in the frame, stopped in front of them, within 2-3 s.

## Draw real-world vehicles from their real look

Research the real thing first (operator, colours, number of doors, front shape), then build it in `kit.py`. `indo_train(kind)` has `krl` (KAI Commuter: stainless boxy body, flat black cab, red-orange and blue stripes, 4 doors), `mrt` (MRT Jakarta Ratangga: stainless, blue band, black sloped cab glass), `lrt` (LRT Jabodebek: white, red and black). Shapes are simplified and colours approximate; say so in the final report.

## Rules learned the hard way (Blender 5.3, macOS)

- **Facing:** a person at `rot=0` faces the camera when the camera looks along +y from -y. Walkers going +x use `rot=90`.
- **Camera lens:** sensor fit is horizontal, so portrait frames see a tall slice. A 1.3-unit-tall cutaway needs the camera about 2.3 units away, not 4.
- **Ground plane hides cutaways.** Use `"ground": false` and add `cutaway_deep` below.
- **Outline:** inverted hull = Solidify with positive thickness, flipped normals and a black material with `use_backface_culling=True`. Without culling everything turns black. Freestyle fails in background mode ("strokes set empty").
- **Animations (Blender 5 slotted actions):** after `animation_data.action = act` also set `action_slot = act.slots[0]`, or the rig stays in T-pose. Keyframe interpolation: set `preferences.edit.keyframe_new_interpolation_type` (LINEAR for walking, BEZIER for cameras); `action.fcurves` no longer exists.
- **Loading animation files** creates objects; delete only the ones that import created, never all objects. Reset caches in `fresh()` because `read_factory_settings` invalidates them.
- **Hair/clothes:** paid body packs are absent from the free tier, so clothes are colours by object-space height masks (shirt, pants, shoes) and hair meshes are re-pointed at the body's armature and parented to it with an identity parent inverse.
- **Python on this Mac has no SSL roots:** call HTTPS with `curl`, never `urllib`, and never turn verification off.
- **This ffmpeg has no `drawtext`:** draw text to PNG with Pillow and `overlay=enable='between(t,a,b)'`.
- `zsh` does not word-split `$var`; use arrays or write the loop in Python.
- Kenney asset scales differ per pack. Size things with `place(name, size=...)` (longest side in units) and keep a person at about 0.3 units.
- Downloads: kenney.nl answers 403 to `curl`; use the OpenGameArt mirrors. Quaternius free files are on itch.io (`/download_url` then `/file/<id>`). Ask the user before downloading and say name, source and size first.

## Extending the kit

Add a builder to `kit.py`, register it in `BUILD` in `render_spec.py`, add one shot using it to a spec, render a still, then add a line to this file. A new asset pack: unzip under `$SANGGAR_ASSETS/<vendor>/`; `INDEX` finds every `.glb` by file name. Keep licence files with the pack.

## Done means

`film.mp4` exists, you watched it, runtime and loudness were checked, every claim traces to a source in the facts list, and the final message says in plain words what is weak.

## Commands (Rust drives, Blender only draws)

```
sanggar film check    <spec.json> [--hard] [--fail]   every named thing is in its shot
sanggar film resolve  <spec.json> <out>               real maps + ElevenLabs narration (cached) -> <out>/resolved.json
sanggar film render   <out> [shot ids]                Blender draws frames (helpers/film/render_spec.py)
sanggar film assemble <out> [shot ids]                title bar, subtitles, voice, join, loudness -> <out>/film.mp4
```

## Seen, not only placed (visibility gate)

The check that a prop exists in the spec is not enough: a thing can sit behind a wall or half off the frame. So:

1. `render_spec.py --report` renders nothing; for the start, middle and end of each shot it asks, per prop, whether a part of it is inside the frame, **not occluded** (ray cast from the camera) and **framed** (a small thing must be at least half inside and 0.05% of the frame, a lead thing such as the tunnel machine, train, depo or crane 1%; things that fill more than 60% of the frame may run off it).
2. `sanggar film check <spec.json> --seen <out>/rep/visibility.json --fail` turns that into "props in view" and applies the same registry. A hard miss fails the film before any frame is rendered.
3. Fix by moving the camera or the prop, not by loosening the rule.

Labels (3D text) are fitted automatically: shrunk to 86% of the frame width, slid inside the margins and stacked when they overlap.

## Sound

- Voice: pick an Indonesian voice (ElevenLabs shared voices, `language=id`; "Arunika" = TV voice-over style). A default English voice sounds foreign.
- Beats never end on a phrase opener ("ke", "yang", "dan", "bisa"...): `beats.rs` moves the cut.
- Music: `sanggar film assemble` mixes a synthetic ambient bed (`music.rs`, no licence), ducked under the voice by sidechain compression, then two-pass loudnorm to -14 LUFS (`"music": false` in the spec turns the bed off).
- Pace: `min_seconds` 4.5, camera variety (five platform cameras: low, end-on, high wide, bird's-eye) so shots do not repeat.

## Local vs cloud: one prompt for both

- Each shot has one `brief` (English description of what the shot shows) and the film has `look_text` and `avoid`, all in the spec. Write the brief to match
  what the local scene really contains; the local gate (`film check --seen`) and the cloud both work from it.
- `helpers/film/cloud_clips.py <resolved.json> <out>` makes one ElevenLabs Veo clip per shot from `brief + look_text`, fits it to the shot's length
  and writes frames in the same layout as the Blender render, so `sanggar film assemble` puts the same narration, subtitles, title and loudness on both.
- Never write a prompt for the cloud alone. If a cloud prompt must change (for example a moderation refusal), change the spec brief, then redo BOTH the
  local render of that shot and the cloud clip. Each clip has a `.stamp` (hash of prompt, avoid and length); a stale stamp makes it be made again.
- Domain rules live in the scene builders, not in the prompt: motorbikes, bajaj and angkot are not placed on a toll deck (`NOT_ON_TOLL` in `scenes.py`,
  with a Rust test over the spec). A cloud clip is not checked by that gate; review it by eye.
- Looks: `"look": "anime"` in a spec turns on `kit.toon()` (cel shading) and code-drawn faces (`faces.py`); still experimental.
