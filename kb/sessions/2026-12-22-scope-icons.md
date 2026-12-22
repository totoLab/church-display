# 2026-12-22: Scope tags as icons

- The text tags beside Settings headings became icons (`Scope.svelte`), to try lighter headings.
- Gotcha: a style written in `Settings.svelte` never reaches `Import.svelte`; the tag spacing that both need lives in `theme.css`.
