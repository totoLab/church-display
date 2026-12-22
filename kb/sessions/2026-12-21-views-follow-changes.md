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

## Full sweep with the four questions
Every copy in src/ checked. The core side holds: saves, imports, Bible switches, sync rounds, a backup restore and the
"discard and resync" path all bump `library` (documents: `docs`) and broadcast. A local settings save bumps `library`
only for songbook colours, so a view that reads settings from its own fetch must also reload on its own trigger (the
operator's theme picker reloads when Settings closes).
Found and fixed:
- Bible box (PC and phone): what was typed wasn't looked up again when another Bible became active elsewhere, so Enter
  showed a hit from the old translation's list (the verse might not have the words). The lookup effect reads
  `live.library`. Test: preview.spec.js «typed words are searched again…».
- Settings → Temi eliminati and Cronologia were fetched once: after another PC brought a theme back and edited it,
  «Ripristina» from the stale list put the old version over those edits. They are fetched again on a `library` bump,
  with the songbook list (Tema per contenuto; only looked wrong). Test: settings.spec.js «Temi eliminati follows…».
- Settings → Importa: the "new / already present" counts of a chosen songbook file are counted again on a `library`
  bump, so the button says what will really be added (the core always skipped present songs: it only looked wrong).
  Test: settings.spec.js «Importa: the counts follow…».
Not a copy: a document in preview shows plain page thumbnails, not its layout or margins, so nothing there goes stale.
