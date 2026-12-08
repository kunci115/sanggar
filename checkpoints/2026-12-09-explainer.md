# 2026-12-09: Explainer videos drawn from code

Hardware: Apple M5, 16 GB.

## What exists

- Home card **Explainer**: words, then look, sound and video.
- Templates `weight` and `number` (`crates/core/src/explain.rs`), painted with `resvg`.
- `helpers/tts/speak.py` accepts `> line` input and writes each line's start and end.

## Verified

- A 15.3 s Indonesian `weight` film made from the web with the real voice in 17.8 s,
  frames looked at, sound level measured (not listened to).
- `number` films with Japanese (voiced, not listened to) and Arabic (silent) text.

## Tests only

- 1080p, the beat underneath, the English example through the web.

## Known limits

- Word timing comes from Whisper large v3 turbo when installed (added the same day);
  without it, and in the still preview, timing inside a line is estimated.
- The ring of `number` only reads ASCII digits followed by `%`.
- Two templates; no script writing from a topic; no 3D style.

## Next, not started

- More templates; drafting lines from a topic with a local language model; a 3D trial.
