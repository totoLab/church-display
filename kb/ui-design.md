# UI design

Design canvas (private to the project owner): https://claude.ai/code/artifact/27a08d54-e899-4112-b2c3-0ab17470ee20
Artboards: PC · Canti, PC · Bibbia, Telefono · In onda / Canti / Bibbia, Proiettore.
The canvas uses invented placeholder lyrics; the app was built from it, then changed as listed below
(the canvas was not updated for those later changes).

Design system (extracted from the code at 22ab44a, private to the project owner): https://claude.ai/code/artifact/820630f7-647b-442f-8dbd-25d8f18054eb

Contrast (fixed 2026-11-25): `--border` was 1.5:1 / 1.8:1 on `--panel`, too faint for the edge of a button. Clickable edges
(buttons, selects, column splitters, monitor cards) now use `--control-border` (#848c99 light, #6b7280 dark: 3.2:1+ on panel and bg);
`--border` stays for dividers and frames. The remote's active tab text moved from `--accent` (3.7:1 on the dark panel) to `--accent-ink`.
Font: Inter ships with the app (`@fontsource-variable/inter`, weight axis only, family `Inter Variable`), imported once in
`main.js`; both the UI and the projector's "Senza grazie" stack name it first. Before, most machines silently used `system-ui`.

Visual review (2026-11-28):
- Text inputs have a grey edge like selects; only the focused field turns blue (before, every input was always blue, so none looked active).
- Schermo vuoto and Logo share one style: outline when off, red when on (`.dark` and the `--strong-*` tokens are gone).
- Under Schermo vuoto or Logo the slide list (PC and phone) still frames the slide that will come back, dashed red, tagged «NASCOSTA» instead of «IN ONDA», so Next/Prev while blank are never blind (2026-12-12; before, the frame vanished).
- `.scrolls.flush` for a list in a 16px-padded column: the scrollbar sits in that padding, so the list's right edge lines
  up with the search box or title above it (song list, slide list, song editor).
- Column splitters use `--border` at rest (they were the heaviest lines on screen), darker on hover, blue while focused/dragged.
  The padding is `16px - --sbw`, the scrollbar width measured in main.js (0 with overlay scrollbars, as on WebKitGTK).
- One small-label style: 0.75rem, bold, uppercase, letter-spaced, muted (IN ONDA, TEMA, Bible picker labels, Settings preview captions).
- Help sheet: one `<kbd>` per key (keys in `KEYS` are split on two spaces; "oppure", "/", "…" go between chips), fixed key column in every group.
- Settings: a back arrow left of the title closes it (Esc too); sliders are styled (the native dark track was the brightest thing on the page).
- Settings → Generale skims by groups (2026-12-21), in the order Lingua, Anteprima, Salvataggio automatico, Aggiornamenti, Registro (most used first), like a songbook in the song list: a plain title with a muted icon before it, the group's settings hanging from a grey `--border` line under it (indented under the icon). One column. Who it applies to is a small grey icon tag beside the title (`Scope.svelte`: monitor = this PC, monitor + phone = this PC and its phones, cloud = all synced PCs; the words are its tooltip and accessible name) instead of a repeated sentence. The same tag runs through every tab (global `.scope` in theme.css): Temi, Tema per contenuto, Loghi and Importa show the cloud; Schermo, Sincronizza, Backup and Registro the monitor. A checkbox's explanation sits indented under its label text. User's calls: no boxes, no tinted title bar, no second column, no blue (blue means selected in Settings).
- Bible book names over 14 characters take a full row (1/2 Tessalonicesi didn't fit), with ellipsis + title as a fallback.

## Principles

- Built for a rotating crew with no training: big obvious controls, Italian labels (English with the IT/EN switch later).
- High contrast, explicit colours on every control. Light and dark palettes in `src/theme.css`, picked per client by
  `prefers-color-scheme`. The projector is always white text on black.
- Touch targets ≥ 44 px on the phone.

## Icons (`src/Icon.svelte`)

Lucide icons via `@lucide/svelte` (bundled at build, nothing downloaded at runtime), `aria-hidden`, always next to a text label: the crew reads words,
the icon helps them find the button again. Icon-only only for the editor's ↑/↓ (they have `aria-label`).
`theme.css` lays out any `button:has(> .icon)` as an inline-flex row; components can stack it (Schermo vuoto / Logo, phone tabs).
Not given icons: list rows, number grids, Bible step/testament toggles, Yes/No confirmations, "usa N" links.
To add one: import the Lucide component in `Icon.svelte` and map a name to it in `I`; callers keep `<Icon name="…" />`.
Sync status (`LiveStatus.svelte`): `cloud-sync` with only its arrows spinning while syncing, `cloud-check` when synced, cloud-off on error.

## PC operator (`src/Operator.svelte`)

Header: name, **Canti | Bibbia** tabs, connection + "N telefoni connessi".
Tabs never lose what was typed: panes with inputs stay mounted and are hidden with `hidden` (see decisions, 2026-11-30). New tabbed UI should do the same.
No layout shift on Canti ↔ Bibbia: one left-column width for both tabs, one shared `.search` box style in `theme.css` (same height, font, caption above it), and the Bible's result/hint line keeps a fixed height while typing. The Settings header is 64px like the operator one. Keep new tabbed UI to the same rule: same frame, only the content changes.
Three resizable columns (drag the dividers or ←/→ on a focused divider; widths in `localStorage`):
Size limits (layout review 2026-11-28): the window can't go below 960×600 (`tauri.conf.json`). Side columns are
`minmax(200px, saved width)` and the middle `minmax(340px, 1fr)`, so a narrow window shrinks the sides instead of
crushing the slides (dragging alone used to guarantee this, resizing the window didn't). Titles in the song list
wrap anywhere (an unbreakable name made the list scroll sideways); the on-air title stops at 2 lines (full on hover).
Settings tabs sit in a left column, 268px so the labels never wrap and the muted Alt 1…9 hints stay visible (user's call: no icon rail, no hover-only hints, both would break CLAUDE.md rules). Temi is editor | preview: the preview column is resizable like the operator's (drag the divider or ←/→ on it; `localStorage` `churchdisplay-settings-preview`, default `clamp(340px, 28vw, 460px)`, at least 300px, and the editor keeps 420px, so a narrower window shrinks the preview first): theme cards wrap across the top, then Nome + an Azioni menu (Duplica, Cronologia, Elimina set apart in red), then sub-tabs Testo/Ombra/Disposizione/Sfondo/Riferimento/Transizione with Ripristina predefiniti (images are kept). Under 1250px the preview becomes a strip on top. Sliders carry an editable number; colours carry a hex field and offer the colours other themes use (`<datalist>`, swatches in Chromium only); controls that depend on a toggle are greyed (disabled `<fieldset>`), not hidden. Delete shows a toast with Ripristina for 8 s. A failed save puts a red dot on the tab. Settings reopens on the last tab used on this PC (`localStorage` `churchdisplay-settings-tab`; Generale the first time). The operator header drops the
"Alt ," hint under 1100px (with sync on, the two status chips pushed the page 13px sideways at 960). Settings tabs
other than Temi use the full window width (no 760px cap); label/value rows keep the value next to its label
(`max-content` + ≤ 420px) instead of flinging it to the far edge. Every list scrolls on its
own; the right column scrolls as a whole when short (QR goes below the fold under ~800px height).

1. **Left: search.**
   - Canti (`SongsPanel.svelte`): one search box (title, lyrics or song number); songbooks as expandable toggles with
     their songs underneath in song-number order; searching keeps the same grouping with only matches.
   - Bibbia (`BiblePanel.svelte`): typed reference resolved live ("→ Giovanni 3:16", Enter shows it), plus
     Libro → Capitolo → Versetto grids. Above the books, an **Antico | Nuovo** switch (both always visible, full words on
     the phone); it follows whatever goes on air, so a typed `sal 23` flips it to Antico.
     With more than one Bible saved, a **Bibbia** dropdown sits on top (PC only, not the phone; no shortcut: a rare,
     deliberate choice); switching re-shows the verse on air in the new translation.
     Books are grouped by section, each with a coloured heading and a colour stripe/tint on its buttons (AT: Pentateuco,
     Libri storici, Libri poetici, Profeti maggiori, Profeti minori; NT: Vangeli, Atti, Lettere di Paolo, Lettere generali,
     Apocalisse). Sections are by book number (66-book canon); other numbers fall into "Altri libri". Always two columns;
     long names wrap. Clicking a verse sends it live.
2. **Middle: the item on air** (`SlideList.svelte`), or the **preview** when Settings → Generale → Anteprima is on
   and a song/verse was picked that isn't on air: top row **Canto / Versetto / Documento in onda** (Esc; a quiet muted text button, breadcrumb-like, title of what is on air on hover) when something
   is on air, else a blue «ANTEPRIMA» badge; no Go live / Close buttons (user asked: the slide click, Invio and Esc
   are enough; the hint under the slides says so), slides with the picked one in a blue (accent) border, never the on-air red. A click on a slide puts the item on air
   at that slide; then the column shows the on-air list again. The preview comes from `GET /api/preview` (core lays it
   out with the same `load_song`/`load_chapter` as on air) and is local to that operator window (or phone). Picking the item that
   is already on air shows the on-air list, not a preview. A double click on a song in the left panel skips the
   preview and puts it on air. The phone follows the PC's setting: a pick opens in its In onda tab (ANTEPRIMA badge in the
   header, «… in onda» button), a tapped slide goes on air; the In onda tab button closes it. Switching the Bible
   with preview on (PC) is a chapter pick: `POST /api/bibles/use` with `keep_air` leaves the on-air slides alone and
   answers the on-air chapter; the panel previews its own picked chapter, or else that one, in the new translation. Leaving the preview without going on air (Esc,
   «… in onda», the phone's In onda tab) undoes this device's own switch (`useBible`/`leftPreview` in
   `live.svelte.js`; any `show_*` sent makes it stand); switches from sync or another device are never undone. A
   chapter in preview reloads when the active Bible changes, and on closing a preview the Bible pickers go back to the
   verse on air (`live.chapter`).
   On air, a 3 px progress line sits above the list (`.progress` in `theme.css`; hidden in preview).
   Without preview: title + songbook·number (or translation), every slide stacked in
   one column with its label (S1, Rit., 3:16); the one on air has a red border and "IN ONDA"; the list follows it.
   Keyboard hints under it (see "Keyboard shortcuts" below) and a **Tutti i tasti ?** button for the help sheet.
3. **Right: live.** On-air preview (no next-slide preview: removed 2026-11-28 on request), **Schermo vuoto** and **Logo** buttons, QR code + URL for the phone (hidden when the remote is off in Settings → Generale; the header then shows a hollow grey dot and «Telecomando disattivato»)
   (flows straight under the buttons; the URL breaks only after a `/`).

## Keyboard shortcuts

One help sheet lists them all: **?** or **F1**, or "Tutti i tasti" under the slides (`KEYS` in `Operator.svelte`).
- **On air** (`liveKey` in `live.svelte.js`, shared by the operator and the projector window, so a stray click on the
  projector or a presenter clicker still works): → ↓ PgDn Space next · ← ↑ PgUp previous · Home/End first/last ·
  1–9 verse S1–S9 (songs) · R next chorus, wrapping (labels Rit./Coro/Chorus) · B or . blank · L logo · Esc (nothing to close: no preview, editor or field) scrolls the list back to the slide on air, Operator only. Ignored with
  Ctrl/Alt/Cmd held (Ctrl L must not show the logo) and while typing in a field, except PgUp/PgDn in a search box.
  PDF on air (checked first): + or = zoom in · - zoom out · 0 whole page · F next layout (adatta → riempi → larghezza) ·
  M trim margins on/off · Shift + arrows move the zoomed page a fifth of the screen, Shift + PgUp/PgDn a whole screen
  (plain arrows and PgUp/PgDn still change page, so presenter clickers work).
  Video on air (checked first): Space play/pause · ← / → −/+ 5 s · Home back to the start. PgUp/PgDn and B/L as always
  (a video is one slide, so next/previous do nothing).
- **Settings:** Alt , opens them (not while the help sheet is open); Esc or Alt , again closes.
  Inside, Alt S saves when autosave is off (Settings' handler is `onkeydowncapture` and `preventDefault`s, so the song
  editor underneath ignores the same Esc / Alt S). Alt 1…9 picks a tab in nav order (1 = Generale, 2 = Temi, 3 = Tema per contenuto, 4 = Loghi, 5 = Schermo … 7 = Importa, 8 = Backup, 9 = Cronologia) and Alt ← / → steps through them (wraps; not in a field, where it jumps by word).
- **Search:** Alt K focuses the search box of the tab showing, selects its text and flashes it (`.flash` in `theme.css`).
  Alt ← / Alt → step through Canti / Bibbia / File (no wrap; also Alt 1 / 2 / 3) and focus that search; not in
  the editor's fields (word jump). Alt O opens the file picker in File.
  In the song search, ↓ ↑ move a highlight through the hits in display order, Enter shows it (the first by default);
  in the Bible box Enter shows the typed reference, or, when words found several verses, the one picked with ↓ ↑
  (the first by default). Enter then leaves the box, so the arrows drive the slides at once;
  Esc clears the box and leaves it.
- **Preview** (only while one is open and the editor is closed): Enter = put the picked slide on air · Esc = close.
  Not on a focused button (Enter would click it), so a clicked song/verse button is blurred when the preview opens.
- **Editor:** Alt E edits the song on air (or the one in preview) · Alt S saves · Esc closes, or answers "Resta"/"No" when a confirmation is
  showing (it used to discard on the second Esc). Esc in a search box or on the help sheet is `preventDefault`ed and the
  editor skips events with `defaultPrevented` (Svelte's delegated input handlers run before `svelte:window` ones).

## Phone logo picker

The phone's On air header has a logo picker (a select: logos + Nessun logo; `POST /api/logo`). It replaced the theme picker on 2026-12-06 on request: the theme of what is on air is changed from the PC. (the "Connesso" word is hidden under 500 px to make room).

## Documents (PDF)

See [pdf.md](pdf.md) for how it works. Preview, double click and the progress line work as for songs. UI: a third operator tab **File** (icon `file`): search box (Alt K works,
Enter shows the first hit), then the documents, most recently used first (first-page thumbnail,
name, page count, an × with an inline Chiudi / Annulla; closing never touches the file; a missing file is greyed «File non trovato»). Empty: a dashed drop zone that also opens the picker.
**Apri file… Alt O** (PDF, MP4, WebM) is in the header, where "Nuovo" sits on the Canti tab.
A video shows a film icon and its length; on air, the live column gets a seek bar, Pausa/Riproduci and Dall'inizio
(`VideoBar.svelte`), which on the phone replace previous/next.
Dragging a file anywhere over the window switches to File; the panel shows a dashed "Rilascia per aggiungere" veil.
Import progress sits above the list ("Preparazione pagine 3 di 12…", a thin bar); failures stay there with an ×.
Middle column: the pages as a thumbnail grid (~150px columns), the page on air framed like a card on air.
Live column: a map-style − / % / + cluster floats in the preview's bottom-right corner (the % shows the whole page
again), and one row under it: a segmented Adatta | Riempi | Larghezza and a Margini toggle (pressed look when on). No
hint text: the floating zoom says "this is a viewer", and the preview shows the grab cursor only when the page is
bigger than it (dragging then moves the page). Wheel zooms about the pointer, double click shows the whole page.
Phone: a fourth tab File (list only), the live tab shows the page grid in
two columns, and one slim row above Indietro/Avanti: a − / % / + group (tap the % = whole page) and the current layout
(tap = next layout).

## Song editor (`src/SongEditor.svelte`, PC only)

Shown **in the middle column**, so the song list (left) and the live column (right) stay visible. Opened from
**+ Nuovo canto** or **+ Nuova raccolta** (in the top bar after Canti | Bibbia, only on the Canti tab),
**Modifica canto** above the song on air, or a row under **Canti eliminati**.
- While it is open, clicking a song in the list **opens it in the editor** instead of sending it live (a blue note says so;
  the edited song is highlighted). Unsaved changes → "Esci senza salvare / Resta" in the editor's footer.
- **Testo:** Titolo; Raccolta = dropdown of songbooks + "+ Nuova raccolta…" (`BookPicker.svelte`); changing it moves the song.
  Numero: a new song gets the **next free number** (max + 1) of its songbook until the user types one; a number already
  used in that songbook shows "è già di «…»" with **Usa N**. One card per slide (label, ↑ ↓, Copia, Togli), **+ Strofa** / **+ Ritornello**.
- **Incolla tutto il testo**: paste a whole song; a blank line starts a new slide. A block whose first line is only
  "Rit." / "Ritornello" / "Coro" / "Chorus" becomes a Rit. slide; "1." / "Strofa 2" headings are dropped; the rest are S1, S2…
  Empty song → "Crea N diapositive"; otherwise "Sostituisci il testo" or "Aggiungi in fondo" (verse numbering continues).
- **Too long for the screen**: each slide is drawn on a hidden 640×360 `Screen` with the theme on air; `Screen` reports
  the font size its fit loop ended at (`bind:fit`, in cqh, 0 = doesn't fit at all). Under 5.5 cqh × theme size (≈60 px on
  1080p, about 10+ lines) the card warns, with **Dividi in due** (at the blank line nearest the middle, else the middle line).
  On the real library about 1 slide in 1500 is flagged.
- **Copia in un'altra raccolta** (needs no unsaved changes): saves a copy with the next free number there and opens the copy.
- **Explicit Salva (Alt S)**: each save is a history entry. Optional **autosave** (Settings → Generale, per PC, off by
  default): 2 s after the last edit, once there is a title and a songbook; it doesn't reload the song (cursor stays), and
  with it on, closing or opening another song saves instead of asking. **Aggiorna lo schermo** once saved, and only while this song is
  on air: saving never touches the screen; this button puts the saved version on screen on the same slide (a typo fix
  mid-service). Showing a song is the list's job, so the editor has no "show" button for songs not on air. Elimina canto with inline confirm.
- **Cronologia:** every version (date, title or "Eliminato", this PC / other PC); **Ripristina questa versione** appends it as
  a new version. Stacks vertically when the middle column is under 560 px (container query).
- The phone never shows edit controls.
- Sideways (landscape on a touch screen: phones and tablets, not PC windows; button heights are capped and sit at the bottom
  of the column, within thumb reach on a tablet): tabs become a left rail, Indietro / Avanti (double height) /
  Schermo vuoto / Logo a column on the right, title and subtitle share one line. The Bible tab on a sideways phone splits in two: Bible picker, reference + Mostra and the
  Libro / Capitolo / Versetto steps stacked in a 250 px left column, the active grid (10 numbers or 2 books per row) filling the right
  one and scrolling alone (stacked, the search block alone was ~340 px, so the first book started below the edge).
  CSS only. The rail is on the left so a thumb reaching for Avanti can't change tab.
  The header's layout button (columns icon, sideways only) puts each column on the left or right, both on one side
  allowed; stored per device in prefs (`railSide`, `controlsSide`), e.g. for left-handed readers. A tap outside closes it
  (`<details>` doesn't by itself; window `pointerdown`, because iOS doesn't bubble clicks on plain areas).
  A tablet held upright (portrait, coarse pointer, ≥600 px wide, so not phones) gets the same button with one row,
  Comandi: Sotto / Sinistra / Destra (`uprightControls`, default Sotto). The column look is the `.colctl` class, set
  from JS (`MediaQuery` from `svelte/reactivity`) so both orientations share one set of rules.

## Phone remote (`src/Remote.svelte`)

Bottom tabs: **In onda | Canti | Bibbia**.
- In onda: whole song (or chapter) as a scrollable list following the slide on air (the next slide stays in view below it); tap a card to put it on air;
  Indietro / Avanti and Schermo vuoto / Logo pinned at the bottom. The progress line sits flush under the header.
- Canti: same songbook toggles as the PC, bigger rows. Choosing a song jumps back to In onda.
- Bibbia: Bible picker on top (when more than one is saved), reference box + red **Mostra** button, then Libro → Capitolo → Versetto one step at a time on a phone (`stepped`).
  A tablet (coarse pointer, both sides ≥ 600 px) skips the steps: book | chapter | verse side by side, each column scrolling on its own
  (`sidebyside`), so a long book's chapters can't push the verses off screen. The keyboard-only hint (Invio / Esc) is hidden on touch.
  With preview on, a double click on a verse number goes straight on air, like a song (PC only).
  `BiblePanel` is shared with the PC; anything hidden behind `compact` is a phone gap, so check it when the PC panel gains a feature.

## Projector (`src/Output.svelte`)

Drawn by `Screen.svelte` with the theme on air: background colour/image with effects, text that shrinks to fit,
the reference in a fixed strip at the bottom (or top) edge, so it never moves with the text: `Giovanni 3:16` for a verse,
`12. Titolo (Raccolta)` for a song (no number when it has none). Per theme in Settings → Riferimento: show, In basso/In alto,
alignment, size. The text box keeps the strip clear. Logo shows the active logo from the library list (Settings → Loghi tab, between Tema per contenuto and Schermo: a strip of 16:9 cards drawn by `Screen` like the theme cards, a dashed Aggiungi logo last; clicking a card selects it for the edit row under the strip, never makes it active (marked «In uso» if it is); none = plain black). Each logo has `full` (drops the 15% margin; still `contain`, never cropped) and `plain` (black behind it, default; off = the default theme's background, sent as `live.logo_bg`). The Logo button shows the active logo's thumbnail, and a ▾ in the button's bottom-right corner (operator window) opens a menu to pick another logo or none, and the phone's header has a select for the same; the list itself (add, rename, delete) lives only in the Loghi tab, which can't change the logo in use.

## Changes after the canvas

- Slides stack in one column on the PC too (canvas had two).
- Songbook chips replaced by expandable songbook toggles; search grouped the same way.
- Song numbers from the files' song `ID`; songbooks ordered by number.
- Dark mode added (canvas is light only).
- Columns resizable.
- Header has an **Impostazioni** button opening a full-screen Settings overlay (tabs down the left: Generale, Temi, Tema per contenuto, Schermo, Sincronizza, Importa; opens on Temi). Schermo has an **Aggiorna schermi** button next to Proiettore (re-reads the monitor list, icon spins for at least 0.6 s so the click visibly did something; the core re-places the projector on its own). It also picks what the projector shows at startup (Schermo vuoto by default, Logo, or Sfondo del tema).
  See [themes-settings.md](themes-settings.md).
- Right column: the on-air preview is drawn with the real theme (`Screen.svelte`); a **Tema** picker under it
  switches the theme live.
