# Performance

The limits are in CLAUDE.md (Requirements → Performance). Method: measure against them, and optimise only what fails.

Checking on another PC, step by step: [perf-laptop-check.md](perf-laptop-check.md).

## Running the checks (Linux, Wayland)
`node tools/perf/run.mjs` — synthetic data and a throwaway core; the real library is not touched. One PASS/FAIL line per
limit, exit code 1 on any FAIL, report in `tools/perf/report-<host>.txt` (gitignored). `PERF_TESTS=fade,pdf` runs a
subset; `PERF_DMABUF=1` turns GPU compositing on; `PERF_SERVICE_MIN=120 PERF_TESTS=search,service` is the two-hour service.
- Needs: rust, node ≥ 22, python-gobject, webkit2gtk-4.1, gst-libav, gst-plugins-good and -bad, imagemagick, ffmpeg,
  qpdf, sqlite; ~1 GB disk. Full-screen windows open and video plays with sound for ~10 minutes: don't touch them.
- Videos need a visible window. With a fade two PDF canvases are on the page: wait for a new one.
- `cargo test --release bench_library -- --ignored --nocapture`: backend timings on 8000 songs.

## Results (2026-12-14, dev PC: Ryzen 5 3600, 2560x1440, DMABUF off): 31 pass, 0 fail
Worst values: click 60 ms (long chapter 129), search 191 ms, fade ≥ 16 frames, PDF first page 1.0 s and next 0.5 s,
whole app 2.4 GB (**close to the 2.5 GB limit, and an estimate**: projector peak + operator alone + core).

**Not checked**: Windows (what the church runs), the two-hour service, the phone over Wi-Fi, this code on the slower
laptop. See [manual-checks.md](manual-checks.md).

## What was fixed, and why
| Problem | Effect | Fix |
|---|---|---|
| A merge holds the database for ~1 s | song pick waited 1.4 s | read-only second connection |
| Every message replaced the whole live state | sync progress kept restarting the PDF draw-ahead | apply changed fields only |
| Live blur filter; background rescaled every fade frame (CPU compositing) | 3–10 frames per fade | drawn once at window size |
| PDF canvases kept their pixels until garbage collection | memory | emptied when off screen |
| Unbounded held-edits list, huge uploads | waste on every message and screen | first 30 + count; 4K cap |

## Known limits
- **DMABUF stays off** (`main.rs`): with it on, fades are smooth but video showed no picture on the dev PC, and on the
  7 GB laptop a heavy PDF ran the whole machine out of memory (integrated GPU; `MemoryMax` doesn't cover it, and the
  kernel killed the sync tool).
- **4K video** (40 Mbit) doesn't play in real time: not supported.
- **PDF Next ~0.5 s after a page appears** draws the page twice (~250 ms, within limits). Waiting for the drawing ahead
  was tried and gained nothing.
- WebKitGTK has no canvas `filter`, and `requestVideoFrameCallback` counts nothing.

## Traps in drawing backgrounds ahead
- **Installed app only**: the page and the core are different origins there. The `<img>` loads a picture without CORS
  headers and it is cached as `immutable`, so a later CORS read of the same URL fails. The drawing ahead uses
  `?bake`. The UI checks and the perf runner serve both from one origin and can't see this.
- A canvas keeps one frame: animated pictures (GIF, APNG, animated WebP) are neither drawn ahead nor scaled on upload.
- A drawn picture's URL is revoked only when no screen holds it.

