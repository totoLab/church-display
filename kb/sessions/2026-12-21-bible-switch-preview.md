# 2026-12-21 — Switching the Bible with preview on

Asked: changing the Bible should work like changing chapter when preview is on.
Before: the dropdown switched the active translation and the core reloaded the verse on air in it (`bible_changed`).
Now: BiblePanel posts `keep_air: true` when it has `onpreview`; the core still switches the active Bible (global,
synced) but skips reloading the on-air chapter, and answers `air: { book, chapter, verse }`. The panel then previews
its picked chapter (`sel`), or else the on-air one: the subtitle (translation) differs, so `isOnAir` is false and the
preview shows. A slide click sends `show_verse`, which loads with the new active Bible.
Test: `tests/ui/preview.spec.js` «switching the Bible works like picking a chapter».
Phones are unchanged (their panel has no `onpreview`).
