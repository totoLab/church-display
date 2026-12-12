# 2026-12-12: backend review, CI and behaviour tests

Checked the six backend-review PRs. All passed locally, but no CI had run on any: `checks.yml` existed only on an unmerged branch. Added a checks workflow to the bottom PR (every PR, any base), with clippy `-D warnings`; the warnings that were fixed later in the stack are now fixed in the first PR.

Each behaviour change got a test in the PR that makes it: backup names, a Bible already gone, `{error}` JSON, lowercase-only hashes, `write_atomic`, defaults without logos, restore with Bibles and a real halfway failure (assets path is a file, so writing the Bible fails after the songs were rewritten), "busy: backup" only when made, songbook colours in memory, restore 409 while syncing.

Found: the documents index lost every entry when one had an unknown `kind` (see decisions). `set_logo`'s 422 can't be reached (an unknown logo id is cleared, not refused), so it has no test.

Debugging: the global cargo `build-dir` is per workspace path, so each git worktree gets its own ~3 GB build folder under `~/.cache/cargo-build`; seven worktrees filled the disk.
