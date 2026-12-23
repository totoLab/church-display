# Knowledge base

What we learned building ChurchDisplay: findings, decisions and how-tos that are not obvious from the code.
`CLAUDE.md` holds the requirements and `PLAN.md` the architecture and milestones. This folder holds everything else.

Rule: anything learned in a working session (a bug's root cause, a format quirk, a decision and its reason,
a debugging trick) goes here in the same session. Prefer updating an existing page to adding a new one.

| Page | What's in it |
|---|---|
| [decisions.md](decisions.md) | Dated decision log: what was decided and why |
| [videopsalm-format.md](videopsalm-format.md) | VideoPsalm songbook + JSON Bible file formats, song numbers, section tags |
| [database.md](database.md) | SQLite library: change log, HLC, FTS5 search, first run (empty; why no automatic import), startup time |
| [bible-lookup.md](bible-lookup.md) | Typed references (`gv 3 16`), abbreviations, chapter navigation |
| [linux-wayland-output.md](linux-wayland-output.md) | Putting the projector window on the right monitor (GNOME/Wayland) |
| [windows.md](windows.md) | Building and testing on Windows: setup, quirks, what is still unverified |
| [phone-remote-access.md](phone-remote-access.md) | Getting a phone to reach the laptop: firewall, Wi-Fi isolation, Tailscale |
| [debugging.md](debugging.md) | Debugging without seeing the screen: `/api/debug`, headless screenshots, WebSocket flows |
| [ux-audit-2026-12.md](ux-audit-2026-12.md) | UX/UI coherence audit: tools, what was checked, ranked findings |
| [sync.md](sync.md) | Sync through a shared folder: layout, what syncs, rules, testing |
| [themes-settings.md](themes-settings.md) | Themes, which theme applies, Settings screen, image assets, output monitor picker |
| [ui-design.md](ui-design.md) | The UI design, the design canvas, and every UI decision made since |
| [pdf.md](pdf.md) | PDF display: storage (never synced), live view, drawing with pdf.js, import, gotchas |
| [updates.md](updates.md) | Auto-update: releasing, signing key, platforms, local testing |
| [video.md](video.md) | Video playback: live position, how players follow it, codecs, testing |
| [performance.md](performance.md) | Performance limits, how to check them, what was fixed and what is still slow |
| [i18n.md](i18n.md) | Italian/English UI: `t()`, the English dictionary, the key check, server errors |
| [manual-checks.md](manual-checks.md) | Checks only a person can do (real projector, Windows, sound, untrained crew) |
| [backups.md](backups.md) | Local backups: naming, daily rule, rotation, restore as new edits, the job lock |
| [sessions/2026-11-24.md](sessions/2026-11-24.md) | Chronological log of the first build session |
| [sessions/2026-11-25.md](sessions/2026-11-25.md) | Themes, Settings screen, output monitor picker |
| [sessions/2026-11-26.md](sessions/2026-11-26.md) | Song editor, history and restore, test instance |
| [sessions/2026-11-27.md](sessions/2026-11-27.md) | Autopilot check; plan and build of folder sync |
| [sessions/2026-11-28.md](sessions/2026-11-28.md) | Dev-server CSS leak after a branch switch; a11y warnings |
| [sessions/2026-11-29.md](sessions/2026-11-29.md) | First Windows release build; installed app loading forever (CORS) |
| [sessions/2026-11-30.md](sessions/2026-11-30.md) | Roadmap review; Italian/English UI; PDF display |
| [sessions/2026-12-05.md](sessions/2026-12-05.md) | Local backups and restore |
| [sessions/2026-12-06.md](sessions/2026-12-06.md) | Log file and «Copia il registro» |
| [sessions/2026-12-12.md](sessions/2026-12-12.md) | Scripting the automatable checks; «discard» lost the logo in use |
| [sessions/2026-12-12-log-file-rebase.md](sessions/2026-12-12-log-file-rebase.md) | Log file branch rebuilt tests-first on main; logging rule; /api/logo guard bug |
| [sessions/2026-12-12-window-errors.md](sessions/2026-12-12-window-errors.md) | Operator and projector errors forwarded to the log |
| [sessions/2026-12-12-missing-checks.md](sessions/2026-12-12-missing-checks.md) | The last scriptable checks: busy lock, Settings pages, phone Bible switch |
| [sessions/2026-12-22-alt-shortcuts.md](sessions/2026-12-22-alt-shortcuts.md) | App shortcuts moved from Ctrl to Alt; AltGr |
| [import.md](import.md) | Song and Bible import: formats, sniffing, ids, duplicates |
| [sessions/2026-12-13-song-import-plan.md](sessions/2026-12-13-song-import-plan.md) | Song/Bible import from other software: plan, then built |
| [sessions/2026-12-22-song-import-real-files.md](sessions/2026-12-22-song-import-real-files.md) | Import rebased onto main and checked on real files |
| [sessions/2026-12-22-history-page.md](sessions/2026-12-22-history-page.md) | Cronologia: one page for recent changes and undo |
