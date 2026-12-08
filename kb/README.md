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
| [sync.md](sync.md) | Sync through a shared folder: layout, what syncs, rules, testing |
| [themes-settings.md](themes-settings.md) | Themes, which theme applies, Settings screen, image assets, output monitor picker |
| [autopilot.md](autopilot.md) | Autopilot (follow the song on air by ear): scope, streaming speech engine choice |
| [autopilot-research.md](autopilot-research.md) | Autopilot research summary: every approach tried, results on marked recordings, conclusions |
| [autopilot-tests.md](autopilot-tests.md) | Autopilot test register: setup, commands and score of every run |
| [autopilot-follower-requirements.md](autopilot-follower-requirements.md) | Draft requirements for the probabilistic follower |
| [ui-design.md](ui-design.md) | The UI design, the design canvas, and every UI decision made since |
| [pdf.md](pdf.md) | PDF display: storage (never synced), live view, drawing with pdf.js, import, gotchas |
| [updates.md](updates.md) | Auto-update: releasing, signing key, platforms, local testing |
| [video.md](video.md) | Video playback: live position, how players follow it, codecs, testing |
| [i18n.md](i18n.md) | Italian/English UI: `t()`, the English dictionary, the key check, server errors |
| [backups.md](backups.md) | Local backups: naming, daily rule, rotation, restore as new edits, the job lock |
| [sessions/2026-11-24.md](sessions/2026-11-24.md) | Chronological log of the first build session |
| [sessions/2026-11-25.md](sessions/2026-11-25.md) | Themes, Settings screen, output monitor picker |
| [sessions/2026-11-26.md](sessions/2026-11-26.md) | Song editor, history and restore, test instance |
| [sessions/2026-11-27.md](sessions/2026-11-27.md) | Autopilot check; plan and build of folder sync |
| [sessions/2026-11-28.md](sessions/2026-11-28.md) | Dev-server CSS leak after a branch switch; a11y warnings |
| [sessions/2026-11-29.md](sessions/2026-11-29.md) | First Windows release build; installed app loading forever (CORS) |
| [sessions/2026-11-30.md](sessions/2026-11-30.md) | Roadmap review; Italian/English UI; PDF display |
| [sessions/2026-12-05.md](sessions/2026-12-05.md) | Local backups and restore |
| [sessions/2026-12-08.md](sessions/2026-12-08.md) | Autopilot: Whisper on a GPU, CPU-only engines (Nemotron, Parakeet) |
