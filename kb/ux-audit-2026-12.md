# UX/UI coherence audit (2026-12-10)

Method and tools; findings ranked 1 = could break a Sunday, 2 = confuses the crew, 3 = cosmetic.

## Tools (all in `tools/`)
- `ui-lint.mjs`: hex colours outside `theme.css` and icon-only buttons without `aria-label`. Mark intentional colours with a `lint-ok` comment. Run before a PR.
- `ui-matrix.mjs`: every main view × sizes × light/dark → contact sheet. Needs a throwaway instance (debugging.md §2b). The headless browser is English, so Italian text isn't covered.
- `seed-worst-case.mjs`: synthetic worst-case songs (long/unbroken titles, 60 strophes, emoji, 300 songs). Refuses ports 7777/7778.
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

NOT verified yet (needs a manual or scripted pass, listed so nobody assumes they passed): songs ordered by number inside a songbook; Bible search (20 hits, typo-tolerant book names, `gv 3 16`); startup screen choice; logo library and per-PC active logo; transitions; on-screen reference; PDF (trim, zoom, fit); video (play on air, Blank/Logo pause); preview mode and Esc; autosave switches; sync, 30-day guard and restore refusal; update check opt-out; remote layout menu. Grep is not evidence here: nearly every keyword appears in a dozen files.

## Not done yet
Visible Italian text outside `t()`; shortcut lists vs `KEYS` check; Italian-language shots; WebKitGTK pass (`wk-shot.py`); empty/error states (missing PDF/video, failing sync/backup); requirements checklist; scripted Sunday run; hallway test on Windows.
