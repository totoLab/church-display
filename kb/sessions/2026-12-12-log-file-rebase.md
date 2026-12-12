# 2026-12-12: log file branch rebuilt on main

- `feat/log-file` (2026-12-06) was far behind main and never merged. Rebuilt on main following the new tests-first rule:
  each step's checks were written and seen failing on main first, then the old branch's code brought in.
  1. Core logs to a file: `check-requirements` checks the file exists and that a failed backup leaves its reason in it.
  2. Settings «Copia il registro» / «Apri la cartella»: `check-requirements` (PC reads `/api/log`, a phone gets 403)
     and `settings.spec.js` (clipboard recorded on the page, the folder open intercepted).
- The phone check caught a bug the old branch had: the PC-only guard used `starts_with("/api/log")`, which also matched
  `/api/logo`, so phones could no longer pick the active logo. Now an exact match.
- `Core.app` is `Option<AppHandle>` (tests build a Core without Tauri): the log dir is read through `as_ref()`.
- CLAUDE.md: requirement for the local log file and a logging rule for Claude. Manual checks: the release build's log
  file and «Apri la cartella» on Windows and Linux.
- Trying the branch in `tauri dev`, «Apri la cartella» said «Si può fare solo dal PC» on the PC: Vite's proxy rewrote
  `Host`, failing the PC-only guard for every PC-only POST in dev (see debugging.md). Test first (a real backup POST
  through the proxy), then `changeOrigin: false`.
- Coverage review: background work was logged, but none of the ~47 API errors shown on screen (save, import, backup,
  restore, update install, sync folder, documents). Now one middleware logs them all with their route; deleting an old
  backup that fails is a `warn` (they would pile up unseen). Checks first in `check-requirements`. Forwarding the
  window's own errors (JS, PDF, video, WebSocket) to the log is left for a follow-up PR.
