# UX/UI coherence audit (2026-12-10)

Method and tools; findings ranked 1 = could break a Sunday, 2 = confuses the crew, 3 = cosmetic.

## Tools (all in `tools/`)
- `ui-lint.mjs`: hex colours outside `theme.css` and icon-only buttons without `aria-label`. Mark intentional colours with a `lint-ok` comment. Run before a PR.
- `ui-matrix.mjs`: every main view × sizes × light/dark → contact sheet. Needs a throwaway instance (debugging.md §2b). The headless browser is English, so Italian text isn't covered.
- `seed-worst-case.mjs`: synthetic worst-case songs (long/unbroken titles, 60 strophes, emoji, 300 songs). Refuses ports 7777/7778.
- `check-requirements.mjs`: starts two throwaway cores itself (ports 7791/7792, temp data dirs, a shared temp sync folder), fills them with synthetic data and checks 84 requirements end to end over HTTP and the WebSocket; exit 1 on any failure. It runs `cargo build` itself; a third core (port 7793) has a file where its backups folder should be, to prove a failed backup stops sync. Runs on every PR in `.github/workflows/checks.yml` (under xvfb-run). The sync folder is written into `meta` with sqlite3 between two starts, because the folder picker is a native dialog.
- `i18n-check.mjs`: was failing (stale `Ctrl 1 … 6` key; Settings has 8 tabs). Fixed.

## Checked and fine
- Phone touch targets ≥ 44 px on On air, Songs, Bible, Files (measured).
- No layout shift of header/tabs/search box between Canti, Bibbia and File at 960×600.
- Long and unbreakable titles and songbook names wrap in the PC list and the phone list.
- Light and dark both render; no icon-only buttons.

## Findings
- 3: `--danger` was never defined; `.away .error` only had its hex fallback (now `--live-ink`).
- 3: sideways tablet remote: Blank icon is smaller than Back/Next icons.
- 2 (decision needed): short sideways phone (≤ ~400 px high) hides the icons on Blank/Logo (`Remote.svelte`, deliberate for space) against the "icon next to label" requirement.
- 3: English wording duplicates (two Italian terms → one English): Versetto/Strofa both "Verse"; "Sincronizzo…" and "Sincronizzazione in corso…" both "Syncing…"; "Schermo intero" / "A schermo intero"; "Destra"/"A destra", "Sinistra"/"A sinistra". Mostly capitalisation or context variants; unify if touched.
- 3: at 960×600 the QR code in the operator's right column sits below the fold (known).

## Requirements checklist (step 5)
Verified by running a throwaway instance (synthetic data):
- Song search: ignores case and accents, matches inside words, forgives a typo (Sesanta → Sessanta), finds by song number and by lyrics.
- Automatic backup exists at first start (kind `auto`), keep = 10 by default.
- Phone: touch targets, long-title wrapping, tab layout (above).
- Decision on short sideways phone icons: left as is. The 120 px button can't hold icon + «Schermo vuoto» (Italian is longer than English).

Verified by `tools/check-requirements.mjs` (2026-12-12, all 84 pass): projector starts blank by default and on the logo when chosen; settings defaults (preview off, no logo); songs ordered by number inside a songbook; a second Bible is added, not replaced; first one is active; active one can't be deleted; switching translation; `gv 3 16`, `1 gv 2`, `sal 3:4-6`, typo in a book name (Giovani); word search capped at 20, active translation only, case/accent-insensitive, typo-tolerant, no inside-word matches; show song/verse, next, blank, logo; the slide's reference is exactly `2. Beta due (Raccolta prova)` / ends in `3:16 (Prova Due)`; preview returns the chapter at the right verse and sends nothing to the air; logo library save keeps the active logo; picking the active logo; daily auto backup + keep 10 + manual backup; restore refused while sync is on; a failed backup is shown and no sync round runs; update check on by default and switchable; two PCs through a folder: songs, both Bibles and the active one, the logo list arrive, while the active logo, startup screen and update switch stay per PC; a phone connects with no PIN and puts Salmi 1:1 on air. Added 2026-12-12: song search (title, lyrics, number, accents, inside words, typo); VideoPsalm import adds only missing songs and keeps edits; song history (old version kept, deleted song brought back); restore brings back edited and deleted songs as new edits, after a backup; rotation keeps the newest N; themes, songbook colours and the Bible/PDF/songbook defaults sync; two-way sync (edit from B, same song edited on both: last edit wins and the other stays in history, a delete); phone over the LAN address: next/previous, a song, blank, logo, switching the Bible, picking the logo, and refused on PC-only routes; startup on the theme background; documents used in place, shown as not found when moved, and Close leaves the file alone. PDF on air (pages, fit, zoom and pan, trim, layout remembered per document) and video (plays when put on air, Blank and Logo pause it, play, seek), with stand-in files: the core only sniffs the first bytes.

Already covered by Rust tests, not repeated: the 30-day offline guard and its answers (`sync.rs`: `long_silence_decisions`, `silent_mirror_holds_edits_and_asks`, …).

Verified in a browser by Playwright (`npm run test:ui`, `tests/ui/`, 24 tests, 2026-12-12): a click on a song puts it on air and the progress bar follows; B, L, digits, End, Ctrl E, Ctrl K, Ctrl 1–3, ? and Esc; no bare-letter shortcut while typing; columns resized by keyboard and drag, remembered after a reload; preview on: a click opens off air, a slide click or Enter puts it on air, a double click goes straight on air, Esc goes back, and a phone pick opens off air in «In onda»; Settings autosave on (saved at once) and off (waits for Ctrl S; leaving asks Salva ed esci / Esci senza salvare / Resta); song editor autosave off (nothing saved without Salva) and on (saved ~2 s after typing); phone sideways layout menu (defaults tabs left / controls right, both sides switchable and remembered), phone upright (no menu, list follows the slide on air), tablet upright (controls below or a side column); English and Italian UI with untranslated lyrics; the projector's reference strip (top/bottom, alignment, stays put between slides) and transitions (fade crossfades, none cuts, previews never animate). Since then the suite has grown to 69 tests (`tests/ui/*.spec.js`, all pass,
2026-12-12): projector rendering (PDF, video, text effects, backgrounds, logo modes), every live/PDF/video key and the help sheet,
the Bible pickers, song list, Logo ▾, song editor, the long-offline question, phone PDF/video/Bible layouts, every Settings tab
(language, preview, startup screen, theme editor → projector, Bible from a file, restoring a backup) and the window log. What
only a person can check: [manual-checks.md](manual-checks.md).

NOT verified by script: PDF and video rendering with real files (pdf.js drawing, trim boxes, video decoding); the real projector window on a second monitor; native dialogs and drag-and-drop; WebKitGTK and WebView2 themselves (Playwright's Chromium ≈ WebView2; its WebKit runs in CI only, not on Arch); whether an untrained crew finds it easy.

## Not done yet
Visible Italian text outside `t()`; shortcut lists vs `KEYS` check; Italian-language shots; WebKitGTK pass (`wk-shot.py`); the rendering checks listed above; scripted Sunday run; hallway test on Windows.
