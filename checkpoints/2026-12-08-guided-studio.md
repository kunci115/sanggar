# Checkpoint 2026-12-08: the guided studio

Machine: Apple M5, 16 GB, macOS. Engine: stable-diffusion.cpp `da1c031`. No other machine tried.

## Built

| Area | What | State |
| --- | --- | --- |
| Images | Z-Image Turbo, editing, upscaling 2x, LoRA | Verified |
| Queue | SQLite, resumes after a crash, time estimates | Verified |
| Draft video | Wan 2.1 1.3B from words | Verified |
| Animate a picture | Wan 2.2 TI2V 5B, still-camera option | Verified through the earlier page |
| Web | first screen with three tools, step-by-step flows, "Your work" | Verified in a browser |
| Product ad | cut-out, hide patches, undo, scenes, captions, 15 s video | Verified up to the video; "draw 3 scenes" and "make it move" not retried in the new page |
| Anime look | picture to anime, then motion | Verified to the anime picture and clip once |
| Voice-over | VoxCPM2 on this machine, music ducks under it, kept until words change | Tests only through the web; the model itself was run by hand |
| Export | 720p or 1080p MP4 (enlarged with sharpening) | Verified |
| Smoother motion | 48 fps by motion interpolation | Verified on one clip |
| Realism rules | words added to every video prompt | Tests only; effect on output not measured |
| API and MCP | local, token-protected | Verified |
| Desktop window | Tauri bundle | Builds; does not carry the cutter or the voice |

## Speed work

| Path | Before | After |
| --- | --- | --- |
| Preview of one ad scene | 0.41 s, composed every photo | 0.21 s, composes the one shown |
| Picture on a project card | 0.41 s, 785 KB, every visit | 0.2 s once, then 1 ms, 210 KB |
| First screen | one request per project | one request |
| Re-render of a spoken ad | speaks again | reuses the recording if words, manner and length are the same |

## Experiments (not in the application)

- **A 27 s ride story:** 15 clips of about 2 s, each from a still, joined with cross-fades.
  Later stills must be derived from one clean still; chaining from the previous last frame
  passes defects on. Say which side of a vehicle is seen and which way it drives, or it may
  appear to reverse.
- **Video to anime:** Wan 2.1 VACE 1.3B guided by edge drawings of each clip, then flat colour
  and ink lines added with ffmpeg. 320x576, 33 frames, about 130 s a clip. At 480x832 the
  decoder needed about 24 GB and the machine thrashed. The look is semi-realistic rather than
  true anime, with occasional artifacts. Close the image engine first or it runs out of memory.
- **Voice:** VoxCPM2 8-bit speaks Indonesian and English, follows a style instruction and can
  clone a reference take; 10 to 35 s a sentence, peak 6.5 GB.

- **Anime film from words:** the same 15 scenes drawn as anime from one anchor, then animated.
  Far better than redrawing the video; see the [README](../README.md) for both films.

## Not done

- Your own music, logo, brand colour and font in ads; more camera motions.
- Story video and video-to-anime in the web page.
- Product cut-out tried on one product only.
- HTTP range requests for video (Safari and the desktop window may need them; not checked).
- Cutter and voice inside the desktop bundle; signing and notarisation; clean-account install.
- Linux and Windows (see [HARDWARE.md](../docs/HARDWARE.md)).
- ~~A license file.~~ MIT was added later the same day.

## Lessons

- One model at a time on 16 GB. An idle engine holds 3 to 7 GB.
- Keeping a real product exact means compositing your own photo, never regenerating it.
- A video model has no physics. Prompt rules help steer; look at every result.
