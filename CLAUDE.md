# ChurchDisplay

Open-source (MIT) church projection software. Tauri (Rust core + Svelte web UI).
`samples/` holds the user's real VideoPsalm songbooks and Bible. They contain copyrighted lyrics and the Nuova Riveduta 2006, so they are gitignored: never commit them or copy their content into tests. Use synthetic fixtures instead.
Architecture, milestones and risks: see [PLAN.md](PLAN.md).

## Keep requirements current (rule for Claude)
The Requirements section below is the source of truth.
- Whenever the user adds, changes or drops a requirement, update this section **in the same turn**, then check PLAN.md and adjust anything it contradicts.
- If code you're writing would conflict with a requirement, stop and ask; don't silently diverge.
- Record decisions, not discussion. One line per item.

## Requirements

### Users & scope
- Open source.
- Run by a rotating crew with little or no training, so ease of use beats features (Videopsalm-like).
- UI languages: Italian + English.
- Platforms: Windows (church), Linux (home). macOS not targeted but shouldn't be broken on purpose.

### Workflow
- Live-first: no service schedule. Everything is searched and shown live.

### Content
- Songs: lyrics only (no chords), single language, no CCLI reporting.
- Bible: one translation at a time (no side-by-side).
- Bible entry: fast typing (e.g. `gv 3 16`) **and** bible.com-style dropdown pickers (book → chapter → verse).
- Backgrounds: solid colour and image.
- Blank screen and logo screen.
- PowerPoint and PDF display (post-MVP).

### Import
- VideoPsalm: songs + Bibles. The user's Bible sample (`samples/bible.json`) is a plain JSON verse list, not VideoPsalm format; support that format too.
- OpenLP: songs + Bibles (post-MVP).

### Outputs
- Main projector.
- Confidence/stage monitor (post-MVP).

### Remote control
- Phone browser, no app install, no PIN.
- Can do: search and show a song, next/previous slide, search and show Bible verses, next/previous verse, blank, logo.

### Sync
- Song library synced between PCs over the internet via Google Drive (other cloud storage possibly later).
- Conflicts: last edit wins, with edit history so mistakes can be undone.

### MVP (first Sunday)
- Songs + one Bible, phone remote, Google Drive sync, VideoPsalm import.

### Project
- Name: ChurchDisplay. License: MIT.
