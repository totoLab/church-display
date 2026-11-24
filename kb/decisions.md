# Decision log

Newest first. One line of decision, one line of why.

## 2026-11-24

- **Library in SQLite; the `changes` table is the source of truth** (one row per song change, HLC-stamped; `songs` + FTS5 are a
  view of the latest change). Why: PLAN.md "Sync": last edit wins and edit history come from the same log that sync will exchange.
- **Song search matches word prefixes (FTS5), not substrings; numbers match exactly.** Why: indexed search; people type words from the start.
- **First run imports `samples/` only when the library is empty.** Why: re-importing on every start would overwrite edits.
- **Bibles are stored in SQLite but outside the change log.** Why: imported files, read-only; sync will upload them as blobs.

- **innari.it integration is on the future plan** (PLAN.md "Later"). Its public pages describe a master/follower sync and built-in
  projection but no API or file format, so scope and access are open questions. Why: user request; we don't design an
  integration against an undocumented system.

- **Operator columns are resizable** (drag the dividers or focus one and use ←/→; widths remembered in `localStorage`,
  separate left width for Songs and Bible; middle column never below 340 px).
  Why: user request; the Bible pickers need more room than the song list.
- **Songs inside a songbook are ordered by song number**; unnumbered songs (`ID: -1`) last, alphabetical.
  Why: people find hymns by number.
- **Song numbers come from the song-level `ID` in VideoPsalm files.** Search accepts a number (`112` finds #112 in every songbook).
  Why: the user's older site (`proiettore`, `script.js`) shows `${song.ID}. ${song.Text}`. See [videopsalm-format.md](videopsalm-format.md).
- **Songbooks are expandable toggles with their songs underneath**; search keeps the same grouping (only matching songs, groups open).
  Replaced filter chips. Why: user preference.
- **UI follows each client's own light/dark setting** (`prefers-color-scheme`), independently on PC and each phone.
  The projector output stays black/white. Why: user request.
- **Slides always stack in one column** (no 2-column grid). Why: user request; reading order is clearer.
- **Phone "In onda" shows the whole song as a scrollable list** that follows the slide on air; controls pinned at the bottom.
  Why: the person at the phone must read every verse as they go.
- **Design before build.** The UI was designed on a canvas first, then implemented. See [ui-design.md](ui-design.md).
- **Monitor picker goes in Settings (M1)**; until then the output goes to the first monitor the operator window is not on.
- **`/api/debug` is a dev tool**: compiled only into debug builds (`#[cfg(debug_assertions)]`), never shipped.
  Why: it would expose window/monitor info to the whole LAN.
- **No forced light theme as a fix.** An earlier "force light colours" change was reverted as a workaround; the real cause
  of the unreadable UI was the output window covering the operator window plus a leaking global CSS rule
  (see [debugging.md](debugging.md)).
- **No real lyrics or Bible text in mockups, tests or this KB.** The samples are copyrighted (see `CLAUDE.md`).
