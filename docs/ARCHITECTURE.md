# Architecture and roadmap

## Shape

Tauri 2 UI -> Rust core (tokio) -> `sd-server` child process over loopback HTTP.
The engine is a sidecar, not FFI: its crash or out-of-memory kill must not take the queue with it.

| Crate | Holds | Status |
| --- | --- | --- |
| `sanggar-core` | job state machine, queue | done, in memory only |
| `sanggar-engine` | `Backend` trait, supervisor, `sd-server` client | done for images |
| `sanggar-cli` | headless generation | spike |
| `governor` | memory budget, preflight, watchdog | planned |
| `models` | manifests, downloader | planned |
| `store` | SQLite (WAL) | planned |
| `api` | local HTTP and MCP | planned |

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

## Known limits

- If the application itself is killed with `SIGKILL`, the engine is left running.
- Two-pass video sampling restarts its step count; the second pass is currently not shown.
- The engine gives no failure cause, so a failed generation counts as an engine fault.
- Two instances on one database would requeue each other's running job.
- The HTTP client is blocking (`ureq`) on the runner's thread; tokio arrives with the UI.

## Roadmap

0. Spike (weeks 1-2): drive `sd-server`, survive killing it mid-job, stable 1024.
1. Image alpha on macOS.
2. LoRA, editing, upscaling, API and MCP.
3. Video, only if a ~3 s 480p clip finishes in under 15 minutes on 16 GB.
4. Windows with NVIDIA.
