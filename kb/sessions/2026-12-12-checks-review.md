# 2026-12-12: reviewing the automated checks

Reviewed `tools/check-requirements.mjs` for checks that could not fail, then fixed them and added CI.

Learned:
- Two checks passed by accident: they searched the whole live state for the song title / translation name, which the synthetic lyrics and verse text also contain. Assert on `slides[index].reference` instead. Proven by blanking the reference in `live.rs`: the old check still passed, the new one fails.
- Fixed sleeps after a WebSocket command were replaced by waiting for the next state message (`send`), and the sync rounds by polling until B holds everything (`until`).
- A failed daily backup is still written to the sync log, as a round with `error: "Backup non riuscito: …"` and nothing pushed or applied. "No sync ran" means exactly that, not an empty log.
- Easy way to make a backup fail: put a plain file where `<app data dir>/backups` should be.

Still open (testable headless, not yet covered): two-way sync with edits, deletes and conflicts; themes/colours/defaults sync; song search over HTTP; import adds only missing songs; restore content + backup-first; rotation with a changed N; startup on the theme background; the rest of the phone commands; PDF/video not-found and Close.
