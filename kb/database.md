# Library database (SQLite)

Code: `src-tauri/src/db.rs`. File: `<app data dir>/library.sqlite` (Linux: `~/.local/share/org.churchdisplay.app/`).
Debug builds use `org.churchdisplay.app-dev/` instead (identifier changed in `main()`), so dev never touches the installed
app's library or sync folder. Don't pick the production sync folder in dev.
Uses `rusqlite` with the `bundled` feature, so SQLite (with FTS5) is compiled in and no system library is needed on Windows.

## Tables
- `changes`: the source of truth and the edit history. One row per change to a song: full song JSON, or `NULL` = deleted.
  Never updated or deleted; undo ("restore") appends the old version as a new change.
- `songs` + `songs_fts`: a materialized view of the latest change per song. `record()` refreshes one song after each change.
- `bible_verses` + `meta.bible` (active translation): Bibles are imported files, not part of the change log.
- `meta.machine`: random id of this PC (`randomblob(8)`), created on first open. Used in HLCs and, later, the sync log file name.

## Hybrid logical clock (HLC)
Format `'<ms:13 digits>.<counter:5 digits>.<machine>'`, so plain string order = causal order, and the machine id breaks ties.
`tick()` never goes behind the wall clock and is always after everything issued or seen; `merge()` advances the clock
past incoming changes, so an edit made after a sync always wins over what was synced. On open, the clock resumes from `max(hlc)`.
Last edit wins = `max(hlc)` per song. Merging is idempotent (`INSERT OR IGNORE` on the HLC primary key).

## Search (FTS5)
- Tokenizer `unicode61 remove_diacritics 2`: accent- and case-insensitive; typographic apostrophes split words (`l’amore` → `l`, `amore`).
- Columns `title, body, number`. Each typed word becomes `"word"*` (prefix match); pure digits become `"12"` (exact, so `1` doesn't find 10–19).
  Words are always quoted, so FTS syntax typed by the user (`"`, `*`, `:`) can't break a query.
- Title-first ranking: a second `MATCH '{title number} : (…)'` subquery; then library order (songbook, numbered by number, unnumbered last).
- Exact (word-prefix) matches come first. With fewer than 8 of them, `search` appends, in this order: (1) matches inside words from `songs_tri`
  (trigram, `remove_diacritics 1`, same rowids as `songs_fts`; only when every word has ≥ 3 letters and none is a number; title matches first), then
  (2) typo matches: each word of ≥ 4 letters also matches any indexed word (read from the `songs_vocab` fts5vocab table) within 1 edit (2 from 7 letters; swapping two neighbours is 1),
  in titles and lyrics. The last word, from 5 letters, is also compared with the start of longer words (still being typed;
  at 4 letters `lont` would match `mont…`). Numbers stay exact. `songs_tri` is filled once on open for older libraries and kept in step in `apply_song`/reset.
- Bible book names: if no alias or prefix matches, a name of ≥ 4 letters within the same tolerance of a book (whole name or its start) is accepted if one book is closer than all others (`genisi` → Genesi, `giovani` → Giovanni, not 1 Giovanni); a tie says «è ambiguo».
- Verse search (`BibleIndex::search`): when `/api/bible/lookup` can't read a reference, its error answer carries `verses` with the typed words
  (prefixes, then typos; no in-word matching). A scan of the in-memory verses, ~100 ms in release on a whole Bible, ~1 s in debug builds.
- `bible::distance` / `tolerance` / `typo` are the shared edit-distance helpers.

## Song editor API (see `main.rs`)
- `GET /api/songs/{id}` → `{song, history:[{hlc, mine, song}]}`; `song` is `null` for a deleted song (history still there).
- `POST /api/songs` saves a whole song (`id: ""` = new, gets a random 32-hex id). `Song::validated` trims, drops empty
  sections, fills missing labels (`S1`…) and rejects a missing title/songbook or no text (Italian error, shown in the editor).
- `POST /api/songs/{id}/delete`, `POST /api/songs/{id}/restore {hlc}`, `GET /api/songs/deleted` (latest change is a deletion;
  listed as the version just before it).
- Every change bumps `library` in the live state, so all clients reload their song lists. What is on air never changes on save:
  the operator clicks **Aggiorna lo schermo** in the editor (only shown for the song on air) (`show_song` with `keep: true` stays on the same slide, clamped).
- Lock order: `live` before `db`. `Core::song_changed` must be called with the `db` lock released.

## First run
A new library starts empty: no songs, no Bible, stock themes. It gets everything by picking the sync folder.
There used to be an automatic import from `samples/` (`$CHURCHDISPLAY_SONGS`); it was removed on 2026-11-28 because it
was dangerous: `save_song` logs every new song as an edit made *now*, and song ids are VideoPsalm GUIDs (the same on
every PC), so a fresh PC that found the songbooks would, after its first sync, replace every other PC's corrections
with the original lyrics ("last edit wins"). The import code stays (`first_run_import`, parsers, `Db::import_songs`) for future imports; only the
automatic call at startup was removed.
Rule for the future import screen: only add songs (and songbooks) the library doesn't have; never log over existing ids.

## Startup time (debug build, 1,306 songs + 31,105 verses)
Import of the samples (when there was one) ≈ 1.3 s; normal start ≈ 250 ms. Logged as `library ready in …` on every start.
Release build not measured yet.

## Pitfalls
- `rusqlite` 0.39 has no `ToSql`/`FromSql` for `usize`: go through `i64`.
- Debugging with `tauri dev` running: it rebuilds on save and opens the dev `library.sqlite`, and holds port 7778. A second instance
  still opens the DB (WAL allows it) but its web server panics on the busy port. For a clean first-run test, point
  `XDG_DATA_HOME` at a temporary folder and delete it afterwards.
