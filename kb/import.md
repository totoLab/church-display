# Song and Bible import

Parsers are in `src-tauri/src/import.rs` (`song_file`, `any_bible`); the endpoints are `/api/import/songs` and
`/api/bibles`; the screen is `src/Import.svelte`.

- The format is told from the content, never the extension: OpenSong song files have none, `.pro` is both ChordPro and
  ProPresenter 7. Plain text is the last resort and needs a title line plus at least one more line.
- Songs: VideoPsalm, OpenLyrics, OpenLP `songs.sqlite`, OpenSong, ChordPro, plain / CCLI SongSelect text. Sent as
  base64 (SQLite is binary); SQLite is written to a temporary file to be opened.
- VideoPsalm songs keep their GUID. The others get a hash of format + songbook + title + lyrics, taken from the file
  (not the songbook typed in the preview), so re-importing under another name still says «già presenti».
- Preview rows are per songbook, not per file (one OpenLP database holds many; an OpenSong folder is hundreds).
- «Possible duplicate»: same songbook + number, or same title (accents/case aside) when either song is unnumbered.
- `split_text` is shared by `.txt` import and the editor's «Incolla tutto il testo» (`/api/split`).
- Bibles: JSON, getBible, Zefania XML, OpenLP `.sqlite`. Books past 66 are skipped and logged.
- Never log a `serde_json` error message for a song file: it can quote a lyric. Log line and column.
- Checked against real files on 2026-12-22 (`cargo test -- --ignored`, `parses_downloaded_samples`). To get them,
  clone into the gitignored `samples/import/`: `gitlab.com/openlp/openlp` (only `tests/resources`: OpenLP, OpenSong,
  OpenLyrics, VideoPsalm, ChordPro and ~20 unsupported formats, many with expected-result JSON),
  `github.com/openlyrics/openlyrics`, `github.com/ChordPro/chordpro`; in `zefania/`, the Italian Diodati Zefania XML.
- Found by the real files: OpenLP exports chords as `<tag name="c">[D]</tag>`; before 2.4 its database had no
  `songs_songbooks` (`songs.song_book_id` / `song_number`); ChordPro allows `{t Title}` without a colon.
- The plain-text fallback swallows other programs' files, so it refuses a «title» that is clearly a header (`#…`, `[…`,
  CSV, no letters) or a file holding RTF. A heuristic: Singing the Faith's and OpsPro's text exports still come in.
- Not read, on purpose: OSIS and OpenSong Bibles, SongSelect `.usr`, chords-over-lyrics `.crd` sheets.
