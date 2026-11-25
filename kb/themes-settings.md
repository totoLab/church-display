# Themes and Settings

Code: `src-tauri/src/settings.rs` (model, validation, which theme applies), `main.rs` (`/api/settings`, `/api/assets`,
`place_output`, `Cmd::SetTheme`), `src/Screen.svelte` (rendering), `src/Settings.svelte` (the screen).

## Model

- `Theme`: font (sans/serif/condensed), size %, text colour, shadow, background colour, background image (asset hash),
  blur, brightness, tint colour + strength, logo image (asset hash). All values are validated in the core
  (`Settings::validated`): colours must be `#rrggbb` and asset refs 64 hex chars, because they end up in CSS/URLs on every screen.
- `Settings`: themes, `default_theme`, `bible_theme` ("" = global default), `book_themes` (songbook name → theme id),
  `output_monitor` ("" = automatic). Saved whole as JSON under `meta.key = 'settings'`. Unreadable saved settings fall back to
  defaults instead of failing startup.
- Which theme is on air: live pick → songbook/Bible default → global default → first theme (`Settings::theme_for`).
  The resolved theme travels inside the live state (`live.theme`), so the projector needs no extra request.
- Lock order in the core: `live` before `settings`.

## API

- `GET /api/settings` → `{ settings, monitors: [{name, width, height, operator}] }`.
- `POST /api/settings` with the whole settings object → the cleaned-up version, or 422 `{error}`. On-air theme follows at once;
  if `output_monitor` changed, the projector window moves.
- `POST /api/assets` (raw image bytes, ≤ 25 MB) → `{hash}`. `GET /api/assets/<hash>` (cached forever: content-addressed).
- WebSocket `{cmd: "set_theme", id}`; `id: null` returns to the content's default.

## Rendering (`Screen.svelte`)

- Everything is sized in `cqh` against the `.screen` box (`container-type: size`), so a 200 px preview and the 1080p projector
  look the same. Blur is defined for a 1080-line screen and scaled.
- Auto-fit: start from a size by text length × theme size, then shrink in 8 % steps until it fits (a long verse shrinks, never splits).
- Effects are CSS filters on the background image only (`blur()`, `brightness()`), plus a tint layer with opacity.
- **Gotcha:** `container-type: size` gives the box no content height. Put a `Screen` in a box with a definite size
  (aspect-ratio in a flex row or block flow). In a grid row sized from content it collapses to 0 and overlaps what follows.

## Output monitor

The Schermo tab lists monitors as "Schermo N" with their system name (GNOME/Wayland names the laptop panel by an EDID code,
e.g. `0x07cb`) and warns on the one the operator window is on. A saved monitor that isn't connected falls back to automatic.
Moving between two real monitors is verified on Windows (see [windows.md](windows.md)), not yet on Linux, see
[linux-wayland-output.md](linux-wayland-output.md).

## Not done yet

- Whether themes sync between PCs (settings are local for now).
- Text alignment/position, outline, per-theme reference style: not requested yet.
