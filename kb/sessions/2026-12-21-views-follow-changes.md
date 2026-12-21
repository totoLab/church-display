# 2026-12-21 — Views follow changes made elsewhere

Same family as the Bible-switch fixes: a view that kept showing an old state after the library changed elsewhere
(sync, a backup restore, a version brought back from history, another window).
- A song in preview kept its old text; a click put the new version on air (or nothing, silently, if deleted).
  `reloadPreview` in live.svelte.js lays a song or chapter preview out again on every `live.library` bump (operator
  and phone), on the slide picked; a deleted song closes it. A pick made meanwhile wins (`previewSeq` unchanged).
- The song editor only loaded a song when another was opened, so the next save (or autosave) overwrote a newer
  version or brought a deleted song back. It now keeps `server`, the song exactly as the core last gave it (load or
  its own save; comparing the text doesn't work, the core trims what it saves): a different one means elsewhere. No
  unsaved edits: reload (a deleted song shows its banner). Unsaved edits: a warning, the typing stays.
Checked and fine: Settings (adopts sync changes unless unsaved, saves are rebased), the song list, the documents list,
the logo pickers, a song on air after an edit (keeps its slides on purpose, «Aggiorna» refreshes them).
Tests: preview.spec.js «a song in preview follows edits made elsewhere…», operator-ui.spec.js «song editor: a change
made elsewhere…» and «…deleted elsewhere…».
Gotcha: tools/i18n-check.mjs misreads a key with `word:` inside a double-quoted string; reword it.
