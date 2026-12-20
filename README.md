# Sanggar

[![sanggar-core on crates.io](https://img.shields.io/crates/v/sanggar-core?label=sanggar-core)](https://crates.io/crates/sanggar-core)
[![CI](https://github.com/kunci115/sanggar/actions/workflows/ci.yml/badge.svg)](https://github.com/kunci115/sanggar/actions/workflows/ci.yml)
[![Licence: MIT](https://img.shields.io/badge/licence-MIT-blue.svg)](LICENSE)
[**Website with sample films**](https://kunci115.github.io/sanggar/)

### One sentence in, a finished vertical film out. Local by default, on a 16 GB Mac.

Type an idea, or paste your own scenes. Sanggar writes it, draws it, reads it aloud, adds captions,
**checks the finished film for faults**, and waits for you to watch it before anything is published.
No account and no fee per video. The cloud is a choice you make, not a requirement.

*Sanggar* is Indonesian for a studio or workshop where art is made.

> [!IMPORTANT]
> **macOS on Apple silicon only, for now.** Built and measured on one **Apple M5 with 16 GB**. Not
> tried on another machine or a clean macOS account. See [what a port needs](docs/HARDWARE.md#what-a-port-needs).

## Quick start

```sh
git clone https://github.com/kunci115/sanggar.git && cd sanggar
cargo build --release && brew install ffmpeg
target/release/sanggar serve --open
```

Open **Setup** in the page: it fetches the picture engine and shows what is missing.

## Use the parts as Rust libraries

The studio itself is a macOS program you build from this repository. Five of its small, I/O-light parts are
also on [crates.io](https://crates.io) at 0.1.0, so you can use them without the rest:

| Crate | What it holds |
| --- | --- |
| [`sanggar-core`](https://crates.io/crates/sanggar-core) | Domain logic: comics, stories, job queue, estimates. No I/O. |
| [`sanggar-ad`](https://crates.io/crates/sanggar-ad) | Product-ad shots, compositing and music. No I/O. |
| [`sanggar-models`](https://crates.io/crates/sanggar-models) | Model manifests and checked downloads (sha256). |
| [`sanggar-media`](https://crates.io/crates/sanggar-media) | Reading and writing PNG, WAV and file metadata. |
| [`sanggar-store`](https://crates.io/crates/sanggar-store) | SQLite persistence for the job queue and studio state. |

```sh
cargo add sanggar-core
```

These are **pre-1.0: the API can change between minor versions**. Needs Rust 1.88 or newer (a lower bound
from the language features used, not yet tested on 1.88 itself). The studio, the server and the film pipeline
are not published as crates; install the `sanggar` program from source as in Quick start.

## What it makes, and how good it is

Pick **Make a video**, type an idea, choose a style. The styles differ a lot in speed and quality, so
here they are side by side. The clips are real output from this repository, silent previews of the
first seconds. Every number was measured on the M5 on 12 December 2026.

| Style | Comic | Realistic, full body | Realistic, waist up |
| --- | --- | --- | --- |
| Preview | ![Comic written by the agent](docs/media/comic-agent.gif) | ![A woman on a bench, full body, small face](docs/media/real-full-480.gif) | ![The same scene framed from the waist up](docs/media/real-half-720.gif) |
| Made by | code draws flat vector scenes; no image model | Z-Image still, then Wan 2.2 5B (Q4) | the same, framed closer |
| Size | 720x1280, 30 fps | 480x832 | 704x1280 |
| Time | **28 to 48 s** (Claude as writer) for a 34 to 52 s film | **92 to 97 s** for a 2 s clip | **252 to 260 s** for a 2 s clip |
| Strong at | story, variety, captions, a clear voice | believable light, skin and room | the face and eyes stay sharp |
| Weak at | flat drawings, one art style | **eyes and hands drift** when the face is small | slow; only 2 s per clip |
| Watch | [with ElevenLabs voice](docs/media/comic-elevenlabs.mp4) | [more examples](docs/EXAMPLES.md) | [clip](docs/media/real-half-720.mp4) |

**How to read this honestly**

- The realistic clips are **one try each**, not an average. In the full-body clip the eyes looked
  half closed and unfocused. The waist-up framing, with an explicit eye sentence in the prompt, fixed
  that in this test. Sanggar now adds that sentence by itself when a person is in the prompt.
- Realistic video is **2 seconds a clip**, so a 30 second film is about fifteen clips and a long wait.
  It is draft quality next to cloud tools such as Veo 3.1, which this does not match.
- Comics are fast because no model draws them, so they are consistent but plainly illustrated.
  The painted **Story** look (anime, ink, realistic) takes about 3 minutes a scene.
- Details can be wrong: a stick of chewing gum came out as a pink candy.

## Local against ElevenLabs, one to one

The same ask went to both engines: one first picture (made locally, seed 42), the same words for the
motion, the same 9:16. Clips are silent previews. **One try each, so read it as an example, not a score.**

![Local A (plain words), local B (words rewritten by the local agent) and ElevenLabs Veo 3.1 Fast, from the same first picture](docs/media/compare-1to1-scooter.jpg)

[Local A](docs/media/scooter-local-wan.mp4) · [Local B, with the prompt director](docs/media/scooter-local-brief.mp4) · [ElevenLabs](docs/media/scooter-cloud-veo.mp4)

| | Local | ElevenLabs |
| --- | --- | --- |
| Engine | Wan 2.2 5B Q4 on this Mac | Veo 3.1 Fast, cloud |
| Length and size | 2 s, 704x1280 | 4 s, 720x1280 (first 2 s shown) |
| Time | 263 s, plus 121 s for the first picture | 58 s |
| Camera | drifted, though told to hold still | held still |
| The motion asked for (steam) | barely visible | clear |
| Leaves this Mac | nothing | the prompt and the picture |
| Cost | none | credits, Pro plan needed |

**Local B** adds the step ElevenLabs cannot switch off: the local agent rewrites the same words into a
short camera and motion brief (`crates/app/src/motionbrief.rs`) before Wan reads them. In this one try the
camera held still and the steam showed, as in the cloud clip, but a second car appeared and drove through
the street, which nobody asked for. The director helps with the camera; it does not stop Wan from inventing.

What the cloud pipeline does that ours does not, and so what to copy:

- **It rewrites your prompt first.** For Veo this cannot be switched off (the service refuses
  `enhance_prompt: false`). We now have that step locally (Local B above); it is not yet wired into the
  web page.
- **It takes a seed, a negative prompt, a first frame and 4 to 8 s.** We have the seed and the first
  frame; we have no negative prompt, and the local model makes at most 2 s.
- **It filters.** A first frame that shows a person was refused as "moderated" (nothing charged), so
  the one to one had to use a scooter. Text to video with a person worked.
- **Wan is not offered through its API**, so the cloud side is Veo, not the same model.

Both requests come from one description of the clip (`crates/app/src/clipspec.rs`), so the shapes match.
In the web page, Image & clip has an opt-in panel to make the same prompt at ElevenLabs.

## Stories are built from a world

For a story the writer first lists a **world**: the entities (a farmer, a rice field, the midday sun, a bird,
a scarecrow, a cigarette) and what they do to each other (the scarecrow scares the bird). The scenes are then
written from that list, the engine draws the things it knows (rice field, noon sky, scarecrow, cigarette in
the hand), and a story planned in one place and time stays there.

![Andi the farmer: scenes drawn from the world the writer listed](docs/media/story-world-model.jpg)

Honest limits: the engine ships 11 things and 7 places; the agent also added a locust plague nobody asked
for, and the bird sits at the top of the picture, small.

For a thing outside the built-in list the writer **draws it itself** as SVG (`objects`). Its drawing is never
trusted: `crates/core/src/comic/drawing.rs` reads it shape by shape, keeps only a short list of shapes and
attributes (no text, script, link, style or transform), and rejects the whole drawing on anything else.

![Pak Darto: the buffalo, the hoe and the hut were drawn by the writer](docs/media/story-drawn-objects.jpg)

The drawings are crude flat silhouettes, small, and a thing is only shown where the line names it, on shots
that have room for it (not on close-ups of a face).

People are no longer one template either: the writer gives each character an **age** (child, adult, elder) and a
**build** (slim, average, stout), which change the head, the width of the body, how tall they stand and the
marks on the face (rosy cheeks, forehead lines). Crowds mix children and builds too. There is a morning light.

![A grandmother, a stout father and a child: three different people, a morning kitchen story](docs/media/story-ages.jpg)

Still missing: poses (everyone stands or lifts one arm), and indoor places (the kitchen above is drawn as a village).

## Same prompt, local against ElevenLabs

Three prompts of words only (no first picture), the same seed and 9:16, one try each. Local is Wan 2.1 on this
Mac (2 s, 480x832); ElevenLabs is Veo 3.1 Fast (4 s, 720x1280; the first 2 s are shown).

![Woman in a raincoat, a fox in snow, waves on a beach: local Wan above, ElevenLabs Veo below](docs/media/compare-text-to-video.jpg)

| | Local (Wan 2.1) | ElevenLabs (Veo 3.1 Fast) |
| --- | --- | --- |
| Time for one clip | about 150 s | 34 to 44 s |
| Looks | softer, wider shots, real motion (the surf breaks, the fox trots) | sharper, closer, more cinematic framing |
| The prompt was followed | yes, all three | yes, all three; the camera "follows" the woman more closely |
| Leaves this Mac | nothing | the prompt |
| Cost | none | credits |

Here the local model holds up better than in the picture-to-video tests above: with words only there is no
cut-off car at the edge of a first frame to wander into. Veo is faster and sharper; Wan is free, private and
good enough to storyboard with. One try each, so it is an example, not a score.

## Choose how it is made

Every film has a **writer** and a **voice**. All nine pairs below produced a finished video in our
test, and the page shows which are ready and what would leave your Mac.

| Writer ↓ / Voice → | ElevenLabs | This Mac | No voice |
| --- | --- | --- | --- |
| **Claude** (agent on the internet) | topic and text leave the Mac | topic leaves the Mac | topic leaves the Mac |
| **Local agent** (Ollama, a 12B model) | text leaves the Mac | **nothing leaves** | **nothing leaves** |
| **You write the scenes** | text leaves the Mac | **nothing leaves** | **nothing leaves** |

Keys are never stored by Sanggar: put `ANTHROPIC_API_KEY` or `ELEVENLABS_API_KEY` in the environment.
Switch in the page, over the [HTTP API](docs/GUIDE.md#http-api) (`/api/pipeline`, `/api/agent`,
`/api/speech`), or from an assistant through MCP (`get_pipeline`, `set_speech`, `make_comic`).

What we saw in the nine runs (a model-assisted review of the files, not a listening test):

- **Claude as writer** gave the most coherent story, with a named hero and a closing card. Some shots repeat.
- **The local agent** stays on topic but is the roughest writer. It once put emotion labels such as
  `SEDIH:` into the captions. That is fixed and tested, and the one comic we re-ran afterwards was clean.
- **Your own scenes** are the fastest (4 to 12 s) and the most predictable, with a plain closing card.
- **ElevenLabs v3** acts each scene with the feeling of its picture (`[sad]`, `[angry]`, and so on).
  The author found the Indonesian voice good enough; we have not run a formal listening test.
- **No voice** gives a silent film with captions only. A silent film is not flagged as a loudness fault.

## Every feature at a glance

**Web** is the page you open with `sanggar serve`. **API** is the local HTTP server. **MCP** is the
tool list an assistant can call. *Verified 12 Dec* means we ran it end to end on the M5 that day; *built*
means it exists and has tests, but we did not re-run it that day.

| Feature | You give | You get | Made with | Web | API | MCP | Status |
| --- | --- | --- | --- | :-: | --- | --- | --- |
| **Comic** (Make a video) | a topic, or your own scenes, optionally a reference video | vertical film, 720x1280, captions, voice | code-drawn vector scenes; writer and voice are your choice | yes | `/api/comics` | `make_comic`, `get_comic` | Verified 12 Dec |
| **Painted story** (Make a video) | a sentence or up to 15 scene lines | narrated film in anime, ink or realistic look | Z-Image Turbo, Wan 2.2 5B, local voice | yes | `/api/stories` | none | built; about 3 min a scene |
| **3D explainer** (Make a video) | a topic or 2 to 8 lines | animated 3D short with captions and voice | Blender, code, local voice | yes | `/api/explainers` | none | built |
| **Product ad** | about 3 product photos | 15 s ad, 1080x1920, music, optional voice | Apple Vision cut-out, Z-Image, Wan 2.2 | yes | `/api/ads` | none | built; solid products work best |
| **Anime look** | one picture | the picture as anime, then in motion | Z-Image Turbo, Wan 2.2 | yes | `/api/jobs` | none | built |
| **Image and clip** | a sentence | a picture up to 2048 px, or a clip | Z-Image Turbo, Wan 2.1 1.3B and 2.2 5B | yes | `/api/jobs` | `generate_image` (pictures) | Verified 12 Dec (realistic clips) |
| **Edit, upscale, LoRA** | a picture, strength, up to 8 LoRAs | an edited or larger picture | Z-Image Turbo | partly | `/api/jobs`, `/api/loras` | none | built; masks only through the API |
| **Scan a product** | one slow video around it | a coloured 3D model in your library | photogrammetry, Blender | yes | `/api/explainers/scan-video` | none | built; needs Blender |
| **Reference video** | a video to take the style of | its cuts, colours and loudness as a description (never its story) | ffmpeg | yes (comic) | `/api/comics/reference` | none | Verified earlier on one video |
| **Writer and voice** | Claude, local agent or you; ElevenLabs, this Mac or none | the choice, what is ready, what leaves the Mac | Ollama, Anthropic, ElevenLabs | yes | `/api/pipeline`, `/api/agent`, `/api/speech` | `get_pipeline`, `get_speech`, `set_speech`, `list_voices` | Verified 12 Dec (nine pairs) |
| **Film check** | a finished film | dead stretches, black frames, slow cuts, loudness, contact sheet | ffmpeg | story | `/api/comics/<id>/check`, `/api/stories/<id>/check` | `get_comic` | Verified 12 Dec (comics) |
| **Publish** | films you approved | scheduled YouTube Shorts, never automatic | your channel | yes | `/api/publish` | none | built |
| **Setup and downloads** | nothing | what is missing, fetched by a button; resumable, SHA-256 checked | | yes | `/api/setup` | none | built |
| **Queue** | any picture or clip request | jobs kept in SQLite; a killed engine or app resumes | | yes | `/api/jobs` | `get_job`, `cancel_job` | built |
| **Command line and desktop app** | | `sanggar serve`, `sanggar mcp`; an unsigned `Sanggar.app` | Tauri | | | | built |

Not there: lip sync, timeline editing, accounts. Where the table says "none" for MCP, an assistant can
still drive that feature through the HTTP API.

## Optional sources for real places

Films of a real place (`film direct`) use public data and, when you give a key, more. Each key goes
in `cloud.env` of your studio folder; none is needed to run, and the film carries no per-model credit
line (the tool only fetches what its licences allow you to use in your own films).

| Source | Used for | Key in `cloud.env` |
| --- | --- | --- |
| OpenStreetMap | Streets, buildings, parks, water of the place | none |
| Terrarium height tiles (Mapzen, AWS Open Data) | The shape of the land: roads, buildings, cameras and things stand on it; `film place --flat` turns it off | none |
| Overture Maps building tiles | Houses the street map lacks (outlines found by machines in aerial pictures), added only on empty ground; `film place --osm-only` turns it off | none |
| Wikimedia Commons | Reference photographs of a building or object | none |
| Mapillary | Street photographs of a building, for its signs and front | `MAPILLARY_TOKEN` |
| Kenney and Quaternius packs | Ready-made models, searched before anything is drawn | none (packs in your assets folder) |
| Sketchfab | Ready-made models, looked at as thumbnails before anything is drawn | `SKETCHFAB_TOKEN` |

Where each thing comes from is chosen by `film object ... --source auto|library|models|recipe`:
`auto` (the default) tries the studio's own library, then the model packs and Sketchfab, and only
when none fits draws it from a reference picture as a recipe.

A thing that must be its true size (a ring, a small product) is a *piece*: `film piece <recipe.json> <out>`
builds it in Rust from a recipe in millimetres and writes a glTF binary, an STL and three pictures.
A recipe may name parameters and write its numbers as formulas of them, so
`film piece helpers/film/recipes/ring.json <out> --set inner_diameter=18` is the same ring for another finger.
Example recipes (a ring, a pendant, a goblet, a stool) are in `helpers/film/recipes/`.
See [docs/PLAN-pieces.md](docs/PLAN-pieces.md) for what it can and cannot do yet.

A place film is one command, one page, one API call or one MCP tool, all the same pipeline:

| Where | How |
| --- | --- |
| CLI | `sanggar film make "Malioboro Yogyakarta at dusk, batik shops and a becak" <folder>` writes `<folder>/film.mp4` and `progress.json` |
| Web | The card "Film of a place" on the start page: type the sentence, watch the six stages, watch and download the film, read what the scene still lacks |
| HTTP | `POST /api/places {"request": "..."}` returns an id; `GET /api/places/<id>` shows the stage, `/video` and `/sheet` serve the results |
| MCP | `make_place_film` starts it and returns an id; `get_place_film` reports the stage and, when done, where the video is |

The six stages are: directing and finding objects, fetching the map and recording the voice, checking
each shot, rendering, reviewing the colour, cutting. Only one place film is made at a time.

Quality gates for a place film, each an agent that looks at pictures and answers as data:

- `film shoot <out>`: one still per shot, one question per still (does it show what the narration
  names?). It moves the camera in small steps, keeps the best try of every shot (possibly the
  first), and lists what no camera can mend (a missing crowd or object) as a fix for the scene.
- `film grade <out>`: colour review on a contact sheet; the grade is kept in `grade.json` and
  applied by `film assemble`, so no frame is rendered again.
- Narration of `film resolve` is spoken by the voice of the Mac (Indonesian: Damayanti), free of
  charge. ElevenLabs is used only with `--voice cloud`.

Google Photorealistic 3D Tiles are deliberately not used: their terms forbid storing the data and
building models from it.

## Status and limits

Early (0.1). Real, measured, and still rough: faces and details drift between scenes, the Wan model
is a 5B Q4 build chosen to fit 16 GB, and the web screens have been checked by screenshot but not yet
clicked through in a real browser session. The full list is under [Limits](docs/GUIDE.md#limits).

## More

[Full guide](docs/GUIDE.md) (install, every feature, API, MCP, troubleshooting, roadmap) ·
[older examples](docs/EXAMPLES.md) · [hardware and quality tiers](docs/HARDWARE.md) ·
[architecture](docs/ARCHITECTURE.md) · [how each feature works](docs/FEATURES.md) ·
[what is built and checked](checkpoints/README.md) · [contributing](CONTRIBUTING.md)

## License and credits

See the [guide](docs/GUIDE.md#license-and-credits). Pipeline ideas, such as plan then shoot then
check then assemble, are inspired by WanGP; no WanGP code is used.
