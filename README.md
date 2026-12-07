# ChurchDisplay

Open-source church projection software (songs, Bible, phone remote). Tauri: Rust core + Svelte UI. MIT license.

## Requirements

Node.js LTS and Rust (stable).

- **Linux:** `webkit2gtk-4.1`, `librsvg`, `patchelf` (Debian/Ubuntu: `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev patchelf`).
- **Windows:** Visual Studio Build Tools with the C++ workload. WebView2 ships with Windows 10/11. Full setup: [kb/windows.md](kb/windows.md).

## Run

```sh
npm ci
npm run tauri dev
```

## Build installers

| Platform | Command | Output |
|---|---|---|
| Linux AppImage | `npx tauri build --bundles appimage` | `src-tauri/target/release/bundle/appimage/` |
| Windows installer | `npx tauri build --bundles nsis` | `src-tauri\target\release\bundle\nsis\` |

- The Windows installer is built on Windows. The first build downloads NSIS, so it needs internet.
- Builds sign the update files: set `TAURI_SIGNING_PRIVATE_KEY` (see [kb/updates.md](kb/updates.md)).
- On Arch, if the AppImage step fails while stripping, prefix the command with `NO_STRIP=true`.
- An AppImage runs only on distros with the same or a newer glibc than the build machine. For one to share, use the CI build.

## CI

[.github/workflows/build.yml](.github/workflows/build.yml) builds both installers on `v*` tags, on pushes to `ci/installers`, or by hand (Actions → Build installers → Run workflow). Download them from the run's Artifacts.

## More

- [PLAN.md](PLAN.md): architecture and milestones.
- [kb/](kb/README.md): decisions, file formats, platform quirks, debugging.
