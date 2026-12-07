# Architecture and roadmap

## Shape

Tauri 2 UI -> Rust core (tokio) -> `sd-server` child process over loopback HTTP.
The engine is a sidecar, not FFI: its crash or out-of-memory kill must not take the queue with it.

| Crate | Holds | Status |
| --- | --- | --- |
| `sanggar-core` | job state machine, queue | in progress |
| `engine` | `EngineAdapter`, supervisor | planned |
| `governor` | memory budget, preflight, watchdog | planned |
| `models` | manifests, downloader | planned |
| `store` | SQLite (WAL) | planned |
| `api` | local HTTP and MCP | planned |

## Measured on an M5 16 GB (Z-Image Turbo Q4, 8 steps, `sd-cli` da1c031)

512x512: 44-45 s. 1024x1024: 136 s, then 274 s with swap nearly full (slowdown in sampling,
VAE decode unchanged at 10 s). On battery with other apps open: repeat in clean conditions.

## Roadmap

0. Spike (weeks 1-2): drive `sd-server`, survive killing it mid-job, stable 1024.
1. Image alpha on macOS.
2. LoRA, editing, upscaling, API and MCP.
3. Video, only if a ~3 s 480p clip finishes in under 15 minutes on 16 GB.
4. Windows with NVIDIA.
