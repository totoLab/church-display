# Backups (local, per PC)

Code: `src-tauri/src/backup.rs`, `Db::backup_to` / `stamp` / `backup_keep` (`db.rs`), `sync_loop` (`main.rs`) and `/api/backups*` (`api.rs`),
Settings → Backup (`Settings.svelte`). Requirements: CLAUDE.md → Backups.

- **File:** `<app data>/backups/library-YYYY-MM-DD_HHMMSS[-manual|-restore].sqlite`, made with `VACUUM INTO` (consistent while the app
  runs, no extra dependency). Written as `.name.tmp` then renamed, so a half copy is never listed. Only the library: assets are never
  deleted and documents (PDF, video) are files on the PC. About 25 MB per copy on the real library.
- **Daily:** each `sync_loop` turn calls `backup::daily` first, with sync on or off. "Done today" = an *automatic* file carries
  today's date (manual ones don't count), so no state is stored. Failure: `SyncState.backup_error` is set, sync is skipped,
  the header shows the error, the next turn (2 min) retries. A tiny N can trim today's automatic backup (manual ones count too),
  so the next turn makes another; it is bounded to one per trim.
- **Rotation:** `meta.backup_keep` (default 10, 1–100, `POST /api/backups/keep`; the webview's CORS allows only GET and POST).
  A "restore" backup is made with N+1, so the one being restored can't rotate out under it.
- **Job lock:** `Core.job` is held by the loop for backup + round, and `try_lock`ed by manual backup and restore (409 if busy).
  `SyncState.busy` (`backup | sync | restore | ""`) disables the buttons.
- **Restore:** `backup::restore` copies the file to `.restore.tmp`, opens it (migrates), then `save_song`/`delete_song` for the difference,
  `save_settings` with the backup's themes and defaults, and Bible add/switch/delete, all logged as new changes. Per-PC settings
  (monitor, startup screen, preview, autosave) and state (machine id, sync folder, sync progress, sync log) are untouched. The handler
  refuses while a sync folder is set, takes a "restore" backup first (failure = no restore), then reloads settings and Bible. No sync is kicked: turning sync back on pushes the restore. Why: user's call, so a restore can't spread to the other PCs by surprise.
- **Names have one-second resolution:** two backups in the same second would get the same name. A test that takes two in a row
  (a manual one, then the "restore" one made before restoring) waits for the clock's next second (`nextSecond` in
  `tests/ui/settings.spec.js`).
- **Test:** `backup::tests::rotate_daily_and_restore`; `api::tests::backup_and_restore_refused_during_a_round` (the real handlers
  answer 409 during a round and change nothing, not even the round's `busy`); the Backups tab restore in `tests/ui/settings.spec.js`. Checked headless 2026-12-05: backup, manual backup, keep, restore, unknown name.
- Not covered: restoring a Bible whose file isn't in the backup's database (all Bibles are stored in the DB, so it always is).
