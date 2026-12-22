# 2026-12-22: shortcuts moved to Alt

- Every Ctrl shortcut is now Alt (user's call: Ctrl ones broke text editing). Cmd is no longer accepted either.
- Windows reports AltGr as Ctrl+Alt, so `isMod` (`src/live.svelte.js`) requires Ctrl and Meta up.
- macOS (not targeted): Option changes `e.key` for letters and digits, so these shortcuts likely don't fire there.
