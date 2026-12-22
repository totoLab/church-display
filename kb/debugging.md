# Debugging without seeing the screen

GNOME/Wayland blocks screenshots from terminal tools, so these are the ways to check the app independently
(by a developer or by Claude).

## 1. `GET /api/debug` (debug builds only)

```
curl -s localhost:7778/api/debug   # 7777 in a packaged debug build
```
Returns monitors (name, position, size, scale), `primary`, and every window with its real position, size, current monitor,
fullscreen and visibility as the compositor placed it. This is how the Wayland monitor bug was found
(`primary: null`, `output` on the laptop panel). Compiled out of release builds.

## 2. Headless screenshots of the UI: `tools/ui-shot.mjs`

Renders a view in headless Chromium against the running dev server and saves a PNG. It can click buttons by their label,
type into the search field, drag (pointer events) and emulate dark mode:
```
node tools/ui-shot.mjs http://localhost:1420/ 1440 900 /tmp/op.png "click:Bibbia" "type:gv 3 16"
DARK=1 node tools/ui-shot.mjs "http://localhost:1420/#/remote" 390 844 /tmp/phone.png
node tools/ui-shot.mjs http://localhost:1420/ 1440 900 /tmp/resize.png "drag:403,450,560"
```
`TOUCH=1` emulates a touch screen (`pointer: coarse`), needed to check which view a phone gets without a hash.
Set `CHROME=/path/to/chrome` (defaults to Playwright's headless shell in `~/.cache/ms-playwright`).
`sel:<css>` clicks the first element matching a CSS selector (e.g. `"sel:.overlay .tabs button:nth-child(3)"`),
needed when an overlay hides buttons with the same label underneath.
Caveats: `click:` matches the first button whose text *starts with* the label (icons add no text, so use the label alone) (`click:3` can hit "3 Giovanni").
Avoid clicking things that send commands (song rows, verse numbers) when someone is using the live app.
It renders in Chromium, not WebKitGTK, so it checks layout and CSS, not the native window.
Below 600px wide it turns on phone emulation: a page without a viewport meta (a static HTML file, a design-system preview)
is laid out at 980px and shrunk, so everything looks about half size. Shoot such pages at 600px or wider.

## 2b. A throwaway test instance (don't write test data into the real library)

Song edits are append-only history (and will sync), so never test writes against the `tauri dev` instance. Run a second
core headless on another port, with its own empty library, plus a second Vite pointing at it. Fill it with synthetic songs
through `POST /api/songs` (or point it at a temp sync folder); never copy the real library in, its songs would sync.
```
XDG_DATA_HOME=$TMP/data CHURCHDISPLAY_PORT=7788 CHURCHDISPLAY_HEADLESS=1 \
  src-tauri/target/debug/churchdisplay &
CD_CORE=http://127.0.0.1:7788 npx vite --port 1421 &
node tools/ui-shot.mjs "http://localhost:1421/#/operator" 1440 900 /tmp/x.png "click:Nuovo canto" "fill:.meta .title input=Prova"
```
`CHURCHDISPLAY_HEADLESS` (debug builds only) opens no windows. `fill:<css>=<text>` types into any input/textarea (`\n` = new line); `pick:<css>=<value>` chooses a `<select>` option. `wait:<ms>` waits (e.g. for a slow fetch);
`js:<expression>` runs it and prints the result (e.g. a synthetic file drop, a `<video>`'s state).
Kill both afterwards: the test core is the one started with the full binary path; `tauri dev`'s is `target/debug/churchdisplay`.

## 2b-bis. Browser tests: `npm run test:ui` (Playwright)

`playwright.config.js` builds the core, starts a throwaway one (port 7801, a temp data dir) and a Vite on 1431 pointed at
it, seeds a synthetic library (`tests/ui/seed.js`), then runs `tests/ui/*.spec.js` one at a time (one live state).
Tests read the live state straight from the core (`tests/ui/core.js`: `state()`, `send()`), not from the page.
Wait for the page to show what the core has before pressing a live key: the page's state arrives a moment later.
That rule bit five times while writing the 2026-12-12 checks: a key acts on the page's own copy of the state, so two
presses in a row (F F, ← →, Space Space, R R) need a page-side wait between them (the fit radio, the video time, the
progress bar), not a poll of the core. A core poll passes while the page is still a step behind.
- `send()` (both helpers) resolves on the *next* message, whatever caused it: a sync or backup status broadcast can
  arrive first. Check the state you expect (`until(...)`), never "no message came" or the state `send()` returned.
- Files go into the File tab through «Apri file…» with the native dialog answered by `/api/debug/link` (debug builds
  only: links paths like a drop). `tests/ui/fixtures.js`: a hand-written 3-page PDF and `fixtures/clip.webm` (ffmpeg testsrc).
- The projector's PDF is checked by its pixels: the dark ink's box on the canvas, mapped to the screen (`docs.spec.js`).
- States the core can't easily reach (sync "away") are injected with `page.routeWebSocket`, rewriting each message.
  Reload after setting the route: going to the same `#/` URL doesn't reconnect.
- Network the checks must not use (getBible's list, `/api/update/check`) is answered with `page.route` from a recorded copy.
- In `check-requirements.mjs`: "31 days offline" = B's `sync_ok` meta moved back while it is stopped; "new day" = the
  day's automatic backup renamed to yesterday; an update = a local latest.json via `CD_UPDATE_URL` with a bad signature.
Failures leave a trace in `test-results/` (`npx playwright show-trace …`). WebKit only runs with `CI=1` (in CI): Playwright's
WebKit build needs Ubuntu libraries Arch doesn't have.

## 2c. Screenshots in WebKitGTK: `tools/wk-shot.py`

`ui-shot.mjs` renders in Chromium (= Windows' WebView2). The Linux app runs on WebKitGTK, which renders some CSS differently
(it drops `text-shadow` when `paint-order` is set). To see what the Linux app sees:
```
WEBKIT_DISABLE_DMABUF_RENDERER=1 GDK_BACKEND=wayland python3 -I tools/wk-shot.py "http://localhost:1421/#/operator" /tmp/wk.png \
  "[...document.querySelectorAll('button')].find(b=>b.textContent.trim().startsWith('Impostazioni')).click()"
```
Needs `python-gobject` + `webkit2gtk-4.1` and a running desktop session. Without `GDK_BACKEND=wayland` it aborts with
"GDK is not able to create a GL context". The JS argument runs 1.5 s after load, and the shot is taken at 3 s.
Also: never `pkill -f <pattern>` from a shell whose own command line contains the pattern: it kills that shell (exit 144).

## 3. Driving the live state: `tools/ws-flow.mjs`

Connects as a viewer and as a phone, sends a sequence of commands and prints the resulting state
(Bible chapter rollover, Blank/Logo, show song, phone counter). It changes what's on screen.
```
node tools/ws-flow.mjs
```
Gotcha: never send a command from inside `onmessage` unconditionally: every command triggers a broadcast,
so that loops (it once toggled Blank hundreds of times).

## 4. Logs

The core logs through `tauri-plugin-log` (`log::info!/error!`, never `eprintln!`): stdout in dev, and
`churchdisplay.log` in the app log dir (capped at 1 MB, one file) so an installed Windows build, which has no console,
still leaves a trace. Panics are logged too. Settings → Generale → Registro copies the last ~200 KB (`GET /api/log`) or opens the folder (`POST /api/log/open`; both
PC only, never from a phone).
- The PC's windows forward their own errors (`src/log.js`, installed in `main.js` for the operator and the projector,
  never a phone): uncaught errors, failed promises, `console.error`/`warn`, and «connection to the core back after N s»
  after a WebSocket drop. `POST /api/log/client` → target `churchdisplay::window`, line `operator: …` / `output: …`.
  Same first line sent once per page load, at most 100; the core cuts a message at 2,000 characters.
  Chromium's `error.stack` already starts with «Name: message», WebKit's doesn't: `src/log.js` adds it only when missing.
  `%c` styling (Svelte's dev warnings) is stripped with the CSS arguments.
- Found by it on the first full UI run: a Svelte dev warning, `state_proxy_equality_mismatch` (a `$state` proxy compared
  with `===`/`includes`), in the operator and the projector. Dev builds only; not tracked down yet.
- Every API error the screen shows is also logged by the `log_errors` middleware (`api.rs`):
  `POST /api/bibles → 422: <message>`, `warn` for 4xx, `error` for 5xx. `ApiError` carries its message on the
  response (`Failed` extension) for it. Path only, never the query (search text). A plain 404 (thumbnail not made
  yet) isn't an `ApiError`, so it stays out. A whole Playwright run logs one line (a song saved invalid on purpose).
- `check-requirements.mjs` reads a core's log file with `logOf(name)` and keeps both stdout and stderr for its
  "did not start" report (the log goes to stdout now, not stderr).
- Path guards: match `/api/log` exactly or `/api/log/…`, never `starts_with("/api/log")`: that also caught `/api/logo`
  and blocked phones from picking the active logo (found by the phone check in `check-requirements.mjs`).
- «Si può fare solo dal PC» on the PC itself in `tauri dev`: Vite's shorthand proxy (`'/api': core`) sets
  `changeOrigin: true`, rewriting `Host` to the core's address, so the PC-only guard's Origin-vs-Host check refused
  every PC-only POST from the dev window (backups, sync, log folder). The packaged app was fine (`tauri://` origin).
  Fix: `changeOrigin: false` in `vite.config.js`. A UI test that intercepts the route can't see this: the Backup test
  in `settings.spec.js` makes a real PC-only POST through the proxy.

`npm run tauri dev` prints `loaded N songs`, `loaded Bible …`, and `skipping <file>: <error>` for songbooks that fail to parse.
Always check the song count after a parser change (expected 1,306).

## Bugs found this way

- **Output window over the operator window**: `/api/debug`, see [linux-wayland-output.md](linux-wayland-output.md).
- **Black background and hidden cursor on the operator and phone**: `Output.svelte` had
  `:global(body) { background: #000; cursor: none; overflow: hidden }`. Svelte bundles all components' CSS into one
  stylesheet, so a `:global` rule in one view applies to every view. Found in a headless screenshot.
  Fix: the projector view sets those body styles in an `$effect` while mounted and clears them on unmount.
  Rule: no `:global(body)` rules in view components.
- **A fade that ignores the theme's new transition (once)**: changing a theme's transition while a slide was fading out,
  then going back to that slide before the fade ended, made its next fade-out use the old transition. Svelte caches an
  `out:` transition's options per element and never clears them; going back revives the element mid-outro (it isn't
  recreated), so its next outro reused the cached options (`node_modules/svelte/.../transitions.js`, `current_options ??=`).
  Fix: `riseOut` returns a function, which Svelte evaluates on every run. Found by `tests/ui/output.spec.js`.
  Rule: an `out:` transition whose options depend on state returns a function.
- **Settings tabs slow to switch (old tab lingering under the new one)**: `Screen.svelte`'s transitions are `|global`
  (the projector needs them to crossfade across `{#key}` blocks), and global outros also play when a parent block is
  removed. The Settings preview had `animate` always on, so leaving the themes tab waited for its 0.4 s fade (measured
  425 ms → 25 ms after the fix). Fix: the preview animates only while "Prova" plays. Rule: pass `animate` only to the
  projector, or only for the moment a transition should show.
- **Styles leaking between components in dev (black screen, huge icons, rows with text stuck to the top)**: after a
  `git checkout` with `tauri dev` running, Vite served the raw `.svelte` source as some components' CSS
  (`curl -s 'http://localhost:1420/src/Remote.svelte?svelte&type=style&lang.css'` showed `__vite__css = "<script>…`).
  **Fixed for good (2026-12-03): `vite.config.js` sets `emitCss` only for `build`**, so in dev each component's CSS is
  inside its JS and there is no `?svelte&type=style` module left to get wrong. Root cause: vite-plugin-svelte only has a
  component's CSS after compiling it; a style request that comes first gets the raw file, and Vite caches that answer
  until restart. It came back on a clean restart with no file changes (Screen.svelte raw → black operator), most likely
  WebKitGTK requesting style URLs it knew from its disk cache before the component compiled. A curl of the style URL on
  a fresh server reproduced it every time. Production builds were never affected (they emit one CSS file).
  The browser parses the `<style>` rules out of it unscoped, so e.g. Remote's `svg { width: 30px }` hit every icon.
  Production builds are not affected. Fix: restart `npm run tauri dev` (an edit to the file does not clear it).
- **Unreadable text under a dark GTK theme**: native buttons take their text colour from the OS theme, so a hard-coded
  light background plus no explicit text colour gave light-on-light text. Fix: `src/theme.css` sets explicit colours
  on every control, with light and dark palettes.
- **Whole songbook missing**: `skipping Altri.json: invalid value: integer -1, expected u32` in the log
  (see [videopsalm-format.md](videopsalm-format.md)).
- **`bad command {"cmd":"show_verse","book":null,…}` in `tauri dev`** (2026-12-05): a phone running an old UI. The core
  serves phones from the built `dist/`, not from Vite, so after a pull the operator window is new and the phone is not
  (here: a `dist/` from before video, which sent a video preview as a verse). Fix: `npm run build`, restart
  `tauri dev` (the UI is embedded at compile time), reload the phone.
- **Installed app loads forever, `tauri dev` is fine** (2026-11-29): packaged pages come from `http://tauri.localhost`
  and call `http://127.0.0.1:7777`, and the core sent no CORS headers, so every `fetch` failed (the WebSocket, not
  subject to CORS, still connected). Dev never showed it because Vite proxies the calls. Fix: `app_cors` in `api.rs`.
  To inspect a release build's webview on Windows, set `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9333`
  before launching it, then open `http://127.0.0.1:9333/json` (DevTools protocol). Close any other copy first (port 7777).

## Images that vanish on iPhone / get cropped in WebKit

Don't size an `<img>` with `max-width/max-height: 100%` inside a box whose height comes from `aspect-ratio`: Safari
(iOS) can resolve the loop to a zero-high box, WebKitGTK to an overflowing image. Put the ratio on the `<img>`
(`width: 100%; aspect-ratio: 4 / 3; object-fit: contain`). Check phone layouts with `wk-shot.py` at phone width, not
only Chromium.

## A core that never starts in CI (GitHub runner)
Symptom: `check-requirements` waits forever, the core prints nothing after a GTK `dbind-WARNING`. Cause (gdb on the runner): Tauri builds the config window before `setup`, and tao's `portal::theme()` blocks on a D-Bus call to the desktop portal that nobody on the runner's session bus answers. Fix: `DBUS_SESSION_BUS_ADDRESS=unix:path=/nonexistent` for steps that start a core, so the connection fails at once and tao falls back. Finding where a process is stuck in CI: `sudo gdb -batch -ex "thread apply all bt" -p <pid>`.

## A Bible from a file that WebKit sends empty (flaky 422 in CI)
Symptom: `Importa: a Bible from a file…` fails only in WebKit, now and then: the trace shows `POST /api/bibles` with
`bodySize 0` and the core's «file non riconosciuto». `pickBible` cleared the `<input type="file">` before
`await f.text()` and posted the text wrapped in a `Blob`. Now it reads the file first, then clears the input, and
`post()` sends a string body as-is. Reading a CI trace: `gh run download <run> -n playwright-traces`, unzip `trace.zip`,
the request/response are in `*-trace.network`, bodies in `resources/`.

## Playwright: `timeout: 0` on an assertion means no limit
`await expect(x).toHaveText(…, { timeout: 0 })` retries until it matches, so it can't check what is on screen *now*.
Read it instead: `expect(await x.textContent()).toBe(…)`.
