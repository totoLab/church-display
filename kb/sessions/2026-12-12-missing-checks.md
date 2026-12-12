# 2026-12-12: the last missing scriptable checks

- Rust (`api.rs`, `backup_and_restore_refused_during_a_round`): the real backup/restore handlers, called while a round
  holds `core.job`, answer 409 and leave no backup file, the library unchanged and `busy` empty. Seen failing when
  `backup_now` skipped `exclusive`.
- `tests/ui/settings.spec.js`: language picker (switch to English and back to the system's), preview switch, Schermo
  startup screen, a theme effect changed in the editor reaching `/#/output` (second page in the same context), a Bible
  added from a file (not made active), restoring a backup from the Backups tab.
- `tests/ui/phone.spec.js`: switching the active Bible from the phone's Bible tab.
- Traps: restoring a backup deletes songs the backup lacks, so the check takes its own backup first; backup names have
  one-second resolution, so two backups in a row need a 1.1 s wait (the one before restoring included).
