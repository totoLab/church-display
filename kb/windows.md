# Windows

Verified on Windows 10 (22H2) on 2026-11-25, with one and then two 1920×1080 monitors.

## Build setup

`winget install` these three: `OpenJS.NodeJS.LTS`, `Rustlang.Rustup`, and `Microsoft.VisualStudio.2022.BuildTools`
with `--override "--quiet --wait --norestart --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"`.
WebView2 ships with Windows 10/11. Then `npm ci`, `npm run tauri dev`. Open a new terminal first so PATH is updated.
`cargo test` needs `npm run build` first (the UI is embedded from `dist/`). First Rust build: about 7 minutes.

## Quirks

- **Vite crashed with `EBUSY ... watch ...churchdisplay.exe`:** it watched `src-tauri/target`, and Windows locks the
  `.exe` while Cargo writes it. Fix in `vite.config.js`: `server.watch.ignored: ['**/src-tauri/**']`.
- **Monitor names** are `\\.\DISPLAY1`, `\\.\DISPLAY2`, ...
- **Testing the API from Git Bash:** passing a monitor name through a shell variable mangled the backslashes, so the
  saved name matched nothing and looked like a fullscreen bug. Use PowerShell (`Invoke-RestMethod`, `ConvertTo-Json`).

## Output window (one monitor)

- Automatic: 960×540 preview window.
- Picking the only monitor: fullscreen 1920×1080 over the operator window. Back to automatic, or a name that isn't
  connected: preview window again, at its previous position.

## Output window (two monitors, extended)

- Startup, automatic: fullscreen on the monitor without the operator window.
- Settings → Schermo: moving between `DISPLAY1` and `DISPLAY2`, back to automatic, and a name that isn't connected all
  place the window correctly, without restarting.
- **Hot-plug is not handled:** a monitor connected while the app runs leaves the preview window where it is, because
  `place_output` runs only at startup and when `output_monitor` changes. Restart the app, or pick another choice in
  Schermo. Unplugging while running is untested.

## Still to verify

- Phone remote from a real phone (Windows Firewall).
- The church PC itself.

## Sample songbooks in a subfolder

First-run import reads only the `*.json` files directly in `samples/` (no subfolders, `.vpc` and `.bak` ignored). For
another folder, set `CHURCHDISPLAY_SONGS` before starting: `$env:CHURCHDISPLAY_SONGS = '<folder>'`.

## Line endings

Files are LF on every OS: `.gitattributes` sets `eol=lf`, overriding Git for Windows' default `core.autocrlf=true`,
which checked everything out as CRLF.
