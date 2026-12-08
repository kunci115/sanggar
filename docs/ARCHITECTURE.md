# Architecture and roadmap

## Shape

Desktop window or browser -> loopback HTTP (`sanggar-api`) -> `sanggar-app` worker ->
`sd-server` child process over loopback HTTP. MCP is a thin client of the same HTTP API.
The engine is a sidecar, not FFI: its crash or out-of-memory kill must not take the queue
with it.

| Crate | Holds |
| --- | --- |
| `sanggar-core` | job state machine, queue, request checks, time estimates |
| `sanggar-engine` | `Backend` trait, runner, supervisor, `sd-server` client, memory plan, model profiles, still/video router |
| `sanggar-store` | SQLite queue and history |
| `sanggar-models` | manifests, resumable verified downloads |
| `sanggar-media` | atomic writes, settings stored inside PNGs |
| `sanggar-app` | one instance per folder, background worker, cancel, resume |
| `sanggar-api` | local HTTP, the web page, MCP |
| `sanggar-cli` | `sanggar serve`, `sanggar mcp`, headless generation |
| `desktop/` | Tauri window; its own workspace, outside the git hooks |

Departures from the first plan: the page is one plain HTML file (no Svelte or npm), and the
core is blocking threads (no tokio). Neither was needed at this size.

## Measured on an M5 16 GB (Z-Image Turbo Q4, 8 steps, `sd-cli` da1c031)

512x512: 44-45 s. 1024x1024: 136 s, then 274 s with swap nearly full (slowdown in sampling,
VAE decode unchanged at 10 s). On battery with other apps open: repeat in clean conditions.

## How `sd-server` da1c031 behaves

- Warm 512x512 jobs take about 29 s; the first job of a process about 40 s.
- Progress is polled: sampling is first seen at step 1, the last step may never be seen, and
  `loading` reappears after sampling (VAE). Job states therefore skip forward but never rewind.
- Cancelling takes effect at the next step.
- Killing the engine mid-job: restarted and finished automatically (checked 2026-12-08).

## Speed at 1024x1024 (2026-12-08, flash attention pinned)

| Prompt | 8 evaluations, sampling / total | 7 evaluations, sampling / total | PSNR 7 vs 8 |
| --- | --- | --- | --- |
| text | 117 / 139 s | 107 / 124 s | 55.3 dB |
| face | 127 / 155 s | 113 / 123 s | 57.7 dB |
| detail | 126 / 154 s | 126 / 138 s | 44.3 dB |

Sampling gained 0-11%; the third prompt is within the machine's noise. Cold run through
`sanggar`: 130 s. VAE tiling cuts the decode buffer from 6.7 GB to 0.4 GB and adds about 15 s,
so it is used only when the buffer exceeds half the RAM, or after the engine was lost.
SQLite state writes take 0.03-0.05 ms.

## Checked end to end (2026-12-08)

- 50 queued 512x512 jobs: all done, with the engine killed during job 11 and the application
  during job 26. 23 minutes; median 26.9 s; 47 of 50 within 25% of the estimate.
- Model download resumed from 100 MB through Hugging Face's redirects; hash verified.
- Upscaling 512 to 1024 by redrawing at strength 0.35: 64 s, composition kept.
- Five community Z-Image LoRAs: every tensor applied. Pixel-art style visible with its
  trigger words; the other effects were not judged.
- Switching still -> video -> still: one engine process at all times.

## Video: the gate and what passes it

Gate: a 3 s 480p clip in under 15 minutes on 16 GB. Wan 2.1 1.3B Q4, 832x480, 49 frames.

| Setup | Result |
| --- | --- |
| 20 steps with guidance | 118 s per step, about 39 minutes of sampling: fails |
| 4 steps (speed LoRA), full decoder, tiled | sampling 248 s, decoding over an hour: fails |
| 4 steps, tiny decoder, one piece | out of memory |
| 4 steps, tiny decoder, spatial and temporal tiling | 275 s in all, decoding 21 s: passes |

The temporal tiling that passed the gate made the clips flicker: the engine's default cuts
the decode every 12 frames and the tiny decoder starts each piece without memory of the
last. One temporal tile for the whole clip (`temporal_tile_frames=21`) fixes it. Mean luma
step at a seam fell from 4.1 to 0.5 (0.3 elsewhere); 49 frames took 270 s and 81 frames
611 s, decoding 22 s and 44 s.

The sampler matters more than the step count: LCM, which re-noises between steps as the
distilled model was trained to, replaced Euler. Same seed, about the same time (255-270 s):

| Prompt | Euler | LCM |
| --- | --- | --- |
| cat on a surfboard | painted-over fur, speckled sky | clean |
| waves at sunset | harsh contrast, painted look | looks filmed |
| steaming coffee | warped saucer and table | clean |

It remains a "draft": three calm scenes are all that was judged with LCM, and a vehicle
scene, tried only with Euler, drifted badly.
From words alone it is offered as "draft video", at most 832x480 and 81 frames. 81 frames were run
only for the seam test.

## Animating a picture

Wan 2.2 TI2V 5B Q4 with the Turbo adapter, four LCM steps, 49 frames at 24 fps, on 16 GB:

| Size | Time | Where measured |
| --- | --- | --- |
| 832x480 | 96-99 s | engine directly |
| 1280x704 | 253-256 s | engine directly |
| 608x608 | 90 s | through the application |

The page appends "locked-off tripod shot, completely static camera" unless told not to: on
one scene it cut camera shake from 3.6 to 0.16 px per frame, and doubling the steps did not.
Few scenes have been judged; motion can be too small, or smear when the subject moves far.
720p through the application and peak memory have not been measured.

## Known limits

- If the application is killed with `SIGKILL`, the engine runs on until the next job.
- The engine gives no failure cause, so a failed generation counts as an engine fault.
- Progress of a video's decoding is not shown.
- Masks can be sent through the API but not painted in the page.
- The page does not know a LoRA's trigger words.
- The desktop bundle is unsigned; notarisation needs an Apple developer account.
- Not tried on a clean macOS account.

## Roadmap

| Phase | State |
| --- | --- |
| 0 spike | done |
| 1 image alpha on macOS | done except signing, notarisation and a clean-account install |
| 2 LoRA, editing, upscaling, API, MCP | done; mask painting not in the page |
| 3 video | gate passed with draft quality; in the application |
| 4 Windows with NVIDIA | not started: no such machine here |
| 5 audio, remote engines | to be decided |

## Product ads

The model draws and animates only the empty scene. The product is cut from the user's photos
(`helpers/vision`, Apple Vision, a separate program because calling it needs `unsafe`) and
composited by `sanggar-ad`, which does no I/O. `sanggar-app` keeps each ad as files under
`<home>/ads/<id>` and renders on its own thread, one at a time, piping raw frames to `ffmpeg`.
Captions are drawn by the page and sent as transparent PNGs, so preview and video agree.

Measured on the M5 with 3 photos: scene 704x1280 about 110 s, its animation about 260 s,
composing and encoding 360 frames at 1080x1920 about 6 s.

Known limits: one 7-shot layout; cutting tried on one metal can; a render is not kept across a
restart; the desktop bundle has no cutter and ad video playback there is untried.
