# Sync (shared folder)

Code: `src-tauri/src/sync.rs` (one round), `Db::merge` / `local_changes` (`db.rs`), `sync_loop` (`main.rs`) and `/api/sync/*` (`api.rs`).
The user picks a folder that another tool keeps in sync between PCs (Google Drive for desktop, NAS, Dropbox, Syncthing,
rclone). The app has no cloud login: it only reads and writes files there.

## What syncs
Songs (with history), themes, the default themes (global, Bible, per songbook), every stored Bible and which one is active,
all as rows of the `changes` table (`kind` = `song` | `theme` | `defaults` | `bibles` (id = translation, `{translation, hash}`
or null = deleted) | `bible` (the active one, same shape)). Per PC: the output monitor and the sync folder itself.
Images and Bible files travel as `assets/<sha256>`.

## Folder layout
- `changes/<machine>-<last hlc>-<count>.jsonl`: one file per push, one `Entry` (`{hlc, machine, kind, id, data}`) per line.
  Written once by one PC, never rewritten, so no sync tool can make conflicted copies. Drive can't append and re-uploading a
  growing log would get slow after the first 1,300-song push.
- `count` in the name: a file with fewer lines is still arriving; it is skipped and read on a later round.
- `assets/<sha256>`: copied both ways (missing ones only), before changes are merged, so a theme never arrives before its image.
- Every write goes to `.<name>.tmp` and is renamed. Names starting with `.` are ignored.

## Local state
- `meta.sync_folder`, `meta.sync_pushed` (last own HLC written), table `sync_seen` (files already merged).
  Changing the folder clears both, so everything is pushed to and read from the new folder.
- `sync_log`: this PC's last 30 sync rounds, for the log in Settings (see Rules).
- Table `bibles (translation, hash)`: the Bibles stored here and their asset file; `meta.bible` = the active one.
  `Db::synced_bibles` compares it with the latest `bibles`/`bible` changes: what to load, delete or switch to.
- A PC from before several Bibles only logs `bible`: it's treated as one more stored Bible, so mixed versions still sync.
  Older apps ignore `bibles` (unknown kind), so they only follow the active one.

