# Sanggar

### One sentence in, a finished vertical film out. On a 16 GB Mac. Nothing leaves it.

Type *"a tiny mouse wakes a huge lion and years later saves his life"*. Sanggar's local agent writes
the scenes, paints them in one consistent style, sets each in motion, speaks the narration, burns in
the captions, **checks the finished film for faults**, and waits for you to watch it before anything
is published. No account, no cloud, no fee per video, and your prompts and pictures stay on your disk.

**For the creator with a laptop, not a GPU farm.** Sanggar was built and measured on an
**Apple M5 with 16 GB**, and it loads one big model at a time so that memory stays in check.

*Sanggar* is Indonesian for a studio or workshop where art is made.

| | Typical cloud video tool | Sanggar |
| --- | --- | --- |
| Where it runs | their servers | **your Mac** |
| Cost per video | credits or a subscription | **none** (electricity) |
| Your prompts and pictures | uploaded | **stay on disk** |
| From idea to film | you write every scene | **the agent drafts them; you edit** |
| Is the result any good? | you watch and guess | **a film check lists dead stretches, black frames, slow cuts and loudness, with a fix for each** |
| Posting | one click | **only after you watch and approve each film** |

> [!IMPORTANT]
> **macOS on Apple silicon only, for now.** Windows does not compile and Linux has never been
> built. Product cut-out uses Apple's Vision framework and the voice-over uses MLX, both
> Apple-only. Porting help is welcome: see [what a port needs](docs/HARDWARE.md#what-a-port-needs).

> **Status: early (0.1), honest numbers.** It works on one Apple M5 with 16 GB and has not been
> tried on another machine or a clean macOS account. Video is draft quality: expect about
> **3 minutes a scene at 480p**, so a 10-scene film is a long coffee break, not a click. Faces and
> details still drift between scenes. What is tested and what is not is listed under [Limits](#limits).

**More:** [hardware and quality tiers](docs/HARDWARE.md) · [contributing](CONTRIBUTING.md) ·
[what is built and checked](checkpoints/README.md) · [architecture](docs/ARCHITECTURE.md) ·
[what we learn from other projects](docs/PLAN-givemotion.md)

## Quick start

```sh
git clone https://github.com/kunci115/sanggar.git && cd sanggar
cargo build --release && brew install ffmpeg
target/release/sanggar serve --open
```

Then open **Setup** in the page: it fetches the picture engine and shows what else is missing.
Details and options are under [Install](#install).

## What one sentence becomes

| Step | What happens | Where |
| --- | --- | --- |
| 1. Idea | you type a topic, or one line a scene | local agent ([Ollama](https://ollama.com)) |
| 2. Scenes | up to 15, each readable and editable | agent writes, you correct |
| 3. Pictures | every scene drawn from one anchor picture, in a look you pick: anime, ink cartoon, realistic | Z-Image Turbo |
| 4. Motion | each scene set in motion, about 2 s | Wan 2.2 TI2V 5B |
| 5. Voice and captions | narration in your language, yellow captions of one to three words, quick cuts | local voice model, ffmpeg |
| 6. Check | faults listed with fixes, plus a contact sheet of twelve moments | ffmpeg |
| 7. Publish | scheduled to YouTube Shorts only after you approve each film | your channel, never automatic |

Also in the box: [product ads](#product-ads) from your own photos, [explainers](#explainer) drawn from
code in any language, and a [local HTTP API and MCP server](#http-api) so scripts and assistants can drive it.

## Example: one sentence, one film

**The input** was one sentence, typed into the Story page with the *Ink cartoon* look, upright, 480p:

> A tiny mouse wakes a huge lion, gets caught, begs for mercy, and years later gnaws through the ropes
> of a hunter's net to save the lion's life.

**The output** is an 18 second vertical film (480x832): 8 scenes written by the local agent, painted,
animated, narrated in English with yellow captions, and ended with a closing card. It passes
[the film check](#story-video) (8 cuts, -16.2 LUFS, nothing flagged).

| One sentence in | The film |
| --- | --- |
| *the sentence above* | ![A lion and a mouse in an ink cartoon look](docs/media/lion-mouse-ink.gif) |
| | First 9 seconds, silent. [Watch the whole film with sound](docs/media/lion-mouse-ink.mp4) |

**What was automatic, what was not**

- Automatic: the 8 scenes and their narration, every picture, every clip, the voice, captions, joining,
  the film check. The closing card text was typed by hand.
- By hand: pictures 4 to 8 were drawn again with a lower *how different* setting, because the first try
  put a person into scenes that had only animals. That is a known weakness, see [Limits](#limits).
- Time: about 35 minutes on the M5 (pictures about 1 minute each, clips about 3 minutes each).
- Rough edges you can see: the lion's face changes a little from scene to scene, and the hunter is never
  shown, only his net.

## Example: the same, in Indonesian, fully automatic

One sentence in Indonesian, typed into the **API** by a script that did nothing else (no edits, no
redraws): the agent wrote 9 scenes, every picture, clip, voice line, caption and the closing card
came from the studio. The text under each picture is English because the painter understands it;
the narration is Indonesian.

> Seekor kancil cerdik menipu buaya-buaya untuk menyeberangi sungai dengan berjalan di punggung mereka.

| First 9 seconds, silent | |
| --- | --- |
| ![A mouse-deer and crocodiles in an ink cartoon look](docs/media/kancil-buaya.gif) | [Watch the whole 20 s film with sound](docs/media/kancil-buaya.mp4) |

**Honest notes.** It took three tries: the first two had giant girls' faces in most scenes, until we
found the cause (the look and the agent's own wording asked for faces and human features) and removed it.
The kancil is drawn as a rodent-like animal: the painter does not know the word, only what the agent
describes. Characters change a little from scene to scene. The film check finds no fault (-15.5 LUFS),
which is not a verdict on the story.

## Example: one ride, drawn two ways

**The input** was 15 lines of text, one per scene, written by hand. The first four:

> 1. Late afternoon, pulling out of a building ramp onto a wide empty avenue.
> 2. Late afternoon golden light, a wide avenue lined with glass towers.
> 3. Golden hour, very tall towers rising close on both sides of the road.
> 4. Golden hour, a pedestrian footbridge crossing over the road ahead.

and so on through sunset, a red light, a bus overtaken, a flyover, and night at a coffee stall,
plus one sentence kept in every picture ("first-person view from a motorcycle rider, black handlebars").

**The output** is a 27 second vertical film (480x832) with an Indonesian voice-over. The same 15 lines
were run twice, only the *look* changed. Nothing was filmed and no stock footage was used.

| Look: realistic | Look: anime |
| --- | --- |
| ![Realistic ride through a city](docs/media/ride-realistic.gif) | ![The same story drawn as anime](docs/media/ride-anime.gif) |
| [Watch with sound](docs/media/ride-realistic.mp4) | [Watch with sound](docs/media/ride-anime.mp4) |

The GIFs are silent highlights; the MP4 links have the voice. Both were made on one Apple M5 with
16 GB, in about 40 minutes of generation each, plus the scenes that had to be redone.

| Step | Model | Time each |
| --- | --- | --- |
| 15 scenes drawn at 480x832 | Z-Image Turbo | about 50 s |
| Each scene set in motion, 2 s | Wan 2.2 TI2V 5B | 90 to 120 s |
| Narration, 7 lines in one cloned voice | VoxCPM2 8-bit | 10 to 35 s a line |
| Joined with short cross-fades | ffmpeg | seconds |

**What was automatic, what was not**

- Automatic: drawing, motion, voice, joining. **Not automatic here:** the 15 lines and the voice lines
  were written by a person, and this pair was driven by a script against the [HTTP API](#http-api).
  The newer **Story** page can also have the agent write the scenes from one sentence; it is
  [newer and has fewer hours behind it](#limits).
- Every scene starts from one anchor picture, which keeps the motorcycle consistent. It still
  changes a little between shots.
- Models invent things: a bus drawn facing the camera seemed to reverse, and an extra rider
  appeared in most anime scenes until the prompt said the road was empty. Look at the stills
  before spending time on motion.
- In the realistic version the last scenes were meant to be night and are not.
- Redrawing an existing video as anime (edge-guided Wan VACE) looked like a filter, not like
  anime. The anime version here is drawn from words, so its motion differs from the realistic one.

## Contents

- [Quick start](#quick-start)
- [What one sentence becomes](#what-one-sentence-becomes)
- [Example: one sentence, one film](#example-one-sentence-one-film)
- [Example: the same, in Indonesian, fully automatic](#example-the-same-in-indonesian-fully-automatic)
- [Example: one ride, drawn two ways](#example-one-ride-drawn-two-ways)
- [Features](#features)
- [Requirements](#requirements)
- [Install](#install)
- [Using the studio](#using-the-studio)
- [Models](#models)
- [Performance](#performance)
- [HTTP API](#http-api)
- [Assistants (MCP)](#assistants-mcp)
- [Command line](#command-line)
- [Desktop application](#desktop-application)
- [Architecture](#architecture)
- [How each feature works](#how-each-feature-works)
- [Development](#development)
- [Troubleshooting](#troubleshooting)
- [Limits](#limits)
- [Roadmap](#roadmap)
- [Contributing](#contributing)
- [License and credits](#license-and-credits)

## Features

| Feature | What you get |
| --- | --- |
| Text to image | Z-Image Turbo, up to 2048 px a side |
| Edit and upscale | start from a picture, with a strength; masks through the API |
| LoRA | up to 8 per image, from your own folder |
| Draft video | from words, up to 832x480 and 81 frames at 16 fps |
| Animate a picture | from a still or your own PNG/JPEG, up to 1280x704 and 49 frames at 24 fps |
| Queue that survives | jobs are kept in SQLite; a killed engine or application resumes |
| Settings travel | each PNG carries the settings that made it |
| Product ad | 15 s vertical video from your own product photos, with text, music and optional voice-over |
| Anime look | redraw a picture as anime, then set it in motion |
| Story video | up to 15 scenes become a narrated film with yellow captions, in an anime, ink-cartoon or realistic look; the agent can write the scenes from a story idea |
| Explainer | a few lines in your language become an animated short with captions and a voice, drawn from code |
| 3D things on demand | an object the film needs that is not in the catalogue is painted, turned into a 3D shape and kept for later films |
| Agent | write only a topic; a local model writes the lines and picks 3D scenes ([Ollama](https://ollama.com)) |
| Film check | after a story film is made, one button lists dead stretches, black frames, slow cutting and loudness, each with a fix, and shows a contact sheet of twelve moments |
| Publish | schedule finished films to YouTube Shorts, or a story in connected parts, after you approve each one |
| Setup | one screen lists what is missing, fetches it with a button and shows what is loading |
| Download | video as 720p or 1080p (enlarged) MP4, optionally smoothed to 48 fps |
| Local API and MCP | script it, or let an assistant drive it |
| Model downloads | on first use, resumable, checked against SHA-256 |

Lip sync, free editing of a timeline and user accounts are **not** there.

## Requirements

| Need | For | Get it |
| --- | --- | --- |
| macOS on Apple silicon, 16 GB | everything (only this was measured) | other machines: [HARDWARE.md](docs/HARDWARE.md) |
| [Rust](https://rustup.rs) | building; the version comes from `rust-toolchain.toml` | rustup |
| `sd-server` from [stable-diffusion.cpp](https://github.com/leejet/stable-diffusion.cpp), tested at `da1c031` | all generation | its releases, or build it |
| `ffmpeg` | product ads, explainers and MP4 downloads | `brew install ffmpeg` |
| macOS 14+ and the Swift compiler | product cut-out | `xcode-select --install` |
| Python 3.10+ and 4.8 GB of models | voice-over only (optional) | Setup in the page |
| [Ollama](https://ollama.com) and a writing model, about 8 GB | the topic-box agent (optional) | install Ollama; Setup fetches the model |
| [Blender](https://www.blender.org) | 3D explainer scenes (optional) | install it in `/Applications` |
| Disk | models: 6.7 GB for images, 15.3 GB for images and video; plus 4.8 GB for voice and 8 GB for the writing model if used | downloaded on first use |

## Install

**1. The engine.** Nothing to do on macOS 26 or newer: **Setup** in the page fetches the tested
build of [stable-diffusion.cpp](https://github.com/leejet/stable-diffusion.cpp) (48 MB, MIT). On an
older system build it yourself, keep `libstable-diffusion.dylib` beside `sd-server`, and pass
`--engine`.

**2. Sanggar.**

```sh
git clone https://github.com/kunci115/sanggar.git
cd sanggar
cargo build --release
```

**3. For product ads and videos.** `brew install ffmpeg`. The photo cutter is built from **Setup**
(it needs Apple's developer tools, `xcode-select --install`); `scripts/vision.sh` does the same
from the command line.

**4. The rest, from the page.** Open **Setup** in the studio. It lists what is there and what is
missing, and fetches the models, the voice program (needs Python 3.10 or newer) and the writing
model when you press the button. Blender and Ollama you install yourself. Nothing is downloaded
before you ask, downloads are checked and continue after a break, and a full disk is reported
before starting. `scripts/tts.sh` and `scripts/stage.sh` remain for using models or programs kept
elsewhere.

> **Not yet tried end to end:** a real upload to a YouTube channel (sign-in, upload and schedule
> are tested against stand-ins), and the real download through **Setup** of the voice program
> (PyPI), the voice and timing models and the writing model. The engine download, the photo cutter
> build and the Wikipedia look-up were run for real; the rest is covered by tests only.

One large model uses the memory at a time (picture engine, voice, writing agent or 3D); the engine
is released when another needs the room, and the bar under the header says what is being loaded.

**5. Run.**

```sh
target/release/sanggar serve --open
```

The page opens in your browser. The first picture downloads the image models, so expect a wait.
After the downloads no network is needed.

| Option of `serve` | Default | Meaning |
| --- | --- | --- |
| `--engine <file>` | see below | path of `sd-server` |
| `--home <folder>` | `~/Library/Application Support/Sanggar` | models, queue and results |
| `--port <n>` | `18788` | port of the page, on loopback |
| `--open` | off | open the page in the browser |

Without `--engine`, Sanggar looks at `SANGGAR_ENGINE`, then for `sd-server` beside its own
program, then at `<home>/engine/sd-server`. `SANGGAR_HOME` replaces the default data folder.

## Using the studio

1. **Make a picture.** Write a prompt and submit. Progress and a time estimate are shown; the
   estimate improves as your machine builds up history.
2. **Animate it.** Press **Make it move** on a finished picture, describe the movement, choose
   480p or 720p. **Still camera** (on by default) asks for a locked-off tripod shot, which
   reduced camera shake a lot in testing.
3. **Make a draft video** from words alone, for quick ideas.

The first screen asks what you want to make. Each tool leads you one step at a time:
**Product ad**, **Anime look** (a picture redrawn as anime, then set in motion),
**Story video**, **Explainer** and **Image & clip** (type a prompt). **Setup** in the header lists
what is installed and what is not. Prompts work best in English.

### Story video

Turns a list of scenes into a film like the [example above](#example-one-ride-drawn-two-ways).
Each line is one scene of about two seconds.

1. **Story:** write up to 15 scenes, or give the agent a story idea and let it write them
   (read and change them first; it can be wrong), and pick a look (anime film, TV anime, 90s
   anime, ink cartoon or realistic), upright or wide, 480p or 720p. *In every shot* keeps your subject the same; the
   camera movement and a guard rail against stray people and vehicles are under
   *Camera and guard rails*.
2. **Pictures:** one picture first, to approve the style. You can give a picture of your own on the
   first step; the first scene is then redrawn from it in the chosen look (it keeps the layout and
   the colours, not every detail), and the other scenes follow. Tried once, with a frame of our own
   ride film in the ink look. The others start from it; say per
   scene how far it may differ, and redraw any you dislike.
3. **Motion:** say what moves in each scene. All clips are queued at once, so you can close the
   page; the studio must stay running and the Mac awake.
4. **Video:** write what the narrator says as each scene starts, pick a voice and an optional
   beat, then join. The narration is also burned in as yellow captions of one to three words.
   Scenes cut quickly from one to the next rather than dissolving. Download at 720p or 1080p, optionally at 48 fps.

A **closing card** (at most 80 characters, for example the moral) can be set after the last scene
as animated words. It is drawn as a web page in headless Chrome, one screenshot per frame, so the
text is exact in any language; it needs Chrome and Node, and without them the film is made without it.
Measured on the M5: 42 ms a frame and about 680 MB, see [`docs/PLAN-givemotion.md`](docs/PLAN-givemotion.md).

After the film is made, **Check the film** watches it with `ffmpeg` and reports a black or
frozen stretch, an empty first frame, a cut slower than every 3 s, and loudness away from
-16 LUFS. It finds faults; it does not judge whether the film is good. The idea comes from the
`check` and `snapshot` commands of [givemotion](https://github.com/givemotion/givemotion) (MIT);
what else we take from it, and what we do not, is in [`docs/PLAN-givemotion.md`](docs/PLAN-givemotion.md).

The ink-cartoon look asks for bold black brush lines, flat colour and blue shadows against warm
light. It was tuned by eye against a published study of a popular animation channel, not copied
from it; the study's images are not part of this repository.

On the M5 a scene takes about 3 minutes at 480p, and about 6 at 720p. Faces, hands and details
can still change between scenes: only the starting picture is shared.

### Explainer

Pick a template, write one line for each beat and press **Make the video**. No video model is
used: every frame is drawn from code, so it needs no model download and takes seconds, not
minutes. The voice, if ticked, is the only slow part.

| Template | Lines | What you see |
| --- | --- | --- |
| The weight | 6 | three things pile up on a figure, it lets them go and walks on |
| Big number | 2 to 8 | one large number; a ring fills to it when written like `70%` |
| 3D scenes | any | each line in a ready-made 3D scene drawn with Blender (below) |

- Write in any language. The words are laid out with the fonts of your Mac; Japanese and
  Arabic were checked by eye. The voice model lists 30 languages; Indonesian, English and
  Japanese have been run, and Japanese was not listened to.
- With the Whisper timing model installed (from **Setup**) all lines
  are spoken in one take and captions follow the words as they are heard; without it the lines
  are spoken one by one and timing inside a line is estimated.
- The speaker can be a woman or a man, in a friendly, energetic or serious tone.
- With 3D scenes you can write only the topic: an agent on your machine (any
  [Ollama](https://ollama.com) model; `SANGGAR_DIRECTOR_MODEL` chooses one) writes the lines and
  picks a place, up to three things and what they do for each. Read and change it before making
  the video. It follows [`helpers/director/SKILL.md`](helpers/director/SKILL.md); add your own
  `.md` files in the `skills` folder of the data folder.
- 720x1280, or 1080x1920 drawn at full size.
- New looks mean new templates, written in `crates/core/src/explain.rs`.

For f frames of p pixels the work is O(f p), shared among up to 6 threads; only the frames
being painted are held in memory.

**3D scenes.** This template renders each line in a 3D scene with Blender, set in one of 14
places (park, city, room, office, night, desert, studio, sea, beach, forest, mountain, snow,
space, underwater). Things the topic needs are taken from the catalogue when it has them; when
it has not, the studio paints the thing, turns the picture into a 3D shape with TripoSR (from
**Setup**) and keeps it, so the next film reuses it. People stay simple figures, and thin or
flat things such as wings come out poorly. Ready-made scenes:
someone walking, ground cut open, a river, sample rows, a scanning plane, a drilling rig, a pump
jack, a block model, a balance, a pit. The scenes hold no words; captions and an optional sign are
drawn over them by the studio, so any language works. Install
[Blender](https://www.blender.org) (**Setup** shows whether it is found; `scripts/stage.sh` is
only for a Blender kept elsewhere). Expect a few minutes of
rendering for each minute of video (Apple M5, 720p).

### Publish to YouTube Shorts

**Publish** in the header sends finished explainer films to **your own** YouTube channel. Nothing
is posted by itself: each film is added by you, or approved by you if the agent made it.

1. **Connect once.** In your own Google Cloud project turn on *YouTube Data API v3*, set up the
   consent screen, add yourself as a test user and create an OAuth client of type *Desktop app*.
   Paste its id and secret into **Publish**, then press *Sign in with Google*. Only the
   upload permission is asked for. The secret and the sign-in stay in `publish/youtube.json` in
   the data folder, readable only by you.
2. **Schedule a film.** Pick an explainer, a title and the time it should go public. It is sent
   up to an hour before as a private video with a publish time, so YouTube turns it public on
   the minute; `#Shorts` is added to the description. A failed try is repeated after 5 and 20
   minutes, then waits for you.
3. **Tell a story in parts.** Write who and where, and a title for each part. For each part the
   agent is given the premise, a short account of every earlier part and where this one sits, so
   the parts follow each other and the last one closes the story. Parts fall one period apart.
   The finished film waits in the queue until you watch it and press *Approve*.
4. **References.** *Look up* asks Wikipedia (only your search words are sent, only when you press
   the button or write a part) and hands the extracts, with their links, to the agent as the only
   facts it may add. It can still be wrong: watch each film.

The studio must be running when a post is due. Google's rules can change: videos from a project
that has not passed Google's audit may be kept private by YouTube, and a project in testing may
ask you to sign in again after about a week. The queue shows what YouTube answered.

### Product ads

Turns photos of a real product into a 15 second 1080x1920 video. The model only draws the
empty scene; **the product is cut out of your photos and never redrawn**, so its text and logo
stay exact.

1. **Photos:** add up to 6, front first. Apple Vision cuts the product out. Drag a box over
   anything that must not be published (unique codes, PINs), then confirm that the cut-outs
   match the product; no video is made before that. A removed photo can be brought back.
2. **Scene:** draw three, choose one, click where the product stands and set its size.
3. **Words:** give the product name, one true benefit and where to buy. Every caption can be
   edited by itself.
4. **Video:** watch and download.

**Voice-over** (optional, under step 3): write up to 220 characters and pick Energetic,
Friendly or Serious. The language follows your words, and the music gives way to the voice. It
needs the speech model from [step 4 of Install](#install).

The opening scene is animated while you type (about 5 minutes); choose *Calm* under Motion to
skip it. The music is a simple beat made by the program, so it carries no third-party rights.
Check that anything else visible in the scene, such as a vehicle that resembles a real brand,
is acceptable to publish.

**Videos and the real world:** every video request is followed by rules that bear on its words
(fixed things stay still, vehicles move forward, wind moves leaves). They steer the model and
cannot guarantee anything; untick *Keep it realistic* for dreamlike clips. Finished clips download
as 720p or 1080p MP4, optionally with in-between frames for 48 fps.

**LoRAs:** put `.safetensors` files (real files, not links) in `<home>/models/loras`. Style
LoRAs usually need their trigger words in the prompt.

## Models

| Purpose | Models | Download |
| --- | --- | --- |
| Images | Z-Image Turbo Q4_K, Qwen3-4B text encoder, VAE | 6.7 GB |
| Draft video | Wan 2.1 T2V 1.3B Q4, umt5-xxl encoder, self-forcing LoRA, TAEHV | 4.8 GB |
| Animate a picture | Wan 2.2 TI2V 5B Q4, Turbo LoRA, TAEHV (shares the encoder above) | 3.8 GB more |
| 3D shape from a picture | TripoSR (MIT) and a Python environment for it, set up by **Setup** | about 2.8 GB |

Exact files, sources, sizes and checksums are in
[`crates/models/manifests`](crates/models/manifests). Models are not part of this repository and
carry their own licenses; read them before using the results commercially.

Only one model is loaded at a time. Switching between images, video and animation restarts the
engine, so the first job after a switch is slower.

## Performance

Measured on an Apple M5, 16 GB. Your times will differ, and they grow when other applications
use the memory.

| Job | Time |
| --- | --- |
| Image 512x512, engine warm | about 29 s |
| Image 1024x1024 | 124-155 s |
| Draft video 832x480, 49 frames | 255-270 s |
| Draft video 832x480, 81 frames | about 611 s |
| Animation 832x480, 49 frames | 96-99 s (engine directly) |
| Animation 1280x704, 49 frames | 253-256 s (engine directly) |

How these were measured, and what failed, is in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## HTTP API

Loopback only. While the studio runs, `api.json` in the data folder holds the `port` and a
`token`; send `Authorization: Bearer <token>`.

```sh
HOME_DIR="$HOME/Library/Application Support/Sanggar"
PORT=$(plutil -extract port raw "$HOME_DIR/api.json")
TOKEN=$(plutil -extract token raw "$HOME_DIR/api.json")

curl -s "http://127.0.0.1:$PORT/api/jobs" \
  -H "Authorization: Bearer $TOKEN" \
  -d '{"prompt":"a red scooter in front of a coffee shop, morning light","width":768,"height":768}'
```

| Call | Does |
| --- | --- |
| `POST /api/jobs` | queue a job |
| `GET /api/jobs` | recent jobs |
| `GET /api/jobs/{id}` | state and progress |
| `GET /api/jobs/{id}/image` | the PNG or WebM; byte ranges are honoured |
| `GET /api/jobs/{id}/export?size=720` | the clip as MP4 (720 or 1080, `&smooth=1` for 48 fps) |
| `POST /api/jobs/{id}/cancel` | cancel |
| `POST /api/estimate` | how long a job would take |
| `GET /api/loras` | LoRA files available |
| `GET /api/status` | state of the studio |
| `POST /api/stories/{id}/reference` | a PNG or JPEG (raw body, up to 8 MB) the first scene is redrawn from; an empty body takes it away |
| `GET /api/stories/{id}/check`, `/sheet` | what is worth mending in the finished film (JSON); twelve moments of it as one PNG |
| `POST /api/stories/direct` | the agent drafts the scenes of a story film from `{"topic"}`; nothing is saved |
| `POST /api/ads`, `GET /api/ads` | new ad `{"name"}`; list |
| `GET/PUT /api/ads/{id}` | settings, render state |
| `POST /api/ads/{id}/photos` | add a photo (raw PNG, JPEG or HEIC) |
| `GET /api/ads/{id}/photos/{n}` | the cutout |
| `GET /api/ads/{id}/frame?shot=` | preview of one shot |
| `POST /api/ads/{id}/render` | make the video; `{"captions": [base64 PNG or null]}` |
| `GET /api/ads/{id}/video` | the MP4 |

Fields of a job:

| Field | Rule |
| --- | --- |
| `prompt` | required, at most 4000 characters |
| `width`, `height` | multiples of 16 from 64 to 2048 |
| `steps` | 1 to 50 |
| `seed` | same seed and settings give the same picture |
| `init_job` or `init_image` | start picture: an earlier job, or base64 PNG/JPEG |
| `mask_image`, `strength` | for editing; strength above 0, at most 1 |
| `loras` | up to 8, weights from -2 to 2 |
| `frames` | more than 1 makes a video; must be 4n+1 and at least 9 |

A video from words takes up to 81 frames and 832x480. With a start picture it is animated: up
to 49 frames and 1280x704, with sides that are multiples of 32.

## Assistants (MCP)

With the studio running, register the stdio server:

```json
{
  "mcpServers": {
    "sanggar": { "command": "/absolute/path/to/target/release/sanggar", "args": ["mcp"] }
  }
}
```

Tools: `generate_image`, `get_job`, `cancel_job`.

## Command line

Without a subcommand, `sanggar` generates test images with a fixed prompt. It exists for
end-to-end checks and benchmarks.

```sh
target/release/sanggar --engine /path/to/sd-server \
  --models "$HOME/Library/Application Support/Sanggar/models" \
  --out ./bench --count 3 --size 512
```

## Desktop application

```sh
desktop/build.sh /folder/with/sd-server
```

This builds `Sanggar.app` with the engine inside, using Tauri (installed on first run). The
folder must hold `sd-server`, `libstable-diffusion.dylib` and the two license texts that come
with them. The bundle is unsigned.

The bundle does not carry the photo cutter. For product ads in the desktop window, press
**Build it** in **Setup** once.

## Architecture

```
desktop window or browser
        |  loopback HTTP
   sanggar-api  <---- sanggar mcp
        |
   sanggar-app (queue worker)  ----  SQLite
        |  loopback HTTP
     sd-server (child process, one model at a time)
```

The engine is a separate process so that its crash, or an out-of-memory kill, does not take
the queue with it.

| Crate | Holds |
| --- | --- |
| `sanggar-core` | job state machine, queue, request checks, time estimates (no I/O) |
| `sanggar-engine` | engine client, supervisor, memory plan, model profiles, router |
| `sanggar-store` | SQLite queue and history |
| `sanggar-models` | manifests, resumable verified downloads |
| `sanggar-media` | atomic writes, PNG and WAV, settings stored inside PNGs |
| `sanggar-ad` | ad storyboard, compositing, camera moves, music (no I/O) |
| `sanggar-app` | one instance per folder, background worker, cancel, resume; `room` (one large model at a time), `setup` (what is missing, installers), `machine` (finds tools, unpacks helpers), `director` (the agent's rules) |
| `sanggar-publish` | what is posted and when (no I/O), series briefs, Google sign-in with PKCE, YouTube resumable upload, Wikipedia look-up |
| `sanggar-api` | local HTTP, the web page, MCP |
| `sanggar-cli` | `serve`, `mcp`, headless generation |

## How each feature works

Which models each feature uses, what ordinary code does, and the flow of a job, an ad, an anime
look and a story: see [docs/FEATURES.md](docs/FEATURES.md). One rule runs through all of them:
**a model never draws your product**, and **one large model uses the memory at a time**.

## Development

```sh
git config core.hooksPath .githooks   # once per clone
scripts/check.sh                      # format, lint, complexity notes, tests
```

The rules, enforced by the hooks ([CLAUDE.md](CLAUDE.md) has the full list):

- **Test first.** Commit the failing test as `test(red): ...`, then make it pass.
- **Every function states its cost** under `/// # Complexity`, with what `n` is.
- **No `unsafe`, `unwrap`, `expect`, `panic!` or indexing** outside tests.
- **Conventional commits**, subject up to 72 characters.

Tests need neither a model nor the engine.

## Troubleshooting

| Symptom | Try |
| --- | --- |
| The engine is missing | open **Setup** and press its button; or pass `--engine`, or set `SANGGAR_ENGINE` |
| Ads say the cutter is missing | press **Build it** in **Setup** (needs `xcode-select --install`); `scripts/vision.sh` also works |
| Setup says a tool is missing | the page lists each one with what to do; the bar under the header shows what is loading |
| A job fails | read `engine.log` in the data folder |
| Jobs are slow or the machine swaps | close other applications; use a smaller size |
| A second studio will not start | one runs per data folder; stop the other one |
| Download stopped | submit again; it resumes |
| A post failed | the queue shows YouTube's reason; press *Try again*. *Sign in again* if it says the sign-in expired |

## Limits

- Video is a draft: motion can be too small, or smear when the subject moves far.
- In a story film only the first picture is shared between scenes. Set a later scene to differ
  a lot, or it comes out as a copy of the first.
- A 3D shape made from one picture has no back: it is guessed. Expect it to be rough, and
  unusable for a product that must look exact.
- Text and logos inside a generated video are redrawn and come out wrong. If a product must
  stay exact, composite the real picture over the video instead.
- Product ads have one fixed 7-shot layout. Cutting was tried on a metal can and a bicycle; on the
  bicycle the background stayed between the spokes. Solid products work best.
- Video playback of an ad was not tried in the desktop window.
- Progress of a video's decoding is not shown.
- Masks work through the API; the page cannot paint them.
- If the application is killed with `SIGKILL`, the engine runs on until the next job.

## Roadmap

| Phase | State |
| --- | --- |
| Spike | done |
| Image alpha on macOS | done, except signing, notarisation and a clean-account install |
| LoRA, editing, upscaling, API, MCP | done |
| Video | draft quality, in the application |
| Voice-over for ads | in the application, Mac only |
| Explainer from a topic (local agent) | done, drafts need reading before use |
| Story film from one sentence, with a film check and a closing card | done and tried on three films; drawing the same person in every scene is still unreliable |
| Setup installs what is missing | engine and cutter tested; the rest not yet |
| Publish to YouTube Shorts, scheduled series | built and tested against stand-ins; not yet with a real channel |
| `.app` for people without Rust | not started (the Tauri bundle exists but is not the tested path) |
| Linux and Windows with NVIDIA | not started; see [HARDWARE.md](docs/HARDWARE.md) |
| Remote engines | to be decided |

Being considered: the same agent for the product-ad storyboard.

## Contributing

Issues and pull requests are welcome, above all from machines we do not have. See
[CONTRIBUTING.md](CONTRIBUTING.md).

## License and credits

[MIT](LICENSE). This covers Sanggar's own code only: the engine and every model carry their own
licenses.

Sanggar stands on [stable-diffusion.cpp](https://github.com/leejet/stable-diffusion.cpp) and
[ggml](https://github.com/ggml-org/ggml) for inference, and on the model authors named above.
Its feature behaviour is modelled on [Wan2GP](https://github.com/deepbeepmeep/Wan2GP).

The agent's video skill is distilled, in our own words, from
[motion-skills](https://github.com/iart-ai/motion-skills),
[skillcraft](https://github.com/craftlab-ai/skillcraft) and
[documentary-video-skill](https://github.com/developer-shanawar/documentary-video-skill) (all MIT).
