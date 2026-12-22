# 2026-12-21 — Switching the Bible with preview on

Asked: changing the Bible should work like changing chapter when preview is on.
Before: the dropdown switched the active translation and the core reloaded the verse on air in it (`bible_changed`).
Now: BiblePanel posts `keep_air: true` when it has `onpreview`; the core still switches the active Bible (global,
synced) but skips reloading the on-air chapter, and answers `air: { book, chapter, verse }`. The panel then previews
its picked chapter (`sel`), or else the on-air one: the subtitle (translation) differs, so `isOnAir` is false and the
preview shows. A slide click sends `show_verse`, which loads with the new active Bible.
Test: `tests/ui/preview.spec.js` «switching the Bible works like picking a chapter».
Phones are unchanged (their panel has no `onpreview`).

Follow-up bug: after the switch, going back (Esc / «Versetto in onda») left the picker on the new translation while
the old one was on air (the switch had already changed the active Bible). `closePreview` in Operator.svelte now
switches back to `live.subtitle` (keep_air) when the closed preview was a chapter in another translation.
Test: «going back from a Bible switch in preview puts the picker back on the translation on air».

Sweep for the same kind of mismatch (picker or list ≠ what is on air), all fixed with a failing test first:
- Phone: its own `closePreview` did not undo the switch. Now both share `leftPreview()` in live.svelte.js.
- Leaving through another preview (switch, open a song, Esc) did not undo it: the undo is now remembered per device
  (`switchedFrom`), not inferred from the preview being closed; any `show_*` sent clears it.
- The first fix compared translations, so a switch arriving by sync was undone too (and would sync back: ping-pong).
- Next/Prev past a chapter's end loaded the next chapter from the active Bible: the translation changed mid-reading.
  `Live.bible` now keeps the on-air Bible (core's active Bible became an `Arc`). Rust test.
- A chapter in preview stayed in the old translation when the Bible changed elsewhere; a click then put the new one on
  air. Operator and phone reload a Bible preview on `live.library`.
- After Esc, the book/chapter/verse pickers stayed on the previewed chapter. `live.chapter` is now sent and the panel
  goes back to it when `previewing` turns off.
