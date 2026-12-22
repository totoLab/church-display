# ChurchDisplay — Plan

Open-source church projection software: songs + Bible, live-first, phone remote,
library synced over the internet. Tauri (Rust core + web UI). Windows at church, Linux at home.

## Principles
- **Live-first, zero training.** No schedule. Search → click → it's on screen (or, with the optional per-PC preview, click → check → go live).
  Every action reachable in ≤ 2 clicks or one shortcut. Big, obvious Blank / Logo buttons.
- **One live state, many viewers.** The Rust core owns the live state. Operator window,
  projector, confidence monitor and phone remote are all clients of the same WebSocket.
- **Local-first.** Works fully offline; sync is background and never blocks a service.
- **Italian + English** UI from day one (simple JSON dictionaries).

## Architecture

```
┌──────────────── Rust core (Tauri) ────────────────┐
│ Library: SQLite + FTS5 (materialized view)        │
│ Change log (source of truth, = edit history)      │
│ Live state (current item, slide, blank/logo, bg)  │
│ HTTP + WebSocket server (axum) on LAN             │
│ Sync engine: log files ↔ shared folder            │
│ Importers: VideoPsalm, OpenLP                     │
└───────────────────────────────────────────────────┘
      ▲ WS            ▲ WS             ▲ WS          ▲ WS (LAN)
 Operator win    Projector win   Confidence win   Phone browser
 (Tauri)         (Tauri, fullscr) (Tauri, fullscr) (served by core)
```

- **Frontend:** Svelte + Vite, one codebase with routes `/operator`, `/output`, `/stage`, `/remote`.
  The phone remote is the same app served over HTTP — no second UI stack.
- **Output windows:** one Tauri webview per output, fullscreen on a chosen monitor.
  Text auto-fits with CSS; the look comes from the active global theme (see Data model).
