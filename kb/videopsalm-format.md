# VideoPsalm and Bible file formats

Parser: `src-tauri/src/import.rs`. Verified against the user's 5 songbooks (1,309 songs, 1,306 non-empty) and Bible.
The real files live in `samples/` (gitignored, copyrighted: never commit them or copy their text).

## Songbook (`*.json`)

Not real JSON. VideoPsalm writes "relaxed JSON":
- UTF-8 BOM, unquoted keys (`Text:"…"`), raw newlines and tabs inside strings, stray control characters (0x1F after accented letters).
- `relaxed_to_json` fixes it: strip control chars except `\n`, quote keys, escape newlines, then parse normally.

Shape:
```
Book  { Text: songbook name, Guid, Songs: [Song…] }
Song  { Guid, ID: song number, Text: title, VersionDate, Verses: [Verse…], Style?, Background? }
Verse { ID?: verse index, Tag?: section type, Text: lyrics with inline markup }
```
- Key order varies between songs (`Verses` can come before `Text`), so never parse with regexes that assume an order.
  The serde parser doesn't care.
- **Song `ID` is the song number in its songbook.** Inni di Lode runs 1–700, Grande è il Signore 1–315, Canta con noi 1–170.
  It can be `-1` (Altri.json: unnumbered songs) → we store 0 = "no number". Parse it as a signed integer:
  an unsigned field made serde reject the whole Altri.json file, silently dropping 52 songs (1,254 instead of 1,306 loaded).
- `ID` also appears on verses (verse index; the first verse often has none). Don't confuse the two:
  a key count over the file mixes them, which is how the song number was first missed.
- `Tag`: missing = verse, `1` = chorus. `2, 3, 4, 6, 7, 9` are other section types (meaning still unconfirmed, PLAN.md).
  Display labels: verses `S1, S2…` (counted), chorus `Rit.`, others `T<n>`.
- Inline markup `<s…> <c…> <k…> <f…> <b> <i> <u>` (size, colour, stroke, font, bold, italic, underline) is stripped; our theme decides the look.
- Verses are already in display order (choruses repeated inline): import as-is.
- Some chorus texts begin with the word "Coro:" inside the lyrics, so it shows alongside the `Rit.` label. Left as-is for now.
- Per-song/per-verse `Style`, `Background` are ignored. No author/copyright fields in practice.
- Empty placeholder songs exist (3 in total) and are skipped.

Songbook names as stored in the files: Canta con noi (172), Cantici vari (52, file `Altri.json`), Grande è il Signore (315),
Inni di Lode (700), RCYouth (67).

Reference implementation: the user's earlier web viewer `self-hosted-websites/proiezione.antolab.xyz/html/proiettore/script.js`
does the same relaxed-JSON fix-up with regexes and lists songs as `${song.ID}. ${song.Text}`.

## Bible (`bible.json`)

Plain JSON, not VideoPsalm: `{ translation, verses: [[book_no, book_name, chapter, verse, text], …] }`.
66 books, 31,105 verses, already sorted. The user's file is the Nuova Riveduta 2006 (copyrighted; the app only loads it locally).
Book names come from the file (Italian here); see [bible-lookup.md](bible-lookup.md) for abbreviations.

## Tests

- `cargo test` runs synthetic fixtures (relaxed JSON quirks, song `ID` incl. `-1`, Bible parsing, lookup, chapter navigation).
- `cargo test -- --ignored` runs against the real `samples/` and asserts 1,306 songs and 31,105 verses.
  Run it after any parser change: it is what would have caught the `-1` bug.
