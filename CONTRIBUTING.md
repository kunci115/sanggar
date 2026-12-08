# Contributing

Help is most useful on machines we do not have: NVIDIA on Linux or Windows, and Macs with more
memory. Start with [docs/HARDWARE.md](docs/HARDWARE.md) and the newest file in
[checkpoints](checkpoints/README.md).

## Set up

```sh
git clone https://github.com/kunci115/sanggar.git
cd sanggar
git config core.hooksPath .githooks   # once per clone
scripts/check.sh                      # format, lint, complexity notes, tests
```

Tests need neither a model nor the engine. One test in `crates/app/src/system.rs` reads macOS
facts and will fail elsewhere until that file is ported.

## Rules, enforced by the hooks

- **Test first.** Commit the failing test as `test(red): ...`, then make it pass.
- **Every function states its cost** under `/// # Complexity`, saying what `n` is.
- **No `unsafe`, `unwrap`, `expect`, `panic!` or indexing** outside tests.
- **Conventional commits**, subject up to 72 characters.

[CLAUDE.md](CLAUDE.md) has the full list.

## Good places to start

| Task | Where |
| --- | --- |
| Build on Linux | the table "What a port needs" in HARDWARE.md |
| A cutter for Linux and Windows | `helpers/vision`, `crates/app/src/tools.rs` |
| Voice without MLX | `helpers/tts/speak.py` |
| A better anime-from-video path | see the checkpoint's experiments |
| Own music, logo and brand colours in ads | `crates/ad`, `crates/app/src/ads.rs` |

## Adding or swapping a model

1. Add a manifest in `crates/models/manifests/` (file names, URLs, sizes, SHA-256) and name it
   in `crates/models/src/manifest.rs`.
2. Add its `sd-server` arguments in `crates/engine/src/profile.rs`.
3. Wire it in `crates/cli/src/lib.rs`. There are three engine slots today (still, video,
   animate), chosen in `crates/engine/src/router.rs`; a fourth kind needs a new `Kind`.
4. Adjust the limits for sizes and frames in `crates/core/src/job.rs`.
5. State the model's license in your pull request.

Choosing models by machine at run time does not exist yet and would be a welcome change.

## Reporting a benchmark

Include: machine, GPU and memory; operating system; engine commit and backend; model files and
quantisation; size, frames and steps; seconds (cold and warm); peak memory; and the picture or
clip itself. Say what failed, too.

## License

Sanggar is [MIT](LICENSE) licensed, and contributions are accepted under the same terms.

## Before opening a pull request

Run `scripts/check.sh`. Say what you verified for real and what only the tests cover. Do not
commit models, outputs, or photos you do not have the right to publish.
