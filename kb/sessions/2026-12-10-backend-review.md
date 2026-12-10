# 2026-12-10: backend review, PR 1

Reviewed the Rust core for readability and cleanliness. Fixed: Origin check on PC-only POSTs (see decisions), `delete_bible` of a Bible already gone counts as done (the route's "in use" message was wrong for it), JSON `{error}` everywhere, stale comments. Left: the backups folder path still goes to phones (Settings shows it).
Planned next: shared helpers, `sync::run` split, one `ApiError` type, split main.rs.

PR 2 (helpers): `util.rs` holds `now_ms`, `sha256`, `is_hash` (lowercase only), `write_atomic`; `Defaults` moved to settings.rs with `apply_to`, so a new synced field is added in one place.

PR 3 (sync::run split): `run` is ~40 lines over named steps (scan, gate/decide, copy_assets, push, pull, sync_bibles); the 30-day away rule is the pure `decide`, unit-tested.

PR 4 (ApiError): routes return `Result<Json<T>, ApiError>` and use `?`; DB, file and JSON errors become a 500 by themselves, validation 422, "sync is on" for a restore 409. `Db::atomic` makes a backup restore all-or-nothing (`store_bible` uses a savepoint so it nests).

PR 5 (split main.rs): `api.rs` (routes, ApiError, middleware, `router()`), `live.rs` (`Live`, `Cmd`, `Core::apply` and its helpers), `window.rs` (projector placement, monitor watcher, drag and drop); `main.rs` keeps `Core`, the sync loop and startup. `Core.app` is an `Option` behind `app()`, so tests build a `Core` without windows (tests for `apply` and the phone count live in live.rs). Lock order is written on `Core`. The phone count lives only in `Live.phones`. The "busy: backup" state is only set when a daily backup is really made.

PR 6 (status enums): `Kind` (what is on air, also a document's kind), `SyncStatus` and `Busy` replace strings. Same JSON names (one test pins them, `""` for nothing), so the pages are unchanged. Theme fields (font, weight, align, transition…) stay strings on purpose: they are saved and synced, and a value from another version must fall back to a default, not fail to parse. The PDF `fit` stays a string for the same reason on the command side (an unknown `fit` is ignored while the rest of the command applies).
