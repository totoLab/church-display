# Checking the performance work on the laptop

```sh
git fetch && git checkout perf/limits
npm install
```

Close the installed ChurchDisplay first (both use port 7777).

## 1. Installed-style build: does the fix work there? (about 10 min plus the build)
The one thing no script covers: in a built app the page and the core are different origins.

```sh
npm run tauri build -- --no-bundle
XDG_DATA_HOME=$(mktemp -d) ./src-tauri/target/release/churchdisplay
```

`XDG_DATA_HOME` gives it an empty, throwaway library: nothing touches your songs or syncs to the church.

1. Add a song with a few verses.
2. Settings → Temi: give the theme a large photo as background, blur about 40, transition «fade», duration 1 s.
3. Put the song on air (a second screen helps) and step through the verses.
4. Settings → Generale → Registro → «Copia il registro», and paste it somewhere.

- [x] Fades are smooth, not a jump (slower than the 0.4 s default only because the test theme used 1 s).
- [x] The log has no `background not drawn ahead` line (0 lines; the log doesn't record that a song went on air, so this alone is weak evidence).
- [x] With an animated GIF as background, it keeps moving.

Result, laptop, 2026-12-23: passed.

## 2. Numbers: with and without (a few minutes each)
Full-screen windows open: don't touch the laptop meanwhile. Needs Wayland and the packages listed in
[performance.md](performance.md).

```sh
# with the change
PERF_TESTS=fade node tools/perf/run.mjs

# without: switch the drawing ahead off, run again, put it back
sed -i 's/if (!src || !(filter || animate)) return;/return;/' src/Screen.svelte
PERF_TESTS=fade node tools/perf/run.mjs
git checkout HEAD -- src/Screen.svelte   # not plain `git checkout`: it restores from the index, which can hold an older copy
```

Frames per 0.4 s fade, at least 12 wanted. Desktop (Ryzen 5 3600, 2560x1440) 2026-12-22; laptop 2026-12-23. The longest freeze (100 ms wanted) was 111–129 ms with the change on the laptop, even on plain black, so that is the laptop's baseline, not the photo:

| Background | Desktop with | Desktop without | Laptop with | Laptop without |
|---|---|---|---|---|
| Plain black | 16–18 | 18–19 | 15–19 | 15–19 |
| 4K photo | 16–17 | 10 | 12–17 | 11–14 |
| 4K photo, blur 40 | 16–18 | 3 | 12–17 | 4–5 |

### Result, laptop, 2026-12-23
- Drawing ahead works here too. With a photo and blur 40 it keeps 12+ frames per fade; without it, 4–5 (a visible stutter).
- Plain 4K photo: worst fade 12 frames with the change (11 without, a fail), so the laptop has little margin.
- Plain black is the same with and without (15–19 frames).
- Longest freeze (limit 100 ms) still **fails** with the change: 111 ms plain black, 129 ms 4K photo, 120 ms blur 40. Plain black fails too, so it is the laptop's baseline, not the photo. Without the change: 100 ms (pass), 78 ms (pass), 146 ms (fail). The change does not reduce the longest freeze here; 20 fades per run are too few to say whether it raises it. Open: find where the ~110 ms gap comes from.
- Not run: step 3 (the whole run). The fade run also executes the backend benchmark (about a minute).
- Pitfall found: plain `git checkout src/Screen.svelte` restores from the index, which on this tree held a copy without the fix. Back the file up before the "without" run and restore with `git checkout HEAD -- src/Screen.svelte`.

## 3. Optional: the whole run (about 10 min, plays sound)
```sh
node tools/perf/run.mjs
```
On the laptop leave `PERF_DMABUF` unset: a heavy PDF with it on ran the 7 GB laptop out of memory.
