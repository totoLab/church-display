# Decision log

Newest first. One line of decision, one line of why.

- 2026-12-22: The AppImage bundles GStreamer and its plugins (`bundleMediaFramework`). Why: without them a video aborted WebKit; relying on the host's plugins can't work, their version differs from the bundled libraries.
- 2026-12-12: The PC's windows (operator, projector) send their errors to the core's log; phones don't. Why: the log is PC only (a phone can't write to it, no PIN), and the PC's windows are where an unseen failure hurts a service.
- 2026-12-12: Standing rule (CLAUDE.md): every operation that can fail and whose cause matters later logs it with `log::error!/warn!`; no `eprintln!`. Why: user's call; a failure on the church PC must leave a trace to read afterwards.
- 2026-12-06: Local log file (`tauri-plugin-log`) + «Copia il registro» button, no remote logging: needs a server, privacy issues, and the app has no cloud of its own.
- 2026-12-04: Documents are linked, not copied; the bin became Close (×). Replaces the copy-in / upload design below. Why: user's call. Paths come only from native dialog or drop, so the LAN can't make the core serve arbitrary files.
- 2026-12-04: On Linux the app sets `WEBKIT_DISABLE_DMABUF_RENDERER=1` itself. Why: without it video had sound but no picture on the user's PC.
- 2026-12-04: The Documenti tab is labelled «File» (Files). Why: user's call; it holds videos as well as PDFs.
- 2026-12-04: PDFs get their own default theme (`pdf_theme`, "" = global), synced with the other defaults. Why: user asked; the theme still sets the background, logo and transition around a page.
- 2026-12-04: The phone's «In onda» header has a theme picker (`set_theme`). Why: user could not change the theme from the phone.
- 2026-12-04: PDFs follow the preview setting (click opens the pages off air, tap/Enter puts one on air, double click goes straight on air) and have the progress line. Why: user wants everything added on `main` while the PDF branch was idle to work with documents too.
- 2026-12-04: PDF page list is two columns at most, one when two would be unreadable; thumbnails rendered up to 640 px (was 360). Documents imported earlier keep the small ones until deleted and added again.
- 2026-12-04: Full-screen logo uses `contain`, not `cover`. Why: a logo must never be cropped. (2026-12-06: the switch moved from the theme to each logo, see below.)
- 2026-12-06: Logos are a synced library list with one active, not a per-theme field; Logo always shows the active one, none = plain black, picked from a ▾ corner menu on the Logo button; the list is managed only in Settings. Why: the logo followed whatever theme was on air (songbook/Bible/File defaults), so the wrong one appeared; the service has no logo while youth group changes weekly. The logo in use is per PC and is picked only from the Logo button (operator ▾ or phone header), never in Settings; no shortcut for picking.
- 2026-12-04: Bible books are always two equal columns (PC, phone, tablet); long names wrap instead of spanning both. Why: the user found the grid looked scattered, as spanning names left gaps.
## 2026-11-25

- **A theme picked live lasts until new content goes on air**, then the song's songbook default (or the Bible's, or the global
  default) applies again. Moving through slides or rolling into the next chapter keeps it. Why: defaults "apply automatically"
  (PLAN.md), and a live pick shouldn't silently stick to every later song.
- **Settings are per machine** (a JSON value in the library's `meta` table), not in the sync change log. Why: some settings (the output
  monitor, coming next) are machine-specific; whether themes should sync is still open.
- **Images (backgrounds, logos) are stored by SHA-256** in `<app data>/assets/<hash>` and served at `/api/assets/<hash>`; only
  PNG/JPEG/WebP/GIF, checked by magic bytes. Why: matches the planned Drive layout `assets/<sha256>`; same name on every machine.
- **Settings save as you change them** (debounced, no Save button). Why: rotating crew; nothing to forget.
- **One `Screen.svelte` draws the projector and every preview**, sized in container units (`cqh`). Why: previews are exact
  miniatures of the real screen, including theme, auto-fit and Logo.
- **Fonts are system font stacks** (sans, serif, condensed), nothing downloaded. Why: offline-first.

## 2026-11-24

- **Library in SQLite; the `changes` table is the source of truth** (one row per song change, HLC-stamped; `songs` + FTS5 are a
  view of the latest change). Why: PLAN.md "Sync": last edit wins and edit history come from the same log that sync will exchange.
- **Song search matches word prefixes (FTS5), not substrings; numbers match exactly.** Why: indexed search; people type words from the start.
- **First run imports `samples/` only when the library is empty.** Why: re-importing on every start would overwrite edits.
- **Bibles are stored in SQLite but outside the change log.** Why: imported files, read-only; sync will upload them as blobs.

- **innari.it integration is on the future plan** (PLAN.md "Later"). Its public pages describe a master/follower sync and built-in
  projection but no API or file format, so scope and access are open questions. Why: user request; we don't design an
  integration against an undocumented system.

