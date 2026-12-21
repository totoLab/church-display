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

Settings → Loghi read the active logo from its own copy of the settings, which a phone's pick doesn't refresh
(`settings_changed` bumps `library` only for songbook colours): «In uso» stayed on the old logo, and deleting the logo
it believed in use set the active logo to none, which the rebased save then applied over the phone's pick. «In uso»
now reads `live.active_logo`, and deleting a logo never touches the active one (a dangling id shows as no logo, as
after sync). Test: settings.spec.js «Loghi: «In uso» follows a logo picked elsewhere…».

## How to find this kind of bug
For every place that holds a copy of some state (picker, list, preview, editor, settings form):
1. Where does the real value live? (core live state, library, per-PC settings)
2. Who else can change it? (a phone, another PC by sync, a backup restore, history, another part of the same window)
3. Does this copy hear about it? (reads `live.*` directly, or reloads on `live.library` / `live.docs`) If not, stale.
4. Is the stale copy acted on? Looking wrong is minor; a click, a save (rebased: a field changed from the stale base
   wins) or a switch made from it overwrites the newer value, which is the real bug.
