# Auto-update

`src-tauri/src/update.rs`, `tauri-plugin-updater`, signed installers on GitHub Releases. Needs a **public** repo.

## Release
1. Merge the version bump, then `git tag vX.Y.Z && git push --tags` (CI fails if tag and `package.json` differ).
   Catching up on several versions: push the tags one at a time, GitHub sends no event (so no build) when more than
   three arrive in one push.
2. CI creates a **draft** release with installers, `.sig` files and `latest.json`. Try the installers, then Publish:
   only then do installed copies see it.

## Signing key (one-time setup)
- Private key: `~/.tauri/churchdisplay.key` on the home PC (generated without password). Keep a copy in a password
  manager: lose it and installed copies can never update again.
- CI: `gh secret set TAURI_SIGNING_PRIVATE_KEY < ~/.tauri/churchdisplay.key` (no password secret needed).
- Public key: `plugins.updater.pubkey` in `tauri.conf.json`. Changing it strands installed copies.
- `createUpdaterArtifacts` is on, so a local `tauri build` also needs `TAURI_SIGNING_PRIVATE_KEY` set.

## Platforms
- Windows: NSIS (per user, no admin prompt). Coming from the MSI: uninstall it, install `setup.exe`; data survives.
- Linux: only the AppImage updates itself, and its folder must be writable.

## Try it without publishing
Debug build only: `CD_UPDATE_URL=http://127.0.0.1:8765/latest.json`, served with `python -m http.server`.
`{"version":"99.0.0","notes":"x","platforms":{"linux-x86_64":{"signature":"…","url":"…"}}}`
A bad signature fails at install, after the `-update` backup. A full install needs a signed AppImage.

## Test a real update (Windows or Linux)
`node tools/test-update.mjs`, then follow what it prints. Throwaway key, nothing published.
- Not on the church PC: the installed test build trusts only the throwaway key. Uninstall it afterwards.
- Windows uses the PC's real library (a `-update` backup is taken first).
- 2026-12-07: passed on Linux (AppImage replaced and restarted). Windows passed too (the debug test build opens a console window; release builds don't).
