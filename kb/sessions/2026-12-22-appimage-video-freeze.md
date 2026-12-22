# Video froze the packaged Linux app

- Symptom: loading a video in the AppImage froze the window.
- Found in `journalctl` / `coredumpctl`: `WebKitWebProcess` SIGABRT after `GStreamer element autoaudiosink not found`.
- Cause and fix: see [video.md](../video.md). Not yet verified on a CI-built AppImage.
