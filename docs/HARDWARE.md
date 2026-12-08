# Hardware and quality tiers

**Only one machine has been measured: an Apple M5 with 16 GB.** Everything said about other
machines is a starting point for contributors, taken from model cards read on 2026-12-08, and
has not been run with Sanggar.

## Where Sanggar runs today

| Platform | State |
| --- | --- |
| macOS, Apple silicon | works; measured on M5 16 GB |
| Linux with NVIDIA | never built; known gaps below |
| Windows with NVIDIA | does not compile yet; known gaps below |

The engine, [stable-diffusion.cpp](https://github.com/leejet/stable-diffusion.cpp), runs on
CUDA, Vulkan, Metal, OpenCL, SYCL and CPU. The gaps are in Sanggar's own code.

## Quality tiers

| Tier | Meant for | Images | Video | Needs |
| --- | --- | --- | --- | --- |
| Draft | trying ideas | Z-Image Turbo Q4, 512 px | Wan 2.1 1.3B Q4, 832x480, 16 fps | Mac 16 GB (measured) |
| Standard | social posts | Z-Image Turbo Q4, 1024 px | Wan 2.2 TI2V 5B Q4, up to 1280x704, 24 fps, from a still | Mac 16 GB (measured) |
| High | best open models | see below | see below | NVIDIA 24 to 32 GB (untested) |

"1080p" downloads are enlargements of these sizes, not native 1080p.

## Mac

Measured on M5 16 GB:

| Job | Time |
| --- | --- |
| Image 512x512, engine warm | about 29 s |
| Image 1024x1024 | 124 to 155 s |
| Draft video 832x480, 49 frames | 255 to 270 s |
| Animation 832x480, 49 frames | 96 to 99 s |
| Animation 1280x704, 49 frames | 253 to 256 s |

Limits met at 16 GB: one model at a time; close heavy applications; the video-to-anime
experiment had to stay at 320x576.

With 32 GB or more (untested): less swapping, and larger quantisations (Q8) of the same models
are worth trying. Do not assume it gets faster; the GPU sets the speed.

## NVIDIA, for example RTX 5090 (32 GB), untested

Candidates the engine lists as supported. None is wired into Sanggar yet.

| Use | Candidate | License | Memory stated by its authors |
| --- | --- | --- | --- |
| Image, fast | [Z-Image Turbo](https://huggingface.co/Tongyi-MAI/Z-Image-Turbo) (already used) | Apache 2.0 | fits 16 GB |
| Image and editing | [FLUX.2 klein 4B](https://huggingface.co/black-forest-labs/FLUX.2-klein-4B) | Apache 2.0 (the 9B is non-commercial) | about 13 GB |
| Image with text in it | [Qwen-Image-2512](https://huggingface.co/Qwen/Qwen-Image-2512) | Apache 2.0 | not stated |
| Video, permissive | [Wan 2.2 TI2V 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B) at higher precision | Apache 2.0 | 24 GB with their own code |
| Video, higher quality | [Wan 2.2 I2V A14B](https://huggingface.co/Wan-AI/Wan2.2-I2V-A14B), quantised | Apache 2.0 | 80 GB with their own code; on 32 GB only quantised, unproven here |
| Video with sound | [LTX-2.3](https://huggingface.co/Lightricks/LTX-2.3) (the engine also lists LTX-2.5) | LTX community license, read it before commercial use | not stated |

Suggested first experiment for a 24 to 32 GB card: FLUX.2 klein 4B for stills and Wan 2.2 14B
quantised for animation, then compare with LTX. Report numbers as described in
[CONTRIBUTING.md](../CONTRIBUTING.md).

For 8 to 12 GB cards, the Draft and Standard tiers are the ones to try.

## What a port needs

| Part | Today | Linux | Windows |
| --- | --- | --- | --- |
| Engine | Metal build | CUDA or Vulkan build | CUDA or Vulkan build |
| Memory facts (`crates/app/src/system.rs`) | `sysctl`, `memory_pressure` | read `/proc/meminfo` | system API or a crate |
| Data folder (`crates/cli/src/lib.rs`) | `~/Library/Application Support` | set `SANGGAR_HOME` or add XDG | `%APPDATA%` |
| `--open` (`crates/cli/src/main.rs`) | `/usr/bin/open` | `xdg-open` | `start` |
| Server token and file mode (`crates/api/src/server.rs`) | Unix only | works | needs a replacement, does not compile |
| ffmpeg lookup (`crates/app/src/tools.rs`) | Homebrew paths | set `SANGGAR_FFMPEG` | set `SANGGAR_FFMPEG` |
| Product cut-out (`helpers/vision`) | Apple Vision | needs another cutter with the same command line | same |
| Voice (`helpers/tts`) | MLX | needs a PyTorch version of `speak.py` | same |
| Video memory | shared with system memory | GPU memory differs from system memory; the planner assumes one pool | same |
