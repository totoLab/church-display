# 2026-12-13: plan for song import from other software

- Planned in PLAN.md («Song import from other software (M2)»), then built the same day, tests first: see
  [../import.md](../import.md). Left out: drag-and-drop onto the Import screen, OSIS. Nothing tried on real files.
- No real OpenLP/OpenSong/OpenLyrics files available: format details were checked against the OpenLyrics spec
  (docs.openlyrics.org) and OpenLP's source (gitlab.com/openlp/openlp: `songs/lib/db.py`, `openlyricsxml.py`,
  `importers/opensong.py`, `bibles/lib/db.py`, `bibles/resources/bibles_resources.sqlite`).
- Non-obvious findings: OpenLP keeps inline chords in the lyrics as `[G]` and formatting as `{st}…{/st}`, with `[---]`
  as an optional slide split; OpenSong song files have no extension, so formats are sniffed from content; `.pro` is both
  ChordPro and ProPresenter 7; OpenLP numbers deuterocanonical books 67–84, Zefania files don't agree on numbers past 66.
- Decided with the user: no native EasyWorship/ProPresenter import (via OpenLP); no deuterocanonical books (skipped on
  Bible import). A plan to keep them (OpenLP ids 67–84, canonical order) was written and then dropped.
