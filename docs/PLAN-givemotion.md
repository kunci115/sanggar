# What Sanggar takes from givemotion

[givemotion](https://github.com/givemotion/givemotion) (MIT) makes videos from HTML that an AI agent writes,
then lets the agent *look at its own result*. Sanggar makes footage with models, so we do not copy the
renderer. We take the habits around it. Read on 2026-12-10; their claims about judges and speed are theirs
and were not reproduced here.

| Idea of theirs | What it is | Sanggar version | State |
| --- | --- | --- | --- |
| `check` | finds dead stretches, empty first frame, cut-off text, with a fix for each | **Film check**: black or frozen stretches, empty start, slow cuts, loudness, each with a fix | done; cuts found at a scene threshold of 0.12 (0.3 missed every cut between pictures of one look) |
| `snapshot` / `review` | one contact sheet of key moments | **Contact sheet** of a finished film, one PNG | done |
| critic sub-agent | fresh eyes on the frames, not on the intent | feed the check and sheet to a local critic before the user watches | later |
| `analyze --compare` | cuts, pacing, colour of a reference video | compare a film's shot length with a reference clip | later |
| `--data` versions | one video, many copies with other names/numbers | one story, many languages or products | later |
| reused parts | only redo the 1-2 s that changed | keep clips by hash so editing one scene redraws one | later |
| direction block | decide look, type, motion before building | Look presets already do this; add a pacing preset | later |

**Revised 2026-12-10 after the user pointed out that their videos are made in HTML:** the HTML render is worth
taking for the parts that must be exact (title and end cards, charts and numbers, lower thirds, captions), laid over
footage from models. Spike first: one HTML page to PNG frames through headless Chrome with a controlled clock;
measure speed and memory on the M5 (16 GB) before it becomes an Explainer template or a Story overlay.
Not taken: React-like templates, their npm engine.

## Order
1. Film check + contact sheet (pure parsing, testable without a model).
2. Shown on the Video step, with the fix written beside each problem.
3. Pacing preset from the check (fast cuts for shorts).
4. HTML scene spike (Chrome frames), then template/overlay if it fits in memory.
5. Critic pass, then versions.

## Spike result: HTML to frames (2026-12-10, Apple M5, 16 GB)

`helpers/html/shoot.mjs` drives headless Chrome over the DevTools protocol (Node's own WebSocket; no npm
package) and calls `seek(t)` in `helpers/html/example.html` before each screenshot. A 540x960 page with
kinetic words and a growing bar chart:

| Measure | Result |
| --- | --- |
| Speed | 96 frames in 4.0 s, **42 ms a frame**, as fast as the film plays at 24 fps |
| Memory | about **680 MB** for the Chrome it started |
| Same frame twice | the page is a pure function of `t`, so yes by construction; not yet compared byte for byte |
| Needs | Chrome and Node 22+; neither is installed by Setup yet |

Not measured: pages with video, WebGL or web fonts; Chrome running while a model is loaded.
Next: a `Tools` method that turns a page into an MP4 card, then a title/end card for Story films.

## Status 2026-12-10 05:15

| Item | State |
| --- | --- |
| Film check and contact sheet | done, in the Video step |
| HTML frames for exact text | done as a closing card (Chrome + Node, listed in Setup); charts and lower thirds not yet |
| Pacing preset | dropped for stories: clips are 2 s by construction and the check agrees. Could matter for Explainers |
| Critic pass | not started: the local models here cannot see pictures, so a critic of the contact sheet needs a vision model first |
| Versions from one story (languages, products) | not started |
| Reuse of unchanged clips | already true for a story: only scenes without a clip are drawn; hashing is not needed yet |

Findings from the reviewer agent that were real and fixed: a clean check read as a verdict on the film,
the agent's narration was far too long for a 2 s scene (12 words, now 6), and several labels were
inconsistent. Findings left open: small tap targets, no confirmation on "Draw again (redoes all)".
