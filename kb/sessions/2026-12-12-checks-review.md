# 2026-12-12: reviewing the automated checks

Reviewed `tools/check-requirements.mjs` for checks that could not fail, then fixed them and added CI.

Learned:
- Two checks passed by accident: they searched the whole live state for the song title / translation name, which the synthetic lyrics and verse text also contain. Assert on `slides[index].reference` instead. Proven by blanking the reference in `live.rs`: the old check still passed, the new one fails.
- Fixed sleeps after a WebSocket command were replaced by waiting for the next state message (`send`), and the sync rounds by polling until B holds everything (`until`).
- A failed daily backup is still written to the sync log, as a round with `error: "Backup non riuscito: …"` and nothing pushed or applied. "No sync ran" means exactly that, not an empty log.
- Easy way to make a backup fail: put a plain file where `<app data dir>/backups` should be.

Then added the remaining headless checks (73 in all, stable over six runs). Learned:
- Phones must be tested from the LAN address, not 127.0.0.1: the PC-only guard lets any loopback request through, so a loopback "phone" proves nothing about it. The script uses the first non-internal IPv4 and prints SKIP when there is none.
- Documents can't be linked over HTTP (native dialog or drop only); write `<app data dir>/docs/index.json` between two starts, with `path` pointing at a real file.
- Backup names have one-second resolution: wait >1 s between two backups in a script or they collide.
- Mutation-checked: removing the backup before a restore, and turning off the PC-only guard, each fail exactly one check.

Then PDF/video core checks (84 in all) and Playwright UI tests (24, `npm run test:ui`). Learned:
- The core only sniffs a document's first bytes (`%PDF-`, a WebM header), so stand-in files test the PDF/video live logic.
- In a debug build the core doesn't serve the pages; UI tests run Vite with `CD_CORE` pointing at the test core.
- Found and fixed a stale-transition bug in `Screen.svelte` (see kb/debugging.md, "A fade that ignores…"); the test fails without the fix.

Still open: rendering with real PDFs/videos, the real projector window, native dialogs, WebKitGTK/WebView2 themselves, a hallway test.
