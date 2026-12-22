# Video

MP4 and WebM in the File tab. Same index as PDFs (never synced, see [pdf.md](pdf.md)); `Doc.kind` is
`pdf` or `video`.

## Pieces
- `docs.rs`: the type is sniffed from the first bytes (`ftyp` at offset 4, `1A 45 DF A3`), never from the name. The
  file is used where it is (see [pdf.md](pdf.md)).
- `GET /api/docs/{hash}/file`: `tower-http` `ServeFile` (streaming + Range). A hand-rolled reply capped at a few MB was
  rejected: a player may take a short 206 for the end of the file.
- `src/video.js`: at import the operator opens the stored file in a hidden `<video>`; no picture or an error = deleted
  with «Formato video non supportato». Otherwise duration + a poster frame (`thumb/1.jpg`, taken at 10% of the length: 1 s in was often black).
- `VideoView` (core) holds `playing, pos, duration, seq`. `VideoLayer.svelte` plays it, `VideoBar.svelte` controls it.

## Rules that are easy to break
- `pos` is advanced before every send, so clients count from when they received it. No wall clocks: a phone's clock
  may be minutes off.
- Players jump only when `seq` changes. Seeking on every state update would stutter the projector (any phone
  connecting sends one). `seq` comes from a global counter: the same video put on air again must not repeat it.
- On a pause a player stays where it is if it is within 1 s: the projector starts a little behind the core (loading).
- Only the projector has sound and reports the end. A projector that arrives after the end reports it too (no `ended`
  event fires there), else the state stays "playing" forever.

## Codecs and platforms
- **Linux: black poster** (webkit2gtk 2.54): `drawImage` of a `<video>` not in the document gives black, with or without
  the DMABUF renderer. `probe()` appends it (2px, opacity 0). Test media in an *on-screen* WebKit window served by the
  core (`:7788`, same origin); the offscreen `wk-shot.py` fires no media events.
- WebView2 plays H.264/AAC MP4 and WebM. WebKitGTK needs GStreamer plugins (`gst-libav` for H.264).
- **Linux: sound but no picture** (only the theme background showed). Seen on GNOME Wayland, AMD RX 5700 XT,
  webkit2gtk 2.54. `WEBKIT_DISABLE_DMABUF_RENDERER=1` fixes it; `main()` sets it on Linux unless already set. It turns
  the renderer off for the whole app, so watch for slower drawing (transitions, PDF zoom).
- **AppImage: the app freezes when a video loads.** The web process aborts; the journal says `GStreamer element
  autoaudiosink not found` (the app's own log has nothing). The AppImage had GStreamer's libraries but no plugins.
  Fixed by `bundle.linux.appimage.bundleMediaFramework`, which copies the **build machine's** plugins, so
  `build.yml` installs them and fails if they are missing from the AppDir. Dev builds use the system's plugins and
  never show it.
- **Not yet verified:** WebView2 (Windows), H.264.

## Testing
- Synthetic clips only: `ffmpeg -f lavfi -i testsrc=size=640x360:rate=25 -t 20 -c:v libvpx clip.webm`.
- Headless Chromium (`tools/ui-shot.mjs`) has no H.264: use WebM. It runs with the autoplay policy the app uses.
- `tools/wk-shot.py` can't test video: in its offscreen window no media event fired at all, not even `loadstart`.

## Seek bar
On the phone (`touch`) it is 48px thick, with ±10 s buttons; with a side column it sits under the preview, not in the column: a vertical bar there
worked on iOS but was ~125pt for a 40 min video (about 20 s per point).

Drawn with CSS (`appearance: none`, gradient fill from `--p`), not the native range with `accent-color`: in the Linux
app the native fill stopped short of the knob. Cause not confirmed (WebKitGTK repaint is the guess).
