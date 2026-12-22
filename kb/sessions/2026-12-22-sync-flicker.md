# Sync status flicker

The header status flashed on every quick sync round. Added a 1 s show delay and a 1 s minimum visible time in the web UI
(`syncShown`), with a Playwright check that fakes rounds over the WebSocket. See [sync.md](../sync.md).
