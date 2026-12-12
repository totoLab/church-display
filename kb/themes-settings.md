# Themes and Settings

Code: `src-tauri/src/settings.rs` (model, validation, which theme applies), `api.rs` (`/api/settings`, `/api/assets`,
`window.rs` (`place_output`), `live.rs` (`Cmd::SetTheme`), `src/Screen.svelte` (rendering), `src/Settings.svelte` (the screen).

## Logos

`Settings.logos` (`Logo {id, name, image, full, plain}`) + `active_logo`: not part of themes. The list syncs inside the `defaults` change; `active_logo` is per PC (like the monitor: not synced, not restored, kept by a resync) (`Defaults.logos` is an `Option`: `None` = logged by an older version, keep this PC's list). `Theme.logo*` are legacy fields, read once by `Settings::migrate_logos` (ids derived from the image hash + switches, so every PC migrating gets the same list; flag `meta.logos_migrated`). Menu endpoint: `POST /api/logo` `{active}`.

## Model

- `Theme`: font (sans/serif/condensed), size %, text colour, text effects (below), shadow, background colour, background image (asset hash),
  blur, brightness, tint colour + strength. All values are validated in the core
  (`Settings::validated`): colours must be `#rrggbb` and asset refs 64 hex chars, because they end up in CSS/URLs on every screen.
- `Settings`: themes, `default_theme`, `bible_theme`, `pdf_theme` ("" = global default; shown as «File», used by PDF and video), `book_themes` (songbook name → theme id),
  `output_monitor` ("" = automatic). Saved whole as JSON under `meta.key = 'settings'`. Unreadable saved settings fall back to
  defaults instead of failing startup.
- Which theme is on air: live pick → songbook/Bible default → global default → first theme (`Settings::theme_for`).
  The resolved theme travels inside the live state (`live.theme`), so the projector needs no extra request.
- Lock order in the core: `live` before `settings`.

## Text effects

Fields: `weight` (light/normal/bold), `italic`, `uppercase`, `outline` + `outline_color`, `shadow` + `shadow_color`,
`shadow_opacity`, `shadow_blur`, `shadow_distance`, `align`, `valign` (middle/top/bottom), `line_height` (% of 1.3),
`letter_spacing`, `band` + `band_color` + `band_opacity`. Sizes are in 1/100 em, so they scale with the auto-fit.
- Themes saved before these existed load with the defaults (`#[serde(default)]` takes them from `Theme::default()`);
  `Screen.svelte` and `Settings.svelte` also fall back per field, because an old theme can reach them before the core resaves it.
- Outline: the text is drawn twice in one grid cell (`layers` snippet in `Screen.svelte`): a back copy with
  `-webkit-text-stroke` (twice the width, only the outer half shows) and the shadow, and the plain letters on top.
- **Gotcha (WebKitGTK):** never use `paint-order` on text. WebKitGTK (the Linux webview) drops `text-shadow` on any element
  with `paint-order` set, so the shadow colour seemed to do nothing in the app while Chromium screenshots looked right.
  Found with `tools/wk-shot.py` (see debugging.md).
- The reference strip uses the same font, colour, italic, outline and shadow as the text, not caps, weight or band.
- **Gotcha (auto-fit):** the fit loop measures the text block's own height, not `scrollHeight`. With `valign: bottom`
  (`justify-content: flex-end`) the overflow goes upwards, `scrollHeight` never counts it, and the first lines were cut off.

## Transitions

Fields: `transition` ("fade" | "rise" | "none"), `transition_ms` (100–2000, default fade 400). Only `Screen` with `animate`
(the projector, and the big preview in Settings with its "Prova nell'anteprima" button) plays them; operator previews,
thumbnails and the editor's measuring copy cut instantly.
- Each layer is its own `{#key}`: background (colour + image + tint), text-or-logo, reference, blank overlay. Only what
  changed animates, so a song's reference stays still from verse to verse; old and new copies overlap (absolute layers) =
  crossfade. Blank is a black overlay that fades in, not a background swap.
  Nothing is drawn under it (content and reference are removed, `logo_plain` stays black), or Blank ↔ Logo shows
  the stale slide through the fading overlay.
- **Gotcha (Svelte local transitions):** a `transition:` only plays when its *own* block is created/destroyed. Elements inside
  an `{#if}` inside the `{#key}` need `|global`, or a key change destroys them with no animation.
- **Gotcha (auto-fit during a crossfade):** two `.fit` copies exist at once, so the fit loop is an `{@attach}` per element,
  not `bind:this` + one effect (the outgoing copy could steal or null the binding).
- The fade multiplies the element's own opacity (the reference is 0.85), otherwise it ends at 1 and snaps back.
- Verified with a CDP probe sampling opacities every 80 ms on the projector view (Chromium); not yet watched in WebKitGTK
  (Svelte uses the Web Animations API, which WebKitGTK supports).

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
- Per-theme reference style beyond show/position/align/size: not requested yet.