- **Song editor saves explicitly (Salva / Ctrl S), not on every keystroke** (2026-11-26). Why: every save is a permanent
  history entry and, with sync, a line in the Drive log; autosave would bury real versions under keystrokes.
- **The song editor lives in the middle column, not a full-screen overlay**; while it is open, a click in the song list opens
  that song in the editor. Why: user feedback, they need to see the other hymns while editing.
- **No "+" on songbook headers** (2026-11-26): new songs come from "+ Nuovo canto" only. Why: user request; keeps the list clean.
- **Thin scrollbars with their own gutter** (2026-11-26): `scrollbar-width: thin` everywhere, and scrolling lists get the
  `.scrolls` class (`scrollbar-gutter: stable` + 10px right padding; components with their own padding set the right side
  explicitly). Why: user feedback, the scrollbar sat flush against the rightmost buttons.
- **Testament switch is a two-option control above the books**, not a toggle button under them (2026-11-26).
  Why: user feedback, the old "Antico Testamento…" button at the bottom wasn't ergonomic (hidden below a long list, and
  it named the testament you were *not* in).
- **Bible books are grouped by section with colours** (2026-11-26), on PC and phone. Colour is always paired with the
  section name (not colour alone). Five colours reused per testament, ≥3:1 on the panel in light and dark. Why: user request.
- **"+ Nuovo canto" and "+ Nuova raccolta" are in the top bar**, after the Canti | Bibbia tabs, shown only on the Canti tab (2026-11-26). Why: user request.
- **A songbook is just the `book` name on its songs**: it appears once one song is saved in it, disappears when its last song
  is moved or deleted. Creating one = "+ Nuova raccolta" and saving its first song. Why: no separate entity to sync; enough for now.
- **New songs get the next free number in their songbook (max + 1); duplicate numbers are allowed but flagged.** Why: people
  find hymns by number (user feedback).
- **Undo a delete from "Canti eliminati"** at the end of the songbook list. Why: a deleted song disappears from search, so
  its history would otherwise be unreachable; deleting by mistake is the likeliest mistake to undo.
- **Editing is PC-only**; the phone remote stays show/navigate only. Why: matches the remote's scope in CLAUDE.md.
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
- **Which view loads (2026-11-25):** an explicit hash wins (`#/output`, `#/remote`, `#/operator`); without one, the Tauri
  window is the operator and a browser on a touch screen (`pointer: coarse`) is the phone remote. Why: phones opened
  without `#/remote` (typed address, QR scanner dropping the fragment) got the desktop operator cut to phone width.
- **Design before build.** The UI was designed on a canvas first, then implemented. See [ui-design.md](ui-design.md).
- **Monitor picker goes in Settings (M1)**; until then the output goes to the first monitor the operator window is not on.
- **`/api/debug` is a dev tool**: compiled only into debug builds (`#[cfg(debug_assertions)]`), never shipped.
  Why: it would expose window/monitor info to the whole LAN.
- **No forced light theme as a fix.** An earlier "force light colours" change was reverted as a workaround; the real cause
  of the unreadable UI was the output window covering the operator window plus a leaking global CSS rule
  (see [debugging.md](debugging.md)).
- **No real lyrics or Bible text in mockups, tests or this KB.** The samples are copyrighted (see `CLAUDE.md`).
- **2026-11-25: separate border colour for controls.** `--control-border` (3:1+) outlines anything clickable; `--border` stays
  light for dividers. Why: WCAG 1.4.11 asks 3:1 for control edges, but darkening every divider made the UI heavy.
  Text in the accent family always uses `--accent-ink`, never `--accent`.
- **2026-11-25: bundle Inter instead of relying on installed fonts.** `@fontsource-variable/inter` (OFL-1.1), upright weight
  axis only (~200 kB, browsers fetch only the subsets they use). Why: the church PC, phones and the projector must look
  the same and work offline; the stack named Inter but almost no machine had it.