- **Remote:** operator window shows a QR code with `http://<lan-ip>:<port>/remote`. A per-PC switch turns it off: the
  server still listens on 0.0.0.0 (the PC's own windows use 127.0.0.1) but refuses every non-loopback request.
  No PIN, per your choice. Anyone on the church wifi can open it; a PIN toggle can come later.

## Data model
- **Song:** id, title, author, copyright, sections `[{label: "V1"|"C"|…, lines}]`, order, tags.
- **Bible:** several translations stored, one active at a time (switchable). Translation → books → chapters → verses. Imported as files or downloaded (getBible, public domain), read-only, not edited.
- **Themes (global):** font, size, colours, text effects (weight, italic, caps, outline, shadow, alignment, vertical position,
  line/letter spacing, band behind the text), background (solid colour or image), image effects. Logos are a separate synced list with one active (see CLAUDE.md Requirements).
  Themes are global: a theme styles whole content, never a single slide or a single song.
  Each songbook and the Bible can have a default theme; showing a song from that songbook (or a verse) applies it automatically.
  Content without its own default uses the global default theme. The operator can still switch theme live; that changes what is on air
  but not the defaults.
  Image effects are light CSS-filter ones: blur, darken/brighten, colour tint (exact set to settle when built).
- **Settings:** output monitor, themes and their defaults (global, per songbook, Bible, Files = PDF and video), and more still to define (see Open decisions).

## Sync (shared folder, over the internet)
The user picks a folder that some other tool keeps in sync (Google Drive for desktop, NAS, Dropbox, Syncthing).
Each push writes a **new** file, never rewritten: `changes/<machine>-<last hlc>-<count>.jsonl`, one line per change
`{hlc, machine, kind, id, data | null}` (`kind` = song, theme, defaults or bible). Details: kb/sync.md.

- No two machines ever write the same file, and no file is ever rewritten, so cloud storage can't produce conflicted
  copies, and Drive never re-uploads a growing log. `count` tells a complete file from one still arriving.
- Merge = read the files not merged yet, keep the latest change per song/theme by hybrid logical clock (last edit wins).
- **Edit history is free**: the change log *is* the history. Restoring an old version (song or theme) logs it again as a new change; Settings → Cronologia lists recent changes from every PC and puts one item back the same way.
- Bibles, images and logos are uploaded as plain blobs (`assets/<sha256>`), referenced by hash.
- Themes and their defaults sync too, last edit wins with history, like songs. The output monitor stays per PC.
- No OAuth or cloud API in the app: it only reads and writes files in the folder, so any provider works and tests use a temp dir.
- Log compaction: each PC rewrites only its own files into one (latest per item + last 90 days) once it has more than 50; asset cleanup only if the folder gets big.
- Long offline (> 30 days without news from the other PCs: a reachable Drive mirror doesn't count) with unsent edits: they are held back, and when the others' edits arrive the PC asks to send them or discard them and resync from the folder.

### Backups (local, per PC)
A copy of this PC's library, so a bad sync or a mistaken bulk edit can be undone.
- **What:** `library.sqlite` only, written with SQLite's `VACUUM INTO` (a consistent copy even with WAL and the app
  running; no new dependency). Assets (`assets/<sha256>`) are never deleted, so the copy's hashes still resolve; documents
  (PDF/video) are files on the PC and are not copied. About 25 MB per copy today, 250 MB at the default 10.
- **Where:** `<app data>/backups/library-YYYY-MM-DD_HHMMSS[-manual|-restore].sqlite`, local time from SQLite's
  `strftime(…,'localtime')` (no date crate). Never in the sync folder.
- **When:** each `sync_loop` turn (startup, every 2 min, after a local change, "Sincronizza ora") first checks whether a
  backup file carries today's date; if not, it backs up, then syncs. The loop runs this even with sync off, so a PC
  without sync still gets its daily backup. "Already done today" is read from the file names: no extra state.
  Plus «Fai un backup ora» in the tab.
- **Backup failed = no sync:** the turn stops there, the header/Settings show "Backup non riuscito: …" (sync state
  `error`), it goes in the sync log, and the next turn retries. A full disk therefore stops sync until fixed; that is intended.
- **Rotation:** after each backup, keep the newest N files (`meta.backup_keep`, default 10, 1–100) and delete the rest.
  Manual and pre-restore backups count too. Lowering N trims at once.
- **Never together:** one `Mutex<()>` in the core, held by the sync loop for backup + round, by a manual backup and by a
  restore. A manual backup or restore during a round answers 409 "Sincronizzazione in corso"; buttons are disabled while
  the other job runs (`SyncState.busy`: `"sync" | "backup" | "restore" | null`, broadcast like `progress`).
- **Restore (only with sync off):** copying an old file over `library.sqlite` would not work: its `sync_pushed`/`sync_seen` are old, so the
  next sync merges every newer change again and they win. Instead, restore writes the backup's state as new edits:
  1. take a `-restore` backup of the current library (so the restore itself can be undone; fails = no restore);
  2. copy the chosen backup to a temp file and `Db::open` it (runs migrations, so older backups work; the original is not touched);
  3. songs: each song whose backup version differs from the live one is saved (`save_song`); live songs missing from the
     backup are deleted (`delete_song`, so they stay in "Canti eliminati");
  4. themes and defaults: the live settings with the backup's themes and defaults put in, via `save_settings` (it logs
     only what differs); per-PC settings (output monitor, startup screen, autosave…) stay as they are;
  5. Bibles: add those in the backup and missing here (if their asset file exists), delete extras, switch to the backup's
     active one, all logged;
  6. no sync is kicked: restore is **refused while sync is on** (409 "Per ripristinare un backup spegni prima la sincronizzazione";
     the button is disabled with a hint). Turning sync back on pushes the restored edits (newest HLC, so they win unless someone edited later).
  Per-PC state is never restored: machine id, sync folder, `sync_pushed`/`sync_seen`, sync log, documents. What is on air
  does not change (same as a save). The UI asks first ("Ripristinare il backup del 5/12 11:02? Le modifiche successive
  vanno in cronologia e arrivano anche agli altri PC.").
- **API:** `GET /api/backups` → `{keep, dir, list: [{name, at, size, kind: auto|manual|restore}]}`, `POST /api/backups`
  (manual), `POST /api/backups/keep {n}` (the webview's CORS allows only GET and POST), `POST /api/backups/{name}/restore` → counts `{songs, themes, bibles}`.
- **UI:** Settings tab «Backup» (Alt 7): list (date, size, kind) with «Ripristina» per row, «Fai un backup ora»,
  «Quanti tenerne», the folder path. No keyboard shortcut beyond the tab: not used live.
- **Tests (`backup.rs`):** three backups with keep = 2 leaves the newest two; a second daily backup the same day is
  skipped; restore of a backup brings back an edited song, deletes a song added later, brings back a deleted theme,
  logs them as new changes and leaves `sync_folder`/`machine` alone.

### Later: innari.it integration
innari.it is an Italian web app for worship teams (songs with chords, "innari" = hymnals, groups, setlists, Bible, built-in
projection) with a real-time **master/follower** sync: a master leads and followers' devices show the same song.
Its public pages document **no API, SDK or import/export format**, so the design is open until we know what we get access to.
- Candidate scopes (pick later): (a) sync the song library with innari.it hymnals instead of or alongside the shared folder;
  (b) ChurchDisplay as a follower or master of an innari.it session, so the song on screen follows the team's setlist;
  (c) import songs from innari.it (a scraper of `/innari/?iddoc=` already exists in `batch_song_processor`; not suitable
  as an integration).
- Fits the architecture: the sync engine already talks to a small "folder" interface (list / read / append / upload), and the live
  state already has one owner (the Rust core). An innari.it adapter would sit behind the same interfaces rather than change them.
- Constraints to respect: lyrics only, no chords (see CLAUDE.md); local-first, never blocks a service; innari.it terms
  of use and copyright for any content we pull.

## Bible input
- Fast typing, Italian + English book names/abbreviations: `gv 3 16`, `gv 3:16-18`, `john 3 16`.
- Bible.com-style pickers: Book → Chapter grid → Verse grid.
- One verse per slide, never split: a long verse shrinks to fit. Next/previous verse continues
  past the selected range (preachers go off-script).

## Search (fuzzy)
People type live, under time pressure, half-remembering. Exact word-prefix matches always come first; the looser
matches below only fill in after them (see kb/database.md "Search").
Done (2026-12-10): case and accents ignored, matches inside words (trigram `songs_tri`), typos in a word, including
two swapped letters and the unfinished last word (`songs_vocab` + `bible::distance`), Bible book-name typos (the
closest book wins). Numbers are always exact.

Only if needed (wait for real complaints):
- **One wrong word** (`il dio è il mio pastore` for `signore`): a last pass keeping songs that match all words but one.
- **Speed:** the typo pass reads `songs_vocab` on every search. Cache it in memory, refreshed in `apply_song`,
  only if it measures slow on the full library (time it once against `samples/`).
- Dropped apostrophe (`dellamore` for `dell'amore`); sorting typo hits by distance.

**Verse search** (done 2026-12-10): words typed in the reference box that aren't a reference find verses in the active
translation (`pastore manchera` → Sal 23:1), same rules as songs, up to 20 results in book order (exact ones first),
on the PC and the phone. It scans the verses in memory (~100 ms on a whole Bible), no FTS table.

## PDF display (M2)
A PDF is one more kind of live content: one slide per page, so Next/Prev/Goto, the slide list and the remote work unchanged.
- **Rendering:** pdf.js (`pdfjs-dist` legacy build, worker, standard fonts and cMaps bundled: no CDN during a service) in the
  projector and operator webviews. Vector, so zoom stays sharp; the canvas draws only the visible area at screen resolution.
  The projector pre-renders the next page. Zoom/pan answers at once with a CSS transform, then redraws sharp after ~150 ms.
- **Live state:** `kind: "pdf"`, `slides` = one per page (label = page number), plus `pdf: {doc, pages, fit, zoom, cx, cy, trim}`.
  `fit` = `fit` (whole page, letterbox in the theme's bg colour; default) | `fill` (cover, crop) | `width`. No stretch (distorts text).
  `zoom` 1×–5× in ×1.25 steps on top of the fit mode; `cx, cy` = view centre in page coordinates 0–1, so every client frames the
  same at its own resolution. Pan is clamped to the page. A page change resets zoom to 1× and keeps the fit mode.
  Commands: `ShowDoc {hash, page?}`, `PdfView {fit?, zoom?, cx?, cy?, trim?}`.
- **Trim margins** (per-document toggle): the white border found on a low-res render of each page is cropped before fitting.
  Handy for A4 handouts on a 16:9 screen.
- **Storage, per PC, never synced:** files are **used where they are**, never copied (changed 2026-12-04). An index
  `docs/index.json` (name, path, pages, per-page ink boxes, fit, trim, last used), outside the change log; thumbnails in
  `docs/<id>/<page>.jpg`. Added by "Apri file…" or by dropping files on the window: the operator's pdf.js reads the page
  count and sizes and renders the thumbnails. Close (×) takes an entry off the list and never touches the file.
- **Projector (`Screen.svelte`):** PDF layer in place of the text; background colour from the theme; text effects and the
  on-screen reference ignored; the theme's transition plays on page change, zoom/pan cut.
- **Operator:** left column gets a third tab **File** (drop zone, recent list, search by name; "Apri file…" in the header, in "Nuovo"'s slot). Middle column:
  page thumbnail grid (two columns at most), click = on air; with preview on, a document opens off air first, as songs do. Live column, when a PDF is on air: a floating −/%/+ on the preview (% = whole page),
  one row of Adatta/Riempi/Larghezza + Margini; drag on the preview pans (grab cursor only when there is something to
  move), wheel zooms. No hint text.
- **Keys:** ←/→ PgUp/PgDn pages (presenter clickers send these); `+`/`-` zoom; `0` back to 1×; `F` cycles the fit mode;
  Shift+arrows pan when zoomed; Alt+O opens a PDF.
- **Phone:** File tab (recent list, tap = on air), next/prev, one row of −/%/+ (% = whole page) and the fit mode. The live screen shows the page
  thumbnails (from the core, never the PDF itself) in place of the lyrics/verses list, page on air highlighted and followed.
- **Video (M3)**: see the next section. No PowerPoint (dropped 2026-12-04): export it to PDF.

## Video (M3)
Built on branch `feat/video` (2026-12-04); how it works and what is unverified: [kb/video.md](kb/video.md). Reuses the
Documenti store, tab, preview and phone list, and adds one new live kind.

**Phase 1: store**
- `docs.rs`: `Doc` has `kind` (`"pdf"` | `"video"`, default `"pdf"` for older indexes), `duration` and `path`.
- Files are linked, not copied: paths come only from `POST /api/docs/pick` (native dialog on this PC) or a drop on the
  operator window (Tauri drag and drop), never from a request body, and are not sent to clients. The core sniffs the
  type from the first bytes.
- `GET /api/docs/{hash}/file` streams the file with HTTP Range through `tower-http`'s `ServeFile` (video seeking needs
  it). PDFs still load whole (`disableRange` in pdf.js).

**Phase 2: video**
- Accepted: MP4 (H.264/AAC) and WebM (VP8/VP9/Opus). At import the operator loads it in a hidden `<video>`. If it can't
  play it (`error`, or `videoWidth` 0), it shows «formato video non supportato» and deletes the file. Otherwise it reads
  `duration`, grabs a poster frame (at 1 s or 10 %) to `thumb/1.jpg` and adds the doc with `pages: 1`.
- Live state: `kind: "video"`, one slide (label = the name), `video: { hash, playing, pos, duration, seq }`, always
  serialized like `pdf`. `pos` is brought up to date before every send; a client adds the time since it received it
  (no clock agreement needed). `seq` changes on every start, play, pause and seek: players jump only then.
  Command `ShowDoc` (unchanged; the doc's kind decides) puts it on air **playing from 0**. New `Video { play?, pos? }`.
  Blank or Logo pause it (the core freezes `pos`); leaving them doesn't resume.
- Projector (`Screen.svelte` → new `VideoLayer.svelte`): `<video>` with sound, contained (letterbox in the theme's bg
  colour), the theme's entry transition. It follows the state: play/pause, and a seek when `seq` changes. Only the
  projector reports the end (`Video { play: false, pos: duration }`). The operator preview uses the same component
  muted (and catches up if it drifts > 0.5 s). Phones show the poster.
- Operator: middle column shows the poster (click = on air, preview as for PDFs). Live column: play/pause, a seek bar
  with time / duration, «Dall'inizio». The progress line follows playback.
- Phone: Documenti list shows videos (icon); live screen = poster + play/pause + seek bar + time.
- Keys (video on air): Space play/pause, ← / → −/+ 5 s, Home back to the start, B/L as always. Next/Prev do nothing
  (one slide). Help sheet, button `<kbd>` and kb/ui-design.md updated.
- Tests: `docs.rs` sniffing, range parsing, `Video` command (pause on blank, clamp pos). Synthetic video made with
  `ffmpeg -f lavfi -i testsrc` in the test script, never real footage.

**Not doing**: PowerPoint (export it to PDF), loop, volume, playlists, audio-only files.

## Auto-update (M2)
Tauri's own updater (`tauri-plugin-updater`) reading GitHub Releases. Nothing of ours runs on a server.

Needs the repo to be public (decided: it will be). How-to and key handling: [kb/updates.md](kb/updates.md).

**Release pipeline** (`.github/workflows/build.yml`, already runs on `v*` tags)
1. The version-bump PR merges as today (`npm version X.Y.Z --no-git-tag-version`), then `git tag vX.Y.Z && git push --tags`.
2. A first step fails the build if the tag isn't `v` + `package.json`'s version.
3. Build with `tauri-apps/tauri-action` instead of the bare `tauri build`: same matrix (ubuntu-22.04 AppImage, windows),
   `releaseDraft: true`, `includeUpdaterJson: true`, release notes generated from the merged PRs. It uploads the
   installers, their `.sig` files and one `latest.json` that lists both platforms. This replaces the 2026-11-28 "no
   tauri-action" decision: back then we only needed artifacts, now we need a release plus `latest.json`.
4. Signing: `npx tauri signer generate`; the public key goes in `tauri.conf.json` (`plugins.updater.pubkey`), the private
   key and its password in repo secrets `TAURI_SIGNING_PRIVATE_KEY` / `_PASSWORD`, plus `bundle.createUpdaterArtifacts: true`.
   Keep a copy of the private key in a password manager: **lose it and installed copies can never update again**
   (they'd need a manual reinstall). This is not Windows code signing (SmartScreen); that stays out.
5. The draft is the gate: install its assets by hand on the home Linux PC, then press Publish on GitHub. Only a published,
   non-prerelease release is what `releases/latest/download/latest.json` points at, so the church PCs never see a draft.

**Windows installer: NSIS** (decided). The updater handles both. MSI installs per machine, so every update asks for an
admin password (UAC); NSIS (`setup.exe`, per user) updates silently. One-time move on the
church PC: uninstall the MSI, install the NSIS `setup.exe`; the library and settings live in the app data folder
(keyed by the identifier) and survive. Linux: only the AppImage self-updates (it must sit in a folder the user can write).

**In the app** (Rust side, like everything else; no JS plugin, no capabilities file)
- `tauri-plugin-updater`; restart with `app.restart()`. Endpoint
  `https://github.com/totoLab/church-display/releases/latest/download/latest.json`.
- Check: at startup and then once a day, in its own task (never blocks sync or the screen). Offline or GitHub down =
  silently "no news". Per-PC switch «Controlla aggiornamenti» (Settings → Generale, default on).
- State is `update` in the live broadcast (like sync); `POST /api/update/check` («Controlla ora») and `/install`, PC only; the «Controlla aggiornamenti» switch is saved with the settings.
- Install is **only on a click**, never by itself: it restarts the app and the projector goes black for a few seconds.
  Sequence: take the sync/backup lock (409 if busy) → a backup tagged `-update` (fails = no update) → download with
  progress → install → restart. On Windows the installer closes and relaunches the app.
- UI: next to the version in the bottom-left of Settings: «Disponibile la 0.12.0 · Aggiorna e riavvia», with a
  confirm («L'app si riavvia e lo schermo si spegne per qualche secondo. Non farlo durante il culto.»), the notes and a
  progress bar. A small dot on the Settings button in the operator window when an update is waiting. Phone: nothing.
  No keyboard shortcut (not used live). IT/EN strings.
- Sync already says «file di una versione più recente, aggiorna il programma» when another PC is ahead: that message
  gets the same «Aggiorna» button.

**Rollback**: the updater never goes back a version. A bad release is fixed by publishing a newer one (revert + patch
bump). In an emergency: download the old installer from Releases and restore the `-update` backup.

**Tests**: the version-vs-tag check in CI; one Rust test that the update endpoint refuses a non-loopback POST.
End to end by hand: a debug-only env var `CD_UPDATE_URL` points the updater at a local `latest.json`
(`python -m http.server`) so 0.x → 0.x+1 can be tried without publishing anything.

**Not doing**: beta/prerelease channels, delta updates, forced or scheduled installs, macOS packages.

## Operator UI (one screen)
```
┌ Search [songs | bible] ─┬─ Slides of selected item ─┬─ Live ──────────┐
│ type to filter…         │ [V1] [C] [V2] [C] …        │  ▣ live preview │
│ results list            │ click = goes live          │  [BLANK] [LOGO] │
│                         │ ↑/↓, PgUp/PgDn, B, L       │  background ▾   │
└─────────────────────────┴────────────────────────────┴─────────────────┘
```

## Importers
- **VideoPsalm songbooks** (verified against 5 real books, 1,309 songs, all parse; 3 are empty and skipped):
  - Relaxed JSON: UTF-8 BOM, unquoted keys, raw newlines inside strings, and stray
    control chars (0x1F after accented letters). Fix: strip control chars except `\n`,
    quote the keys, escape newlines, then parse as normal JSON.
  - Book `{Text: name, Guid, Songs:[…]}` → song `{Guid, ID: song number, Text: title, VersionDate, Verses:[…]}`
    → verse `{ID: number, Tag?: type, Text}`. No author/copyright fields in practice.
  - Song `ID` is the number in the songbook (Inni di Lode runs 1–700). It can be `-1` (Altri.json has unnumbered songs): treat negative as "no number". Parse it as a signed integer: an unsigned field made a whole book fail to load.
  - Verses are already in display order (choruses repeated inline), so import order as-is.
  - `Tag`: missing = verse, 1 = chorus; 2, 3, 4, 6, 7, 9 are other section types (still to be confirmed).
  - Inline markup `<s…> <c…> <k…> <f…> <b> <i> <u>` (size, colour, stroke, font, bold,
    italic, underline): strip on import. Our theme decides the look.
  - Per-song/per-verse `Style` and `Background` are ignored.
- **Plain JSON Bible** (the user's `bible.json`): `{translation, verses: [[book_no, book_name, chapter, verse, text], …]}`,
  66 books, 31,105 verses.
- **VideoPsalm Bibles**: format still unverified (no sample yet).
- **Other software (M2):** see "Song import from other software" below.
- Copyright: ship only public-domain Bibles (e.g. KJV, Diodati, Riveduta 1924). Users import their own licensed ones.

## Song import from other software (M2) ✔ built 2026-12-13
See kb/import.md. Differs from the plan below: no drag-and-drop onto the Import screen (the window's drop handler links
files as PDF/video), no OSIS, and `/api/bibles` takes the file's raw bytes (no base64).

Goal: a church moving from other software brings its songs in with no retyping. We write a parser only for the open
formats, and treat OpenLP as the converter for everything else: OpenLP already imports about 20 formats (EasyWorship,
ProPresenter 4–7, SongBeamer, MediaShout, ZionWorx, SongShow Plus, PowerPraise, CCLI…) and exports OpenLyrics.

**Formats, in order of work**
1. **OpenLyrics XML** (`.xml`, one song per file; the open standard). OpenLP, Quelea and FreeWorship export it.
   `<properties>`: `titles/title` (first), `songbooks/songbook@name,@entry` → songbook + number (first one), `verseOrder`.
   `<lyrics><verse name="v1|c|b|p|e…">` with `<lines>`, `<br/>` line breaks, `<chord>` (empty or wrapping, `name` in
   0.9 / `root` in 1.0) and `<tag>` stripped keeping their text, `<comment>` dropped, `<instrument>` parts skipped,
   `<lines break="optional">` = a new slide with the same label, `<lines repeat="n">` written out n times. Multilingual songs (`lang` on verse or lines): keep the first language only (single-language rule).
2. **OpenLP song database** (`songs.sqlite`, binary). `songs(title, lyrics, verse_order)`, `lyrics` is OpenLyrics-like XML
   (`<song version="1.0"><lyrics><verse type="v" label="1" lang?><![CDATA[…]]>`); `verse_order` is space-separated
   (`v1 c1 v2`); `songs_songbooks(song_id, songbook_id, entry)` + `song_books(id, name)`; `entry` is text (`550A`):
   number = its leading digits. Strip OpenLP's formatting tags `{st}…{/st}`, `{br}`, and inline chords `[G]` (OpenLP
   stores chords in the lyrics, ChordPro-style); `[---]` (optional split) starts a new slide with the same label. Covers a whole OpenLP
   library in one file, so it is the path "anything else → OpenLP → us" usually takes.
3. **OpenSong** (one XML file per song, **no extension**, usually a `Songs/` folder). `<title>`, `<hymn_number>`,
   `<presentation>` (order, e.g. `V1 C V2 C`; a name without a number means 1; names not in the lyrics are dropped),
   `<lyrics>`: `[V1]`/`[C]` headers, `.` lines are chords (drop), `;` comments (drop), `---`/`-!!` page breaks (drop),
   a line starting with a digit belongs to that verse number (`1 text`, `2 text` under one header), `_` removed,
   `|` = line break, `||` = new slide. Same rules as OpenLP's OpenSong importer.
4. **ChordPro** (`.cho .chordpro .chopro .crd .pro`*): `{title:}`/`{t:}`, `{start_of_chorus}`/`{soc}`…`{eoc}` = chorus,
   `{start_of_verse}`, `{comment:}` dropped, `[G]` chords dropped, blank line = new slide.
   *`.pro` clashes with ProPresenter 7: sniff the content, never the extension.
5. **Plain text / CCLI SongSelect `.txt`**: title on the first line, blocks separated by blank lines, heading lines
   (`Verse 1`, `Chorus`, `Bridge`, `Strofa`, `Rit.`, `Coro`) become labels, the trailing CCLI/copyright block is dropped.
   Same heading rules as «Incolla tutto il testo» in the song editor (move them into Rust so both share them).

Not planned, decided 2026-12-13 (send these through OpenLP): EasyWorship (6/7 SQLite + RTF; 2009 Paradox),
ProPresenter (4–6 XML + RTF, 7 protobuf), SongBeamer, MediaShout, Holyrics.

**Design**
- One endpoint, `/api/import/songs`, as today. Each file is sent as `{name, data}` with `data` base64 (SQLite is binary;
  text formats go the same way, one code path). The format is **sniffed from the content**: `SQLite format 3\0` header,
  XML root `<song xmlns=…openlyrics…>` vs OpenSong `<song><lyrics>`, `{title`/`{t:` for ChordPro, VideoPsalm relaxed
  JSON, else plain text. Unknown → the file's row says «formato non riconosciuto». The OpenLP DB is written to a temp file
  and opened read-only with rusqlite (already a dependency).
- Parsers live in `import.rs` and all return `Vec<Song>`, like `videopsalm_songs`. New dependency: `roxmltree` (small,
  read-only XML, no deps of its own). No RTF code needed while ProPresenter/EasyWorship stay out.
- **Song id**: VideoPsalm has GUIDs; the others don't (OpenLP ids are per database). Id = SHA-256 (sha2, already here) of
  format + songbook + title + lyrics, so importing the same file again shows «già presenti» instead of doubling the songs.
- **Duplicates**: today a song is a "possible duplicate" only if its songbook+number is taken. Most of these formats
  have no number, so also flag a song whose normalised title (case/accents, like search) is already in that songbook.
- **Order**: our sections are in display order (chorus repeated inline, like VideoPsalm), so expand `verseOrder` /
  `<presentation>` on import; missing or broken order → file order.
- **Labels**: verse → `S1, S2…`, chorus → `Rit.` (what the editor knows), anything else keeps the source's own name
  (`Bridge`, `Pre-Chorus`, `Finale`). Labels are content, not UI text, so they are not translated.
- **Songbook**: from the file when it has one (OpenLyrics songbook, OpenLP song book, OpenSong subfolder is lost by the
  file picker so it isn't used); otherwise the name typed in the preview row (default: «Importati»). Authors, copyright,
  CCLI numbers, themes, keys, chords: dropped (no field for them; no CCLI reporting).
- **Import screen**: the preview lists rows **per songbook**, not per file (an OpenSong folder is hundreds of files, an
  OpenLP DB is many songbooks in one file). Each row: name (renamable), new / already here / possible duplicates, a
  switch. The file picker accepts many files; drag-and-drop of files too. The hint names the formats and says «da altri
  programmi: importa in OpenLP, esporta in OpenLyrics».
- **Logging**: a file that fails to parse logs `warn` with the file name and the error (no lyrics); a song skipped
  inside a file (no title, no text) logs `info` with its index.

**Bibles**: OpenLP bible `.sqlite` (`metadata` key `name`; `book(id, book_reference_id, name)`;
`verse(book_id, chapter, verse, text)`), then **Zefania XML** (most free downloads), then OSIS. All end in
`import::Bible`, through `/api/bibles` (that endpoint then also takes base64 bytes).

**Deuterocanonical books are not supported** (decided 2026-12-13): books past 66 (OpenLP `book_reference_id` 67+,
Zefania `bnumber` 67+, OSIS `Tob`, `Jdt`…) are skipped on import with a `warn` naming the book; the rest of the Bible
imports normally.

**No real files to test against** (2026-12-13): the formats above were checked against the OpenLyrics spec and OpenLP's
own importers/schema (gitlab.com/openlp/openlp), not real exports. The synthetic fixtures follow those sources; the
first real file from a church is a manual check.

**Checks first** (synthetic fixtures only, never real lyrics): a Rust unit test per parser with a tiny inline fixture
(the OpenLP DB built in the test with rusqlite), covering chords stripped, order expanded, labels, songbook + number,
second language dropped, `[---]`/`||` splits. In `tools/check-requirements.mjs`: an OpenLyrics file imports, importing
it again adds nothing; an unknown file reports «formato non riconosciuto». In `tests/ui/`: picking several OpenSong
files shows one songbook row with the right counts. Manual (kb/manual-checks.md): a real OpenLP library exported from
the church PC, and a ProPresenter/EasyWorship library taken through OpenLP.

**Steps**: (1) sniffing + base64 payload + id/duplicate rules, VideoPsalm moved onto it; (2) OpenLyrics; (3) OpenLP DB;
(4) per-songbook preview rows; (5) OpenSong, ChordPro, plain text; (6) OpenLP + Zefania Bibles. Each step ships alone.

## Milestones
**M0. Spike (de-risk)** ✔ done
- [x] Parse your VideoPsalm song + Bible files (`cargo test -- --ignored` runs against `samples/`).
- [x] Tauri app opens a fullscreen window on the second monitor: verified on Linux/Wayland (GNOME, 2 monitors) via `GET /api/debug` (debug builds only).
- [x] Same on Windows: verified with two monitors on a Windows 10 PC (see kb/windows.md) and on the church PC (installed MSI).
- [x] Remote moves a slide (verified over LAN with a WS client).
- [x] Try on a real phone (verified 2026-11-25).

**M1. MVP (first Sunday)** — in progress: UI built to the design canvas; done = ✔, still to do = rest. Songbooks list in song-number order; operator columns are resizable.
- Song library: SQLite + FTS5 ✔ (change log with HLC, history/restore and merge in the core, tested; see kb/database.md), search ✔ (title + lyrics + number, accent-insensitive, songbook filter), song editor ✔ (in the middle column next to the song list; new/edit/delete, move or copy to another songbook, new songbooks, next free number suggested; explicit Save; saving never changes the screen, "Aggiorna lo schermo" (only for the song on air) puts the new version on screen on the same slide; "Incolla tutto il testo" splits pasted lyrics into slides; slides too long for the screen are flagged, with "Dividi in due"), history UI ✔ (every version, restore, "Canti eliminati" to undo a delete).
- VideoPsalm song + Bible import: parsers ✔ (1,306 songs + Bible from `samples/`). The automatic first-run import from `samples/` was removed (2026-11-28): it logged every song as a fresh edit, so after sync it would replace other PCs' corrections. A new PC gets its library through sync. Import screen ✔ (Settings → Importa, 2026-11-28): VideoPsalm songbooks (preview per file: new / already here / possible duplicates; only new songs are added, songbook renamable), Bibles from a file (plain JSON or getBible) or downloaded from getBible (filter by language, Italian by default). Several Bibles stored, switched in Settings or from the Bible panel; the verse on air follows. Still to do: VideoPsalm Bible format (no sample yet).
- Bible: typing + pickers ✔, next/prev verse ✔ (rolls into the next chapter/book).
- Projector output: Blank ✔, Logo ✔ (theme's logo image, app name as text if none) → moving to a synced logo list with one active logo, picked from the Logo button.
- Global themes ✔ (font, size, colours, text effects: weight, italic, caps, outline, shadow controls, alignment, vertical position, spacing, band; solid/image background with blur, brightness and tint), with a default theme per songbook and for the Bible, plus a global default ✔; live theme switch ✔. See kb/themes-settings.md.
- Settings ✔: output monitor (listed by name, remembered; automatic = first monitor the operator window isn't on; moving between two real monitors verified on Windows; on GNOME Wayland the compositor ignores the chosen monitor, see kb/linux-wayland-output.md; plugging or unplugging a monitor re-places the projector within 2 s, verified on Windows), themes and their defaults. Further settings to be defined.
- Phone remote ✔: search song, search verse, next/prev, Blank, Logo, full scrollable song view.
- Shared-folder sync ✔ (songs, Bible, themes and defaults; see kb/sync.md), with a progress percentage ✔, theme history and restore ✔, and Settings that never overwrite what sync brought in meanwhile ✔. Verified on an rclone Google Drive mount (Linux). Verified 2026-11-29 on Windows too: Google Drive for desktop, the folder dialog, a round trip to a second PC.
- Local backups ✔ (2026-12-05; see "Backups (local, per PC)" and kb/backups.md).
- IT/EN UI ✔ (2026-11-30; see kb/i18n.md).
- Installers ✔: MSI (Windows) and AppImage (Linux), built by GitHub Actions; the MSI runs on the church PC.
- Production test in church: 2026-12-01.

**M2**
- Auto-update from GitHub Releases (see "Auto-update (M2)"). Built; first signed release still to be tried.
- Confidence monitor (current + next slide, clock).
- Song import from other software: OpenLyrics, OpenLP, OpenSong, ChordPro, plain text; OpenLP + Zefania Bibles (see "Song import from other software").
- PDF display ✔ built (see "PDF display" above and kb/pdf.md); checked in Chromium, still to check on WebKitGTK (Linux) and on the church PC.

**Later**
- innari.it integration (see "Later: innari.it integration").

**M3**
- Video: see "Video (M3)".

## Backlog
Small issues raised during use, not yet scheduled.
- Phone can't move (pan) a zoomed PDF: zoom keeps the centre, so a corner is out of reach from the phone; only the
  operator can drag the preview or use Shift+arrows. Preferred fix: drag the on-air page thumbnail, with a frame showing
  the part on screen. Alternatives: an arrow pad shown only when zoomed, or leave framing to the operator.

## Risks
- **Updater signing key**: if the private key is lost, installed copies can't update any more. Keep a copy outside GitHub.
- **VideoPsalm format is undocumented**: verify in M0 with real files.
- **Folder sync tools**: they upload files late or half-written. Write to a temp name and rename; skip unreadable files and retry next round.
- **Output monitor on Wayland**: GNOME reports no primary monitor and ignores app-set window positions. Pick the monitor the operator window is *not* on, and use `set_fullscreen_on_monitor`, never `position()`. GNOME (Mutter 51) also ignores the monitor in fullscreen requests, so the chosen monitor only works there by luck; Super+Shift+arrow moves it by hand. On Windows, verified with two monitors (see kb/windows.md).
- **pdf.js on WebKitGTK**: the modern build needs recent JS (e.g. `Promise.withResolvers`); use the legacy build and check on Linux.
  Large or scanned PDFs render slowly: pre-render the next page, cap the canvas size.
- **Video codecs differ per webview**: WebView2 plays H.264/AAC MP4 and WebM; WebKitGTK needs GStreamer plugins
  (`gst-libav` for H.264), otherwise only WebM plays. Import rejects what this PC can't play. HEVC/.mov are not promised.
- **Audio device**: video sound goes to the system's default output, not necessarily the projector's HDMI.

## Open decisions
- **What else goes in Settings** beyond the output monitor, themes, sync folder and language (e.g. remote address).
- **innari.it integration**: what exactly to integrate (library sync, master/follower live sync, or import), and how we get access
  (no public API documented; needs an agreement, credentials or an export format from the people who run it).
- Meaning of VideoPsalm verse `Tag` values 2, 3, 4, 6, 7, 9.
