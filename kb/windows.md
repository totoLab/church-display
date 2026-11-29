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
- Hot-plug (2026-11-28): a thread polls the monitor list every 2 s and calls `place_output` again when names or
  positions change (Tauri has no monitor-added event). Verified: unplugging the projector
  monitor turns it into the small preview window; plugging it back in puts it fullscreen again.

## Still to verify

- Phone remote from a real phone (Windows Firewall).
- The church PC itself.

## Line endings

Files are LF on every OS: `.gitattributes` sets `eol=lf`, overriding Git for Windows' default `core.autocrlf=true`,
which checked everything out as CRLF.

## Release build

`npm ci`, then `npm run tauri build` (it builds the web UI itself). Verified 2026-11-29. Output in
`src-tauri/target/release/`: `churchdisplay.exe`, `bundle/nsis/ChurchDisplay_<version>_x64-setup.exe` and
`bundle/msi/ChurchDisplay_<version>_x64_en-US.msi`. The first bundle downloads NSIS from GitHub, so it needs a network.
