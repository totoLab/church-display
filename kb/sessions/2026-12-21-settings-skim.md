# 2026-12-21 · Settings easier to skim

- Problem: Generale read as one wall of text (title, grey sentence, checkbox, grey sentence, nothing marking where a section ends).
- Tried boxes, a two-column grid, a tinted songbook-style title bar and accent blue: the user rejected each. Kept: one column, an icon before a plain title, the settings hanging from a grey line under it (as in the song list), hints indented under their checkbox label; sections reordered most-used first.
- Check: `tests/ui/settings.spec.js` «Generale: one column of groups…» (no border/background on group or title, one x, 2px line on `.items`, icon first in each h3).
- Gotcha: another session switched branches in the same working folder seconds before `git checkout -b`, so the first branch sat on its commits. Check `git log -1` after creating a branch when other sessions may be running.
- Other tabs (Schermo, Sincronizza, Backup) not changed yet.
- 2026-12-22: Temi, Tema per contenuto, Sincronizza and Backup had no title; each now starts with an `h3.first` carrying the tab's name. Check: «every Settings tab starts with a title».
