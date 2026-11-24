# Bible lookup and navigation

Code: `src-tauri/src/bible.rs` (unit-tested). Endpoints: `GET /api/bible` (translation, books with verse count per chapter),
`GET /api/bible/lookup?q=…` (resolve a typed reference). WebSocket command: `{cmd:"show_verse", book, chapter, verse}`.

## Typed references

Accepted: `gv 3 16`, `GV 3:16-18`, `john 3 16`, `giovanni 3`, `1 gv 4 7`, `sal 23`, `giov 3 1`.

Parsing: fold (lowercase, strip accents), split on spaces `:` `.` `,`. Up to two numeric tokens from the end are
chapter and verse (verse may be a range `16-18`); everything before is the book name with spaces removed (`1 gv` → `1gv`).
Missing chapter → 1, missing verse → 1.

Book resolution, in order:
1. Exact alias match: CEI-style Italian abbreviations plus common English ones (`ALIASES` table, indexed by book number).
   Note Italian `gn` would be ambiguous in CEI usage, so Genesi is `gen`/`gn`/`ge` and Giona is `gio`/`jon`.
2. Unique prefix of the folded Italian name from the file or the English name (`giov` → Giovanni, `john` → Giovanni).
   Two or more matches → "ambiguo" error.

Errors are human-readable Italian strings shown under the input (e.g. "Giovanni 3 ha 36 versetti").

## Navigation

One verse per slide; the whole chapter is loaded with the chosen verse on air.
Next past the last verse continues into the next chapter, crossing into the next book; Prev before verse 1 goes to the
previous chapter's last verse (`BTreeMap` range over `(book, chapter)`). At the end of Revelation Next stays put.
Slides carry a `reference` ("Giovanni 3:16") that the projector shows under the verse.

Not done yet: splitting very long verses across slides (PLAN.md M1).