- 2026-11-26: Slide list long moves are faked: jump silently to 160px short of the slide on air, then smooth-scroll the rest (a new song/chapter centres it). A real smooth scroll from the top raced through the whole chapter on every typed Bible reference.
- 2026-11-26: The on-screen reference is a fixed strip at the bottom/top edge (theme fields ref_show, ref_position, ref_align, ref_size), not part of the centred text block, which made it jump with every verse length. Songs get one too: "12. Titolo (Raccolta)".
- 2026-11-26: No ✎ edit button on song rows: clicks near it kept opening the editor instead of showing the song. Edit via "Modifica canto" on the song on air.
- 2026-11-26: Song numbers in the list are right-aligned (next to the title) in a column as wide as the songbook's longest number, 12px row padding.
- 2026-11-26: Saving a song never changes what is on air (it used to rebuild the slides at once). The operator clicks "Metti in onda" in the editor on purpose; for the song already on air it keeps the current slide (`show_song` `keep: true`).
- 2026-11-26: The editor's "Metti in onda" became "Aggiorna lo schermo", shown only while the song is on air: the editor's use mid-service is fixing a typo on screen; putting a song on air stays in the song list.
- 2026-11-26: Slide length check reuses the projector's own fit loop on a hidden miniature (`Screen` `bind:fit`) instead of counting lines or characters, so it follows the theme's font, size and reference strip.
- 2026-11-26: Keyboard shortcuts across the operator (help sheet on ?/F1). Number keys jump by verse label (S1…), not slide position, so "2" is the second verse even with choruses in between; R goes to the next chorus. Enter in a search leaves the box so the arrows go back to driving the slides. Rule in CLAUDE.md: every new feature is checked for a shortcut.
- 2026-11-26: Ctrl ← / Ctrl → switch Canti / Bibbia (user's choice; Ctrl 1 / 2 kept). Live keys also work in the projector window.
- 2026-11-26: Text effects are theme fields (never per slide). The shadow keeps its on/off switch so old themes keep their look.
- 2026-11-26 (superseded 2026-12-04): Icons are hand-drawn inline SVGs in one `Icon.svelte`, always paired with the text label, instead of an icon library: no dependency, works offline, and the crew relies on words.
- 2026-11-26: Text outline is a second, stroked copy of the text behind the letters, not `paint-order`: WebKitGTK drops text-shadow with paint-order, which hid the shadow on Linux.
- 2026-11-26: Slide transitions are a theme setting (fade / fade-from-below / none + duration, default 0.4 s fade), played only on the projector. Each layer (background, text, reference, blank) is keyed separately so unchanged parts never flicker. No keyboard shortcut: it is a setup choice, not a live action.
- 2026-11-27: Decluttered labels without going icon-only: one "+ Nuovo" menu (Canto / Raccolta), Copia/Togli only on the hovered/focused slide, shortcut strip cut to ↑ ↓ + "?", blank button renamed "Schermo vuoto" everywhere. Shortcut keys stay visible on buttons (Ctrl , too), never only in tooltips.
- 2026-11-27: On-air header shows the song number before the title ("12. Titolo"), songbook underneath, matching the song list.
- 2026-11-27: Sync goes through a user-picked shared folder (Google Drive for desktop, NAS, Dropbox, Syncthing) instead of the app logging in to Google Drive. Why: works with any storage, no OAuth app/consent screen to maintain, and the per-machine immutable log files can't conflict whatever tool syncs them.
- 2026-11-27: Sync folder is chosen with a native folder picker (tauri-plugin-dialog), not a typed path: the crew won't know where the synced folder lives on disk.
- 2026-11-27: Sync covers songs, the Bible, themes with their images, and the default themes. Only the output monitor stays per PC. Why: the church PC should be set up from home without redoing themes by hand.
- 2026-11-27: Sync files are immutable, one per push, named `<machine>-<last hlc>-<count>.jsonl`. Why: no append on Drive, no conflicted copies from any tool, and the line count tells a half-arrived file from a complete one.
- 2026-11-27: The synced Bible travels as an asset file (`assets/<sha256>`, plain JSON format) and the change log only says which one is active. Untouched default themes are never logged, so a fresh PC can't overwrite customised ones.
- 2026-11-28: No automatic import from `samples/` on first run. Why: it logged every song as a fresh edit, so a new PC's first sync would overwrite other PCs' corrections. New PCs get their library through sync; a future import screen only adds missing songs.
- 2026-11-28: The sync log is saved in each PC's library (last 30 rounds), not kept in memory. Why: after a restart you still need to see what a sync applied.
- 2026-11-28: Projector starts on Schermo vuoto by default; Settings → Schermo can switch it to Logo or theme background. Per PC (like the monitor), not synced. Why: nothing should flash on the wall when the PC boots mid-service.
- 2026-11-28: Operator window minimum 960×600 and CSS track minimums (sides ≥ 200px, middle ≥ 340px). Why: the slide list was crushed to ~100px in a small window, since only dragging enforced the middle's minimum.
- 2026-11-28: Operator drops the next-slide (Successiva) preview; the slide list in the middle already shows what comes next.
- 2026-11-28: Inputs have a grey edge and turn blue only on focus, like selects. Why: with every input permanently blue, the focused field didn't stand out.
- 2026-11-28: Several Bibles are stored and the operator switches the active one; importing never replaces a Bible. Why: user request (e.g. Nuova Riveduta for reading, Diodati on request). Public-domain ones come from getBible (api.getbible.net/v2, whole translation per JSON, no key).
- 2026-11-28: The webview downloads getBible files itself (CORS is open, CSP is off) and posts them to the core. Why: no HTTP client crate in Rust for one feature. The core parses either Bible format (`import::any_bible`).
- 2026-11-28: Song import skips any song whose id was ever in the library, deleted ones included. Why: an import must not undo a delete made on any PC; "Canti eliminati" brings them back.
- 2026-11-28: Monitor hot-plug is handled by polling the monitor list every 2 s, not by an event. Why: Tauri/tao has no monitor-added event; 2 s is fast enough for someone plugging in a cable.
- 2026-11-28: No code workaround for GNOME ignoring the fullscreen monitor; documented Super+Shift+arrow instead. Why: plain GTK3/GTK4 windows fail the same way (compositor side), and the church PC is Windows.
- 2026-11-28: The on-screen Bible reference names the translation: "Giovanni 3:16 (Nuova Riveduta 2006)", like songs' "12. Titolo (Raccolta)". Why: several Bibles are stored now, so the room should see which one is read.
- 2026-11-28: Installers are built by GitHub Actions (`.github/workflows/build.yml`): AppImage on ubuntu-22.04, MSI on windows-latest, plain `tauri build --bundles` + upload-artifact (no tauri-action). Why: oldest glibc keeps the AppImage portable; artifacts are enough until we publish releases.
- 2026-11-28: App icon source is `src-tauri/icons/icon.svg` (a single blue screen on a stand with a warm spotlight beam from the top edge at 4/5 of the width, aimed at the bottom middle and a small red on-air dot in the top-left corner; transparent background. User rejected a cross, a rounded-square backdrop, lyric lines, a centred dot and a sunburst; picked the beam from four light variants). Regenerate with `rsvg-convert -w 1024 -h 1024 icon.svg -o /tmp/i.png && npx tauri icon /tmp/i.png -o src-tauri/icons`, then delete the android/ and ios/ folders it creates. `public/favicon.png` is the 32px copy.
- 2026-11-29: The core sends CORS headers only to the packaged app's origins (`http://tauri.localhost`, `tauri://localhost`), not `*`. Why: a website open in a browser must not read or change the library.
- 2026-11-29: Website logo lives in `brand/` (`logo.svg` for light pages, `logo-dark.svg` for dark): the app icon plus "ChurchDisplay" in Noto Sans Bold, "Church" in text colour and "Display" in accent blue, with the text turned into paths so no font is needed. Why: the name stays one word but reads as two, and the logo looks the same on any site.
- 2026-11-30: The core checks its LAN IP every 5 s and pushes it in the live state (`ip`) only when it changes; the operator's remote QR follows. Replaced the operator polling /api/info (removed). OS change notifications (if-watch) rejected: new dependency, per-platform code, for a QR. Why: switching adapter (Wi-Fi ↔ cable, hotspot) changed the IP; the server already listens on 0.0.0.0, only the shown URL was stale.
- 2026-11-30: UI translation is a plain `t()` keyed by the Italian text, with an English dictionary (`src/en.js`) and a key check script; no i18n library. Why: two languages, ~350 strings; Italian stays readable in the code and a missing entry falls back to Italian instead of a raw key.
- 2026-11-30: UI language is per device, following the system by default, chosen in Settings → Generale (its own tab, not Schermo: the user wants a general section for settings that aren't about the screen). Why: the church PC is Italian, a home PC or a visitor's phone may not be; nothing to sync.
- 2026-11-30: The core keeps answering in Italian; the UI translates its errors (exact strings plus a few regexes). Why: a handful of messages, and the core needs no idea of who is asking.
- 2026-11-30: Settings tabs in a left column, theme previews in their own fixed column, one row per control. Why: the old layout scrolled the preview away while editing and the header tabs needed three breakpoints to fit.
- 2026-11-30: Theme editor split into sub-tabs with a fixed preview column; Settings nav keeps labels and visible key hints at every width, and there is no settings search. Why: user spec, minus the icon rail and hover-only hints that CLAUDE.md rules forbid (user confirmed); search not worth it for ~40 controls.
- 2026-11-30: Generale is the first Settings tab (Ctrl 1); Settings still opens on Temi. Why: user's call.
- 2026-11-30: Tab panes with inputs (operator Canti/Bibbia, phone Canti/Bibbia, Settings → Importa) stay mounted and are hidden with `hidden`, not `{#if}`. Why: `{#if}` destroyed the component and its search, picks, picked files and running download on every tab switch.
- 2026-11-30: One left-column width for Canti and Bibbia (was 400/520 per tab; old saved installs keep the Bible width). Why: switching tab moved the divider and re-wrapped the middle column by 120px; layout stability beats the extra song-list room.
- **Autosave is optional, per PC, two switches** (2026-12-02), in Settings → Generale, stored in localStorage
  (`src/prefs.svelte.js`, `churchdisplay-prefs`). Settings autosave defaults on (off: Salva / Ctrl S, «Annulla modifiche»,
  and leaving asks «Salva ed esci / Esci senza salvare / Resta»); song autosave defaults off because every save is a
  history version. Why: user request; each operator decides how their PC behaves.
- **Preview before going live is optional, per PC** (2026-12-02), Settings → Generale → Anteprima, default off
  (`prefs.preview`). Picked songs/verses open in the middle column only; Enter or a slide click (no Go live / Close buttons, by request) puts them
  on air (`show_song` gained `index`; Bible uses `show_verse` with verse = slide + 1).
  Why: user request; live-first stays the default for the untrained crew.
- 2026-12-03: Dev server inlines component CSS in JS (`svelte({ emitCss: command === 'build' })`). Why: separate style modules could be served as raw `.svelte` source after a restart, leaking unscoped CSS (black screens, squashed nav).
- 2026-12-04: Icons come from Lucide (`@lucide/svelte`), wrapped by `Icon.svelte` so callers keep `name=`. Why: user request; tree-shaken and bundled, so still offline.
- 2026-12-04: Progress bar (a div scaled with a 0.3 s CSS transition, since WebKit doesn't animate native `<progress>` reliably; off with reduced motion) of slide index over slide count, in the operator window and phone only, not the projector; a 3 px line without a count (the first version with a `3 / 12` row took too much space). Why: songs are stored in sung order with choruses inline, so the slide position is the real progress.
- 2026-12-04: Phone or tablet held sideways (landscape + `pointer: coarse`): tabs move to a left rail, live controls stack in a right column (capped heights, bottom-aligned), CSS only. Why: the bottom tabs and button rows ate most of a short screen; the rail is on the left so a thumb reaching for Avanti can't change tab; the coarse-pointer test spares PC windows driven by a mouse.
- 2026-12-04: Sideways remote: tab rail and controls column can each go left or right (per device, `prefs.railSide`/`controlsSide`, header layout menu). Why: the left-rail default suits right-handed thumbs; left-handed readers or a tablet on a lectern want the other side. No keyboard shortcut: phone only.
- 2026-12-04: Tablet held upright can also put the live controls in a side column (`prefs.uprightControls`: bottom | left | right, default bottom). Phones excluded by a 600 px min width: a 140 px column leaves too little for the slide list there. The column styles became a `.colctl` class set from JS `MediaQuery` instead of living inside the landscape media query, so portrait and landscape share them.
- 2026-12-04: Remote Bible tab: steps only on phones (`stepped` = compact and not both sides ≥ 600 px); tablets get book | chapter | verse columns that scroll separately; a sideways phone puts search + steps in a left column. Why: the stacked search block (~340 px) filled a sideways phone before the first book; tablets had room to skip two taps per verse.
- 2026-12-04: Preview moved from `prefs.preview` (browser storage) to the PC's `Settings.preview` (per PC, not synced, like the monitor), sent to every client as `live.preview`; the phone remote now previews too. Why: preview now means "confirm before going on air", and a phone tap bypassing it defeated that. Old per-browser values are not migrated (default off again).
- 2026-12-04: App version has one source, `package.json`: `tauri.conf.json` points at it and Vite injects `__APP_VERSION__` (shown bottom-left in Settings, under the tabs; restart the dev server after changing it). `Cargo.toml`'s version is unused by installers. To release: bump `package.json` (`npm version X.Y.Z --no-git-tag-version` also updates the lockfile).
- 2026-12-04: MSI versions must be numeric: a prerelease like `1.0.0-beta` would break the Windows build unless `bundle.windows.wix.version` is set in `tauri.conf.json`.
- 2026-11-30: PDFs are per PC and never synced; stored in `docs/`, not `assets/`. Loaded by picker or drag-and-drop in a Documenti tab. Why: user's call; `assets/` is copied by sync.
- 2026-11-30: PDF rendered by pdf.js in the webviews, not pdfium in Rust. Why: no native lib per platform, vector zoom stays sharp, same code on WebView2 and WebKitGTK.
- 2026-11-30: PDF layout modes fit, fill, fit width plus a trim-margins toggle; no stretch. Why: user asked for the three; trim is cheap and helps A4 on 16:9; stretch distorts text.
- 2026-11-30: PDF zoom/pan live in the core's live state as normalised page coordinates. Why: one live state, so previews and phones frame exactly like the projector.
- 2026-11-30: Phone remote shows PDF page thumbnails (JPEGs rendered by the operator) in place of the lyrics list, never the PDF itself. Why: user wants the preview; thumbnails keep big PDFs off the Wi-Fi.
- 2026-11-30: PDF pages: only the visible part is drawn, into a canvas that size. Why: pdf.js paints the whole canvas white (letterbox would turn white) and a 5× zoom stays as cheap as 1×.
- 2026-11-30: A page change resets the PDF view (zoom 1; top of the page in "width"); fit and trim are remembered per document. Why: after zooming into a detail the next page is wanted whole; the layout suits the document, not the page.
- 2026-11-30: Deleting the PDF on air clears the screen content (nothing on air). Why: its file is gone, the projector can't draw it.
- 2026-11-30: Operator Ctrl ← / → step through the three tabs without wrapping. Why: same feel as the old two-tab switch.
- 2026-12-03: PDF live controls cut to a floating − % + on the preview plus one row (layout, Margini); "Pagina intera" became a click on the %, the drag hint was dropped. Why: user found four rows plus a hint cluttered and disliked the label; a map-style cluster and a grab cursor shown only when there is something to drag make dragging self-evident.
- 2026-12-04: Video is a new live kind (`video: {hash, playing, pos, at}`); it starts playing when put on air, Blank/Logo pause it, Space plays/pauses. No loop or volume. Why: user's picks; the crew needs play, pause and seek, nothing more.
- 2026-12-04: Video position is sent as "now" (advanced before each send), not as a core timestamp; players jump only on a new `seq`. Why: phone clocks differ, and seeking on every update would stutter.
- 2026-12-04: Document files are served by `tower-http` `ServeFile` (feature `fs`), not a hand-written Range reply. Why: already in the dependency tree; it streams and handles Range correctly.
- 2026-12-04: Document uploads stream to disk and file downloads answer HTTP Range. Why: videos are too big for memory, and webviews need 206 responses to seek.
- 2026-12-04: PowerPoint support dropped; PowerPoint decks are exported to PDF by hand. Why: user's call after weighing LibreOffice (extra install) against a young bundled converter (`office2pdf`) of uncertain fidelity.
- 2026-12-04: Phone video controls: thick seek bar and ±10 s; with a side column they go under the preview. A vertical bar in the column was tried and dropped (too short on a real phone).
- 2026-12-04: The «PDF» default theme is now «File» and covers videos too; the stored field stays `pdf_theme` (synced).
- 2026-12-04: Video poster frame taken at 10% of the length (1 s in was often black).
- 2026-12-05: Local backups (Settings → Backup): daily, first thing, even with sync off; a failed backup stops sync; manual and pre-restore backups count in the rotation of N (default 10). Why: user's call; one pool and one rule is easy for a rotating crew.
- 2026-12-05: Restore saves the backup's songs, themes, defaults and Bibles as new edits instead of swapping the file. Why: an old file keeps old `sync_pushed`/`sync_seen`, so the next sync would merge every newer change from the folder back over it.
- 2026-12-05: Restoring a backup is refused while sync is on. Why: user's call; a restore must not reach the other PCs by surprise (it rewrites and deletes songs, themes and Bibles there too).
- 2026-12-05: Sync holds back a file it can't read instead of failing the round, and checks every asset against its hash. Why: one corrupt or newer-version entry blocked all sync for that PC, and a half-downloaded asset was kept forever.
- 2026-12-05: Sync folder compaction: each PC folds only its own files (latest per item + 90 days) after 50 files; a PC offline >30 days with unsent edits asks to send them or discard and resync. Why: the folder grew one file per push forever; a stale PC's old edits could overwrite newer fixes silently.
- 2026-12-05: Sync and backup actions only from the PC, never from a phone (loopback check). Why: no PIN on the remote; a phone could discard a PC's library.
- 2026-12-05: "Away" means no news from the other PCs (a new change file or daily heartbeat `<machine>.alive`) for 30 days, not an unreachable folder; while silent, own edits are held back, and the question fires on the round that brings the others' edits, before pushing. Why: Drive/Dropbox mirrors are always reachable, so the old check never fired and months-old edits uploaded blindly.
- 2026-12-06: The phone's header picker switches the active logo instead of the on-air theme. Why: user's call; the crew changes the logo from the phone, themes from the PC.
- 2026-12-07: Auto-update: repo goes public; Windows ships NSIS instead of MSI (updates without admin); CI uses tauri-action (replaces the 2026-11-28 "no tauri-action").
- 2026-12-07: Update status travels in the live state like sync (no `GET /api/update`), restart is `app.restart()` (no process plugin).
- 2026-12-07: Debug builds use their own data folder (`…app-dev`) and `tauri dev` uses port 7778. Why: dev was syncing to the production folder, and Vite could proxy to the installed app's core.
- 2026-12-09: Songbook colours: automatic from a fixed palette by hashing the name (`src/bookColor.js`), optional override in `Settings.book_colors`, synced with the defaults. Why: every PC and phone agree with zero setup; only deliberate choices are stored.
- 2026-12-09: Song search also finds text inside words (trigram index) and forgives typos (edit distance against the indexed words), in titles and lyrics; Bible book names forgive typos too. Both only as a fallback after exact word-prefix matches, and listed after them. Why: wrong or half-remembered spellings under time pressure; the extra hits must not bury the exact ones.
- 2026-12-10: Verse search lives in the reference box (anything that isn't a reference is searched as words) and scans the verses already in memory, no FTS table. Why: one box to learn; ~100 ms per search is enough.
- 2026-12-10: PC-only POSTs (sync, backups, updates) also refuse a request whose `Origin` is neither the app's own nor this server's host. Why: a web page open on the church PC reaches 127.0.0.1 too, and a form POST needs no CORS preflight, so the loopback check alone let any site trigger them.
- 2026-12-10: `Core.app` is optional (`app()` unwraps it) so the live logic can be tested without a window; the real handle is always set at startup.
- 2026-12-10: Runtime status values (what is on air, sync state, busy) are enums with the old JSON names; saved or synced values (theme fields, PDF fit) stay strings so another version's value never fails to parse.
- 2026-12-11: Requirement checks run against throwaway cores the script starts itself (temp data dirs, ports 7791/7792), never the live core. Why: they put things on air, sync and back up; a test must not be able to reach the real library.
- 2026-12-12: The documents index (`docs/index.json`) is parsed entry by entry. Why: `kind` became an enum, and one entry of a kind this version doesn't know made the whole list fail to parse, so it was dropped and overwritten on the next save.
- 2026-12-12: Checks run on every PR, whatever its base, and on pushes to main (`.github/workflows/checks.yml`: build, clippy `-D warnings`, cargo test, i18n, ui-lint, requirement checks); the installer workflow stays separate. Why: the stacked review PRs had no checks at all; each PR of a stack is checked on its own.
- 2026-12-12: UI checks use Playwright (`@playwright/test`, dev only) against a throwaway core + Vite, Chromium always and WebKit in CI. Why: a dozen click-through flows need auto-waiting and locators; the hand-written CDP in `ui-shot.mjs` stays for screenshots.
- 2026-12-12: The logo in use is kept even when the logo list doesn't have it (it shows as no logo until the list has it again); validation used to clear it. Why: «discard and resync» empties the list until the folder's comes back, so the per-PC choice was lost (found by the new end-to-end check).
- 2026-12-12: Tests first: a feature or fix starts with a failing check (CLAUDE.md rule). Debug builds get `/api/debug/link` so the UI checks can add documents without the native dialog.
- 2026-12-21: With preview on, switching the Bible opens the chapter in preview in the new translation; the verse on air keeps its old slides until a slide goes on air (`keep_air` on `/api/bibles/use`). Why: the user wants a translation switch to behave like a chapter pick, never a surprise change on the projector. Going back (Esc, «Versetto in onda») undoes the switch, so the picker matches what is on air.
- 2026-12-21: The verse on air keeps a handle on its own Bible (`Live.bible`, an `Arc<BibleIndex>`): Next/Prev roll into the next chapter in the translation on air, never the one made active meanwhile (by a switch in preview or by sync). Only a device's own switch is undone when its preview is left (remembered in `live.svelte.js`), so two PCs never undo each other's switch through sync.
- 2026-12-21: The song editor never overwrites a change it hasn't seen: with no unsaved edits it reloads the song when it changes elsewhere, with unsaved edits it warns (saving then wins, the other version stays in history). Why: sync and restores used to be undone silently by the next save.
- 2026-12-21: Settings → Loghi never touches the active logo, not even when the logo in use is deleted (it then shows as no logo, as after sync); «In uso» reads the live state. Why: Settings' copy goes stale when a phone picks a logo, and its save overrode the phone's pick.
- 2026-12-21: Settings → Generale groups follow the song list's songbook pattern minus colour: plain title with an icon, settings hanging from a grey line, one column. Never boxes, tinted bars, two columns or accent blue (user rejected each; blue already means selected). Who a setting applies to is a tag beside the title, not a sentence under it.
- 2026-12-21: Every Settings tab carries a scope tag: «Solo questo PC», «Questo PC e i suoi telefoni» or «Tutti i PC sincronizzati», beside the section title. Why: one glance tells a crew member whether a change stays on this PC or reaches every church PC; the sentences saying so were dropped.
- 2026-12-22: Scope tags are icons, not words (`Scope.svelte`: monitor, monitor + phone, cloud), with the wording kept as tooltip and accessible name; this replaces the text labels of 2026-12-21. Why: user's call, to try lighter headings.
- 2026-12-22: App shortcuts moved from Ctrl (and Cmd) to Alt (older entries saying Ctrl mean Alt now). Why: Ctrl shortcuts broke normal text editing. Alt only with Ctrl up (`isMod`), because Windows reports AltGr as Ctrl+Alt.
- 2026-12-22: Settings opens on the last tab used on this PC (`localStorage` `churchdisplay-settings-tab`), Generale the first time or if the stored tab no longer exists. Why: the user found landing on Temi every time tedious; Generale is the safest start for an untrained crew.
- 2026-12-22: The sync status shows only rounds longer than 1 s, then for at least 1 s (show delay + minimum visible time, `syncShown`). Why: quick rounds every 2 minutes made the header flicker. In the web UI, not the core: the core's state stays truthful. Exception: «Sincronizza ora» shows at once (`syncNow`), because a click with no reaction looks broken.
- 2026-12-21: The phone remote can be switched off per PC (Settings → Generale, default on, stored in the library's meta like `update_auto`). Off = the `pc_only` middleware refuses every non-loopback request and phone websockets close on the next broadcast; the listener is never rebound. Why: simplest way to lock the LAN out at runtime with no restart; the PC's own windows talk to 127.0.0.1 so they never notice. The status shows a hollow grey dot, not red: off is a choice, not a fault.
- 2026-12-22: The remote and «Controlla aggiornamenti» switches are saved with the other settings (`POST /api/settings`, waiting for «Salva» with autosave off); their own endpoints are gone and `POST /api/settings` is PC-only. Why: the user wants every Settings switch to follow autosave; a phone that could post settings could switch the remote off.
- 2026-12-13: A song title already in the songbook is a "possible duplicate" only when one of the two is unnumbered. Why: numbered hymnals may hold two songs with one title.
- 2026-12-13: No drag-and-drop onto the Import screen; the file picker takes many files. Why: the window's drop handler belongs to PDF/video, and songs would need their own path-reading route.
- 2026-12-13: Song import from other software = parsers for the open formats only (OpenLyrics, OpenLP DB, OpenSong, ChordPro, plain/CCLI text); EasyWorship, ProPresenter and the rest go through OpenLP (it imports ~20 formats and exports OpenLyrics). Why: no church asked for a native one, and their formats are binary/RTF/protobuf.
- 2026-12-13: Imported songs without their own id get a SHA-256 of format + songbook + title + lyrics. Why: re-importing the same file must show «già presenti», not double the library.
- 2026-12-22: The `.txt` fallback refuses files whose first line is clearly another format's header. Why: real SongBeamer, CSV and RTF exports came in as songs with their headers as lyrics.
- 2026-12-13: No deuterocanonical books: Bible imports keep the 66 books and skip the rest with a warning. Why: the user's choice; the model, typing aliases, book order and panel all assume 66.
- 2026-12-22: No automatic search for other programs' libraries on the PC, for now; files are picked by hand. Why: import happens once per church, so it saves little. If it comes back: check the known data folders (OpenLP, OpenSong, VideoPsalm), never the registry or the whole disk.
- 2026-12-22: History and undo live in one page, Settings → Cronologia, not in a panel per tab nor as buttons in the sync log. Why: user found those out of place (they pushed the settings down, Loghi showed songbook colours, the log became a list of actions); an untrained crew needs one place to look, whichever PC made the change. Replaces the unmerged `feat/defaults-history` and `feat/sync-undo`.
- 2026-12-22: The synced defaults are listed and put back item by item (one colour, one logo), though they travel as one value. Why: bringing back a logo must not revert the songbook colours.
- 2026-12-22: Saves of an item by one PC less than 10 minutes apart are one change. Why: autosave writes many versions, and undoing only the last one left the other PC's half-finished edit.
- 2026-12-14: Performance work starts from written limits (CLAUDE.md); only what misses one is optimised.
- 2026-12-14: Never wait for `db` while holding `live`; song open and search use a second, read-only connection. Why: a sync merge holds the write one ~1 s.
- 2026-12-14: The client applies only the live fields whose JSON changed. Why: sync resends the whole state many times a round.
- 2026-12-14: Projector backgrounds (blur included) are drawn once at window size. Why: WebKitGTK on the CPU redoes blur and scaling on every fade frame; it has no canvas `filter`.
- 2026-12-14: Theme and logo images are scaled to 3840 px on their long side at upload.
- 2026-12-14: PDF Next does not wait for the page being drawn ahead; it draws it again (~250 ms, within the limit). Why: making Next wait for the drawing in progress was tried and gained nothing.
- 2026-12-14: DMABUF stays off although fades are smoother with it. Why: video showed no picture on the dev PC, and on the 7 GB laptop a heavy PDF ran the machine out of memory (iGPU buffers; emptying canvases to 0×0 didn't help).
- 2026-12-22: Animated backgrounds are left to the live CSS filter, and GIFs all count as animated. Why: moving matters more than a smooth fade, and telling a still GIF apart isn't worth the code.
