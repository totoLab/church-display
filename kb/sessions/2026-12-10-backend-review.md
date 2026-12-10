# 2026-12-10: backend review, PR 1

Reviewed the Rust core for readability and cleanliness. Fixed: Origin check on PC-only POSTs (see decisions), `delete_bible` of a Bible already gone counts as done (the route's "in use" message was wrong for it), JSON `{error}` everywhere, stale comments. Left: the backups folder path still goes to phones (Settings shows it).
Planned next: shared helpers, `sync::run` split, one `ApiError` type, split main.rs.

PR 2 (helpers): `util.rs` holds `now_ms`, `sha256`, `is_hash` (lowercase only), `write_atomic`; `Defaults` moved to settings.rs with `apply_to`, so a new synced field is added in one place.

PR 3 (sync::run split): `run` is ~40 lines over named steps (scan, gate/decide, copy_assets, push, pull, sync_bibles); the 30-day away rule is the pure `decide`, unit-tested.

PR 4 (ApiError): routes return `Result<Json<T>, ApiError>` and use `?`; DB, file and JSON errors become a 500 by themselves, validation 422, "sync is on" for a restore 409. `Db::atomic` makes a backup restore all-or-nothing (`store_bible` uses a savepoint so it nests).
