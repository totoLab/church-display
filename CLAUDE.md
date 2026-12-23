# ChurchDisplay

Open-source (MIT) church projection software. Tauri (Rust core + Svelte web UI).
`samples/` holds the user's real VideoPsalm songbooks and Bible. They contain copyrighted lyrics and the Nuova Riveduta 2006, so they are gitignored: never commit them or copy their content into tests. Use synthetic fixtures instead.
Architecture, milestones and risks: see [PLAN.md](PLAN.md).
Learnings, decisions and how-tos (formats, platform quirks, debugging): see [kb/](kb/README.md).

## Keep the knowledge base current (rule for Claude)
When a session teaches something non-obvious (a bug's root cause, a file-format quirk, a decision and why, a debugging trick), write it into `kb/` in the same turn: update the matching page, add a line to `kb/decisions.md` for decisions, and add the session to `kb/sessions/`. Never put copyrighted lyrics or Bible text, or personal details (network names, device lists), in `kb/`.

## Keep requirements current (rule for Claude)
The Requirements section below is the source of truth.
- Whenever the user adds, changes or drops a requirement, update this section **in the same turn**, then check PLAN.md and adjust anything it contradicts.
- If code you're writing would conflict with a requirement, stop and ask; don't silently diverge.
- Record decisions, not discussion. One line per item.

## Tests first (rule for Claude)
For a new feature or a behaviour change, write the check first and see it fail, then implement until it passes. Core
behaviour goes in `tools/check-requirements.mjs` (or a Rust unit test), what the pages show or do in `tests/ui/`
(Playwright). Bug fixes start with a check that reproduces the bug. Only what no script can reach goes to
kb/manual-checks.md.

## Manual checks (rule for Claude)
What no script can verify (real projector, Windows/WebView2, sound, native dialogs, an untrained crew) is listed in
[kb/manual-checks.md](kb/manual-checks.md). Whenever you find another such check, add it there in the same turn.

## Version bump (rule for Claude)
Before opening a PR, ask the user whether it should bump the app version (patch, minor, major or none). If yes, run `npm version X.Y.Z --no-git-tag-version` and include the change in the PR.

## Keyboard shortcuts (rule for Claude)
Whenever you add or change an operator feature, ask whether it needs a keyboard shortcut (anything used live, repeatedly, or mid-service). If it does, add it through the existing handlers (`liveKey` in `src/live.svelte.js` for on-air keys, `onkey` in `src/Operator.svelte` for the rest), list it in the help sheet (`KEYS` in `Operator.svelte`, opened with ?), show the key on the button (`<small>`/`<kbd>`), and update the shortcut list in `kb/ui-design.md`. Never bind a bare letter while the user is typing in a field, App shortcuts use Alt (`isMod` in `src/live.svelte.js`), never Ctrl, which stays with text editing and the webview.

## Logging (rule for Claude)
Whenever code does something that can fail and the user would want to know why afterwards (file or network I/O, sync, backup, import, update, opening documents, moving windows…), log the failure with `log::error!`/`log::warn!` and enough context (what, which file or item, the error). Never `eprintln!`/`println!`: they are lost on a Windows release build. Don't log routine success at more than `info`, and never log lyrics, Bible text or personal details. A check for a failure path can read the log file (`logOf` in `tools/check-requirements.mjs`).

## Requirements

### Users & scope
- Open source.
- Run by a rotating crew with little or no training, so ease of use beats features (Videopsalm-like).
- UI languages: Italian + English, picked per device (follows the system by default; Settings → Generale). Projected content (lyrics, verses) is never translated.
- Platforms: Windows (church), Linux (home). macOS not targeted but shouldn't be broken on purpose.

### Workflow
- Operator window: the three columns are resizable (drag, remembered).
- Live-first: no service schedule. Everything is searched and shown live.
- Progress bar, a hairline with no count to save space (operator window and phone, not the projector): how far through the whole song, Bible chapter or PDF the slide on air is.
- Keyboard shortcuts with a modifier use Alt, never Ctrl, so normal text-editing shortcuts keep working.
- Autosave is a per-PC choice in Settings → Generale, one switch each: Settings (default on; off = Salva / Alt S, asks before leaving) and the song editor (default off; on = saves ~2 s after typing stops).
- Optional preview, per PC (Settings → Generale, default off): clicking a song, verse or PDF opens it in the middle column without going on air; a click on a slide or Enter puts it on air (no extra buttons), a double click on a song or document in the list sends it straight on air, Esc or «Canto/Versetto/Documento in onda» goes back to what is on air. Switching the Bible works like picking a chapter: the chapter opens in preview in the new translation, and the verse on air keeps its translation until a slide goes on air; leaving the preview without going on air (Esc, «… in onda», the phone's In onda tab) undoes the switch, on PC and phone; a switch that came from another device or by sync is never undone. Next/Previous past a chapter's end stay in the translation on air. Phones follow the PC's setting: a pick opens in the «In onda» tab off air, a tap on a slide puts it on air.
- The app version is shown in the bottom-left corner of Settings, under the tabs.
- Each PC keeps a local log file (capped, never synced or sent anywhere) with the core's errors and those of its own windows (operator, projector; phones' stay on the phone); Settings → Generale → Registro copies it or opens its folder, from the PC only.
- Buttons carry an icon next to their text label wherever it helps recognition (never icon-only except obvious arrows).

### Content
- Songs: lyrics only (no chords), single language, no CCLI reporting. Songbooks are expandable toggles with their songs underneath (search keeps that grouping); searched by title, lyrics or song number, ignoring case and accents, also inside words and forgiving small typos (after the exact matches). Songs inside a songbook are ordered by their VideoPsalm song number.
- Song list: songbook rows look clearly different from song rows and carry a colour (auto-picked from a fixed palette by name, changeable per songbook in Settings → Tema per contenuto next to its default theme; synced). Songbook and song rows are compact (more songs on screen); phone rows stay touch-sized.
- Bible: several translations are kept side by side in the library; the operator switches the active one (only one on screen at a time, no side-by-side display). Importing or downloading a Bible adds it, never replaces another.
- Bible entry: fast typing (e.g. `gv 3 16`) **and** bible.com-style dropdown pickers (book → chapter → verse). Book names forgive small typos.
- Bible verse search by words in the active translation, with the same forgiveness as song search (except inside words): typed in the reference box, on PC and phone; text that isn't a reference lists the matching verses (up to 20).
- Backgrounds: solid colour and image.
- Text effects per theme: weight, italic, ALL CAPS, outline (colour, width), shadow (colour, strength, blur, distance), alignment, vertical position, line and letter spacing, coloured band behind the text.
- Blank screen and logo screen. At startup the projector shows a blank screen by default; Settings → Schermo picks blank, logo or theme background (per PC).
- Logos are a library list (synced), not part of themes: each has a name, an image (replaceable with «Cambia immagine», same logo), a full-screen switch (whole image, never cropped; default: inside a margin) and a background (plain black by default, or the default theme's).
- One logo is active, or «Nessun logo» (Logo then shows only the black/background). The list is managed only in Settings → Loghi, which never changes the active logo; the operator picks the active one from a ▾ in the bottom-right corner of the Logo button (which shows its thumbnail); the choice is per PC (like the monitor), not synced.
- Slide transitions per theme: fade, fade-from-below or none, with adjustable duration (default fade, 0.4 s). Only the projector animates; previews cut.
- On-screen reference fixed at the screen edge (never moves with the text): Bible verse with its translation, or song number, title and songbook. Per theme: show/hide, top/bottom, alignment, size.
- PDF display (post-MVP). No PowerPoint: export it to PDF. PDF: loaded by file picker or drag-and-drop in a new File tab; next/previous page; zoom in/out and pan; layout modes fit, fill, fit width, plus a per-document "trim white margins" toggle.
- PDFs and videos are used where they are on the PC, never copied. The list button is Close (×): it takes the entry off the list, never touching the file; a moved or deleted file shows as not found.
- Video (MP4, WebM): in the File tab, per PC. Starts playing when put on air; play/pause, seek, back to the start; Blank and Logo pause it. Sound comes from the projector PC. No loop or volume control.

### Import
- VideoPsalm: songs + Bibles. The user's Bible sample (`samples/bible.json`) is a plain JSON verse list, not VideoPsalm format; support that format too.
- Import screen lives in Settings (Importa tab). Songs: only songs the library lacks are added. Bibles: from a file or downloaded from getBible (public domain); the download list is filterable by language, Italian by default.
- Other software (post-MVP): songs from OpenLyrics, OpenLP, OpenSong, ChordPro and plain text (CCLI SongSelect), recognised by content; anything else (EasyWorship, ProPresenter…) goes through OpenLP, no native importer. Bibles from OpenLP and Zefania XML. Re-importing the same file adds nothing.
- Bibles: only the 66 books; deuterocanonical books are skipped on import.

### Outputs
- Main projector. Monitor is auto-detected for now; choosing it in Settings comes with M1.
- Confidence/stage monitor (post-MVP).

### Updates
- The app checks GitHub Releases for a new version (per-PC switch, default on; «Controlla ora» checks on demand) and offers it in Settings; it installs only when the operator clicks (the app restarts), never on its own, after a backup.

### Remote control
- Phone browser, no app install, no PIN.
- Per-PC switch in Settings → Generale (default on): off drops connected phones, refuses anything from the LAN, hides the QR and shows «Telecomando disattivato» (grey) in place of the phone count.
- Can do: search and show a song, next/previous slide, search and show Bible verses, switch the active Bible, next/previous verse, blank, logo, pick the active logo (a picker in the header replaces the theme picker; the theme of what is on air is changed from the PC).
- Live screen shows the whole song as a scrollable list (verse on air highlighted, list follows it) so the reader can see every verse. Tapping the «In onda» tab brings the list back to the slide on air.
- Phone or tablet held sideways: the tabs form a rail and the live controls (previous/next, blank, logo) a vertical column; each can be put on the left or right (both on one side allowed), per device, from a layout menu in the header. Default: tabs left, controls right.
- Bible tab: phone held sideways puts the search and steps in a left column and the picker on the right; tablets (either way round) show book, chapter and verse side by side, no steps.
- Tablet held upright (not phones): the live controls can stay below (default) or form a side column on the left or right, per device, from the same layout menu.
- PDF (post-MVP): pick a document, next/previous page, zoom, fit mode; the live screen shows page thumbnails in place of the lyrics/verses list.
- Video: play/pause, a large seek bar and ±10 s (under the preview when the controls are a side column); the live screen shows the video's poster frame and its position.

### Sync
- Song library synced between PCs through a shared folder the user picks (Google Drive for desktop, a NAS, Dropbox, Syncthing…). The app has no cloud login of its own; the folder's own sync tool moves the files.
- Synced: songs (with history), every saved Bible and which one is active, themes with their images, and the default themes (global, per songbook, Bible, Files = PDF and video), songbook colours, the logo list. Per PC: the output monitor, the startup screen, the logo in use and documents (PDF, video; never synced).
- Sync status doesn't flicker: a round shorter than 1 s shows nothing; once shown, the progress stays at least 1 s; «Sincronizza ora» shows it at once.
- Conflicts: last edit wins, with edit history so mistakes can be undone.
- Settings → Cronologia lists the changes of the last 30 days from every synced PC, one row per item (song, theme, songbook colour, theme per content, logo), with filters; a click on a song, theme or logo shows what changed (lyrics line by line, themes and logos before and after with the settings that differ); «Riporta com'era» puts that one item back as a new edit (it syncs), «Annulla» in the message that follows reverses it. Saves close together count as one change; a new item asks before it is deleted; many songs at once (an import) are one row, undone from a backup. No Bibles. From the PC only. The sync log stays a plain log with a link there.
- A PC back after a long time offline (over 30 days without news from the other PCs; a reachable Drive mirror doesn't count) holds its new edits back, and when the others' edits arrive asks first: send them (last edit wins as usual) or discard them and resync the library from the folder (per-PC settings and documents are kept).

- Later (post-MVP): integration with the innari.it sync system. Scope and access still to be defined (see PLAN.md).

### Backups
- Settings has a Backups tab. Backups are local to each PC, never synced.
- A backup is taken automatically once a day, as the first thing (at startup, or the first round of a new day), before any sync; also when sync is off.
- If that backup fails, sync does not run (the error is shown; retried on the next round).
- Only the newest N backups are kept (default 10, changeable per PC); older ones are deleted. Manual backups count in the rotation.
- A backup can be made by hand from the Backups tab. Backup, restore and sync never run at the same time.
- A backup can be restored from the Backups tab: songs, themes, defaults and Bibles go back to how they were, as new edits that stay in history. Restore is refused while sync is on (stop syncing first): the restored edits then go to the other PCs when sync is turned back on. Per-PC settings are untouched. A backup of the current state is taken first.

### Performance
Limits for what the crew and congregation notice; each is a PASS/FAIL line of `node tools/perf/run.mjs` (Linux) or a check in kb/manual-checks.md. Optimise only what misses one.
- Click or key → the projector starts changing: under 150 ms, long chapters included, also while a sync runs. Phone tap over Wi-Fi: under 300 ms.
- Search results: under 300 ms after typing stops.
- Fade (0.4 s): at least 12 frames, no freeze over 100 ms.
- PDF: first page under 3 s, next page under 1 s.
- Video up to 1080p: starts within 1 s, plays in real time. 4K is not supported.
- A two-hour service: no crash or slowdown, the app under 2.5 GB in total.
- Start to ready: under 10 s.

### MVP (first Sunday)
- Songs + one Bible, phone remote, folder sync (tested with Google Drive), VideoPsalm import.

### Project
- Name: ChurchDisplay. License: MIT.
