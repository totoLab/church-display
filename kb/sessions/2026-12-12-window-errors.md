# 2026-12-12: window errors in the log

- Follow-up to the log file PR (#54): the operator and projector windows now send their errors to the core's log
  (`src/log.js`, `POST /api/log/client`). Phones don't: the log is PC only.
- Checks first: `check-requirements` (a window's line lands in the log, cut to 2,000 characters; a phone gets 403) and
  `tests/ui/log.spec.js` (operator uncaught error sent once however often it repeats; projector promise and styled
  warning; reconnect after a dropped WebSocket via `page.routeWebSocket`; a phone sends nothing).
- Two traps found by the tests: Chromium's stack already holds «Name: message» (it was written twice), and `%c`
  console styling leaked into the log with its CSS.
- The first full UI run with forwarding on logged a Svelte dev warning (`state_proxy_equality_mismatch`) in the
  operator and projector: pre-existing, dev only, not tracked down yet.
