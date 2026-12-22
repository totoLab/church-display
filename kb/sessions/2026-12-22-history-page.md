# 2026-12-22: Cronologia, one page for recent changes

- Started from two unmerged branches (history panel in Tema per contenuto and Loghi, undo buttons in the sync log). The review
  found the placement confusing and undo unsafe: it went back one autosave only, and on a fresh PC undoing the defaults cleared
  colours and logos everywhere.
- Three clickable mock-ups; the user picked a page of its own (see decisions.md). Code: `src/History.svelte`, `src-tauri/src/db/recent.rs`.
- Trap (caught by a test): "back to a value it already had" also matched a deleted song with the time before it was added, so
  deletions vanished from the list.
- The toast's «Annulla» is "Undo" in English, but that key means "Cancel" in en.js: `History.svelte` picks the word by `lang`.
- Added on request: a click on a row opens the difference (`ChangeDiff.svelte`). A new theme setting needs a line in its `FIELDS`, or a change to it shows only in the previews.
