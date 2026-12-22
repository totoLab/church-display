# 2026-12-21 — Remote on/off switch

- Asked: an option in Settings to disable remote access; then «0 telefoni» should say disabled and change colour.
- Later (2026-12-22): `/api/remote` and `/api/update/auto` replaced by `Settings.remote` / `.update_auto`, so both follow autosave. Lines below describe the first version.
- Done: `/api/remote` (PC-only) stores `remote` in meta, sets `Live.remote_off`; `pc_only` (now `from_fn_with_state`) returns 403 to any non-loopback peer while off; `client()` drops LAN websockets when it sees `remote_off`. Operator hides the QR; LiveStatus shows «Telecomando disattivato» with a hollow grey dot.
- Checks: `tools/check-requirements.mjs` (phone via the LAN IP: can't switch it, dropped + 403 when off, PC still served, served again when on); `tests/ui/settings.spec.js` (switch hides QR, status text).
- Gotcha: after `POST /api/remote` the watcher's state arrives a beat later; wait with `until` before asserting on `wa.state`.
