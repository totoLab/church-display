# 2026-12-15: flaky WebKit check for a Bible from a file

- CI's WebKit run failed `Importa: a Bible from a file…` on main and on a PR (it passed once): the core got an empty
  body (trace: `bodySize 0`, 422). Not reproducible locally (Playwright's WebKit needs Ubuntu libraries).
- Fix: read the file before clearing the input, send the text as a string instead of a `Blob` (`post()` now passes
  strings through). See kb/debugging.md. Confirm with a few green CI runs.
