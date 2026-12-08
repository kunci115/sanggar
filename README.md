# Sanggar

A local-first studio for images and short draft videos, in Rust. Everything runs on your Mac;
the inference engine is [stable-diffusion.cpp](https://github.com/leejet/stable-diffusion.cpp)
(`sd-server`, tested at commit `da1c031`), run as a separate process.

## Run

```sh
cargo build --release
target/release/sanggar serve --engine /path/to/sd-server --open
```

Models download on first use into `~/Library/Application Support/Sanggar/models`
(images 6.7 GB; draft video another 4.8 GB; animating a picture another 3.8 GB, sharing the text
encoder with draft video), resumably and checked against their SHA-256.
Put image LoRAs (`.safetensors`, real files, not links) in `models/loras`. Style LoRAs usually
need their trigger words in the prompt.

Desktop application with the engine inside: `desktop/build.sh /folder/with/sd-server`.

## For assistants (MCP)

With the studio running, add the stdio server `sanggar mcp`. Tools: `generate_image`,
`get_job`, `cancel_job`.

## HTTP API

Loopback only. Port and token are in `api.json` in the data folder; send
`Authorization: Bearer <token>`.

| Call | Does |
| --- | --- |
| `POST /api/jobs` | `prompt`; optional `width`, `height`, `steps`, `seed`, `frames` (video; with `init_job` or `init_image` the picture is animated), `init_job` or `init_image`, `mask_image`, `strength`, `loras` |
| `GET /api/jobs`, `GET /api/jobs/{id}` | state and progress |
| `GET /api/jobs/{id}/image` | the PNG or WebM |
| `POST /api/jobs/{id}/cancel` | cancel |
| `GET /api/loras`, `GET /api/status`, `POST /api/estimate` | |

## Develop

```sh
git config core.hooksPath .githooks   # once per clone
scripts/check.sh
```

Rules: [CLAUDE.md](CLAUDE.md). Design, measurements and limits:
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).
