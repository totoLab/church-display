# 2026-12-11: scripted requirements check

Continued the UX audit (kb/ux-audit-2026-12.md, step 5). Added `tools/check-requirements.mjs`: 39 end-to-end checks against two throwaway headless cores, all passing.

Learned:
- The debug binary was older than the Rust sources; `cargo build` before any headless check, or you test stale code.
- The library is `<app data dir>/library.sqlite`. The sync folder lives in its `meta` table (`sync_folder`), so a script can enable sync without the native folder dialog: start once, stop, write the key, start again.
- Bible word search: a query one edit away from a word's prefix (`isericord` → `misericordia`) is a typo match, not an inside-word match. Test "no inside-word matches" with a suffix far from any prefix (`cordia`).
- `/api/bible/lookup` answers 422 with `{error, verses}` when the text isn't a reference: that's the word search, not a failure.

Still open: the UI-only requirements listed in the audit page, steps 6–7.
