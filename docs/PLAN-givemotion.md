# What Sanggar takes from givemotion

[givemotion](https://github.com/givemotion/givemotion) (MIT) makes videos from HTML that an AI agent writes,
then lets the agent *look at its own result*. Sanggar makes footage with models, so we do not copy the
renderer. We take the habits around it. Read on 2026-12-10; their claims about judges and speed are theirs
and were not reproduced here.

| Idea of theirs | What it is | Sanggar version | State |
| --- | --- | --- | --- |
| `check` | finds dead stretches, empty first frame, cut-off text, with a fix for each | **Film check**: black or frozen stretches, empty start, slow cuts, loudness, each with a fix | building |
| `snapshot` / `review` | one contact sheet of key moments | **Contact sheet** of a finished film, one PNG | building |
| critic sub-agent | fresh eyes on the frames, not on the intent | feed the check and sheet to a local critic before the user watches | later |
| `analyze --compare` | cuts, pacing, colour of a reference video | compare a film's shot length with a reference clip | later |
| `--data` versions | one video, many copies with other names/numbers | one story, many languages or products | later |
| reused parts | only redo the 1-2 s that changed | keep clips by hash so editing one scene redraws one | later |
| direction block | decide look, type, motion before building | Look presets already do this; add a pacing preset | later |

Not taken: HTML render, Chrome, React-like templates. Text and logos are exact there because they are typeset;
ours are painted by models, so exact text stays in the caption layer.

## Order
1. Film check + contact sheet (pure parsing, testable without a model).
2. Shown on the Video step, with the fix written beside each problem.
3. Pacing preset from the check (fast cuts for shorts).
4. Critic pass, then versions.