## Compaction and long offline (added 2026-12-05)
- **Compaction** (`sync::compact`, end of every round): once a PC has more than 50 own files in `changes/`, it writes one file
  with the latest change of every item plus the last 90 days (`Db::snapshot`, only what is already pushed), then deletes its
  own older files. Only the owner touches its files, so no race and no conflicted copies. Readers see a new file whose HLCs they
  already have: nothing applied. Crash between write and delete = duplicates, harmless. Full history stays in each PC's DB.
  Not done: cleaning `assets/` (risk: deleting an image whose change file hasn't arrived yet) and files of PCs that no longer exist.
- Own files are marked seen when written (`mark_seen`) instead of being filtered by name, so a reset can read them back.
  `retain_seen` drops names no longer in the folder.
- **Away = no news from the others for > 30 days** (`meta.sync_ok`, this PC's clock). A reachable folder proves nothing:
  Drive/Dropbox/Syncthing are local mirrors, reachable with no internet for months, and anything pushed into them uploads
  blindly when the net comes back. So "news" = another PC's change file not seen yet, or a new heartbeat
  (`changes/<machine>.alive` = "<ms> <last HLC pushed>", rewritten daily or after a push; not `.jsonl`, so older versions ignore it;
  seen-ness is stored in `sync_seen` as "<file> <content>"). `sync_ok` is stamped on a round with news, when no other PC writes
  heartbeats (alone, or only older versions: old behaviour), when the folder is chosen, on "keep" and after a reset.
  Silent > 30 days with unsent edits (`Db::away`): the round holds its push back (status «modifiche trattenute…»), still pulls
  nothing new by definition. When news comes: if it carries others' change files, or a heartbeat names an HLC not here yet
  (`Db::has_change`, covers Drive delivering lazily), `run` returns `Outcome::away` before pushing or merging:
  state becomes `away` and `SyncState.away` lists the edits; Operator shows a dialog. Heartbeat-only news with nothing missing = no conflict, push.
  Tests: `silent_mirror_holds_edits_and_asks`, `single_pc_never_asked`, `first_back_after_a_break_not_asked`.
  Known limits: PCs that all came back together after a break, each with edits: the one hearing the other's edits first is asked;
  a PC whose partners were all retired (their heartbeats stay in the folder) holds its edits from day 30 on, never asked
  (nobody to conflict with); a new PC joining, or stopping and restarting sync (stamps `sync_ok`), lets them out. Deleting the
  retired PCs' `.alive` files also ends it. Not verified on real Drive for desktop (Windows): lazy delivery is only simulated.
  `POST /api/sync/away {keep}`: keep = stamp `sync_ok` and sync as usual; discard = `Db::reset_synced` (songs, themes/defaults,
  Bibles, history, seen files; keeps per-PC settings, machine id, folder) and a round rebuilds from the folder. Phones don't show the dialog.
  Discard is refused unless the folder has change files (`has_changes`), takes a manual backup first, and holds the job lock.
  A partly downloaded folder passes that check: the backup is the way back (stop sync, restore).
- Discard (`reset_synced`) is one transaction, settings included: a crash between deleting the log and resetting the
  settings made the next start re-log the discarded themes as the newest edits (`log_existing_settings`).
- Choosing or stopping the folder takes the job lock, and the loop reads the folder after taking it: a round still
  writing to the old folder used to set `sync_pushed` after the change, so the new folder never got this PC's library.
- An asset that can't be read or written is a problem (`file non copiato: …`), not a round error: one Drive placeholder
  offline or antivirus lock used to fail every round, and after a discard leave the library empty.
- An entry this PC can't read is held back alone (its file stays unseen and is retried); the rest of the file merges.
  Holding back the whole file meant an older PC got none of a newer PC's changes once they were compacted into one file.
- A compacted file that already exists (crash before the old files were deleted) still gets the old files deleted.
- Two PCs with the same machine id (copied app data) lose nothing (`cloned_machine_id_loses_nothing`).
- POSTs to `/api/sync/*` and `/api/backups*` are refused unless they come from loopback (`pc_only` in api.rs): a phone
  on the Wi-Fi could discard the library. Under `vite` dev everything comes through the proxy, so it doesn't apply.
- Away dialog: «Decidi dopo» hides it (sync stays paused, header shows «Sincronizzazione in pausa», click reopens),
  discard asks once more in the dialog, one line per item with the count, deleted items named by their last version.
- Compaction only deletes own files marked seen: after a reset, one still arriving or held back isn't in the database yet.

## Rules worth knowing
- **Untouched defaults are never logged.** A fresh PC would otherwise log its stock "default" theme with a newer HLC
  and overwrite the other PCs' customised one. Libraries from before sync log their themes once at open
  (`log_existing_settings`) and each stored Bible once at startup (`unlogged_bibles` → `publish_bible`).
- **One bad file never blocks sync.** `Db::merge` checks every entry parses (`Entry::readable`) before writing a file;
  a file that doesn't (corrupt, or from a newer app version) is held back whole, not marked seen, and tried again every
  round (`Touched::skipped`). Before 2026-12-05 one such entry rolled back the merge and failed every round, forever.
- **Assets are checked against their hash when copied.** A bad local copy is deleted (fetched again next round); a bad
  one in the folder is deleted once it hasn't changed for 10 minutes (`STUCK`: a sync tool may still be writing it), so the
  PC that has a good copy uploads it again. Same 10 minutes for a change file that never completes.
- **Problems don't stop the round.** They go to `Outcome::problems` (Italian, `; `-joined), to the sync log once per
  change (as the round's `error`), and after the status line ("Sincronizzato alle 10:42 · …"). A Bible asset that
  doesn't parse is reported, not fatal.
- **Merged settings must validate.** If the result is invalid (e.g. every theme deleted), it isn't applied; the log keeps it.
- What is on air never changes on a merge (same as a local save); only its theme follows.
- Progress: `SyncState.progress` is the round's percentage (`None` between rounds): steps done / steps counted up front
  (each asset copied, the push, each file read, the merge), broadcast only when the whole number changes. Header and
  Settings show "Sincronizzo… 42%". By file count, not bytes, so a big Bible file is one step.
- Shown progress is not the real one: `syncShown` (`live.svelte.js`) waits 1 s before showing a round and keeps it up at least 1 s. Anything the operator *reads* uses it; button `disabled` states stay on `live.sync.busy`.
- Rounds: startup, 5 s after the last local change (song or settings save), "Sincronizza ora", every 2 min.
  The database lock is held only for database work, never while copying files.
- Settings and sync: the Settings screen posts `{settings, base}` (base = what it last loaded or saved);
  `Settings::rebased` applies only what changed since `base` on top of the current settings, under one db lock. So a
  theme merged while the screen is open survives its next save (unless the screen edited that same theme: then the
  screen's edit is newer and wins, per theme). The open screen reloads when sync brings changes and nothing is unsaved.
- Sync log (Settings → Sincronizzazione → Registro, `GET /api/sync/log`): the last 30 rounds that sent or brought in
  something, newest first, saved in this PC's library (table `sync_log`, JSON per round, never synced), so it
  survives a restart. Was in memory at first; changed because a restart after a bad sync hid what it applied. `Db::merge` reports each change it hadn't seen
  (`Touched::applied`: kind, new/edit/deleted, label, which PC, and `current` = false when it was older than the version
  already here, so it only went into history). Max 50 items per round, the rest counted. An error is logged once until
  the message changes, so an offline folder doesn't add a line every 2 minutes.
  The tab shows this PC's id ("Questo PC", from `GET /api/settings` → `machine`) in the same 4-character form the log
  uses, so you can tell which PC made a change. The id is also the prefix of this PC's files in `changes/`.
- Recent changes (Settings → Cronologia): `GET /api/changes`, `POST /api/changes/revert {kind, id, hlc, to}` (`db/recent.rs`), computed
  from the change log each time. `hlc` = the item's latest version as listed (changed since = 409), `to` = the version to go back to
  ("" = before its first one). The answer's `hlc` with `to` = the old one is the redo.
  - `GET /api/changes/diff?kind&id&hlc&to` gives that row's item before and after (`null` = not there); `src/ChangeDiff.svelte` draws it.
  - An item back to a value it already had shows no row for what happened in between; deletions always show.
  - The first defaults or stock theme received from another PC are not a change: nobody here knows what was before.
  - Known limit: compaction keeps old versions 90 days, so on a PC that joined later a song edited lately can read «Canto nuovo».
    Going back then deletes it on every PC: that is why new items ask first. «Canti eliminati» brings it back.
- Theme history: `GET /api/themes/{id}/history`, `GET /api/themes/deleted`, `POST /api/themes/{id}/restore {hlc}`.
  Settings → theme → Cronologia, and "Temi eliminati" under the theme list. Every autosave is a version (sliders make
  many).
- **The first round on a new PC is slow because of the folder, not the app.** Measured 2026-11-28: copying the folder
  (≈ 6 MB: Bible + two 1.2 MB song files) through an rclone Google Drive mount took 35 s cold; merging it into an empty
  library took under 1 s (debug build). Drive downloads files on first read, so the percentage crawls while it does.
  With Google Drive for desktop, make the folder "Available offline" so files are already local.

## Testing
- `cargo test`: `sync::tests::two_pcs_through_a_folder` (two in-memory DBs through a temp dir), plus merge/theme tests in `db.rs`.
- End to end without a GUI: two headless instances with their own `XDG_DATA_HOME` and `CHURCHDISPLAY_PORT`, `meta.sync_folder`
  set with sqlite, then `POST /api/sync/now`. Verified 2026-11-27: 1,306 songs + Bible + a theme from A to B, an edit from B to A,
  output monitor stayed per PC.
- Verified 2026-11-28 on an rclone Google Drive mount (Linux): the first push (1,306 songs + Bible, 1.2 MB file), theme
  edits as small files, images and the Bible as assets, an older file from a second PC merged. All files complete, no
  `.tmp` leftovers. Two PCs that had both imported the same samples had identical song content, so nothing was overwritten.
- Not yet verified: the folder dialog on Windows, Google Drive for desktop, a round trip back to the second PC.
