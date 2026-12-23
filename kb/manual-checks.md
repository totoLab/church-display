# Checks only a person can do

What no script reaches (`cargo test`, `tools/check-requirements.mjs`, Playwright). Run them before a release that touches
the area, and on the church PC before a Sunday with a new feature.
Rule: whenever we find something a script can't verify, add it here.

## Church PC (Windows, WebView2)
- [ ] The projector window opens full screen on the second monitor (the projector), not on the operator's screen.
- [ ] A real PDF draws properly on the projector: sharp text, fit/fill/fit width, zoom and pan, trim white margins.
- [ ] A real video (MP4 and WebM) plays on the projector, smoothly, from where the operator puts it on air.
- [ ] The video's sound comes out of the projector PC's speakers / mixer, not somewhere else (default output device).
- [ ] Native file pickers open (import, PDF/video, logo and theme images) and dragging a PDF onto the File tab works.
- [ ] A phone on the church Wi-Fi reaches the PC (firewall, Wi-Fi client isolation) and drives the live screen.
- [ ] A signed update from GitHub Releases: offered in Settings, installs only on click, backup taken first, app restarts.
- [ ] The projector switched on or plugged in after the app started, and unplugged mid-service: note what the output does.
- [ ] At the projector's real resolution and shape (4:3 or 16:9) lyrics and verses fill the screen and nothing is cut.
- [ ] Windows display scaling at 125% / 150%: the operator window still fits, nothing clipped.
- [ ] Fades run smoothly on the projector (no stutter or flash), also over an image background.
- [ ] Outline, shadow, coloured band and the Inter font look on the projector as they do in the previews.
- [ ] A full-screen logo shows whole (never cropped); image backgrounds fill the screen without stretching.
- [ ] Shortcuts reach the app in WebView2 (Alt 1-3, Alt S, Alt E, ?, B, L, digits); Ctrl C/V/X/Z/A still work in fields.
- [ ] Closing the window (title bar ×) with unsaved Settings (autosave off): note whether it asks first.
- [ ] The UI language follows Windows: Italian on an Italian Windows, English on an English one.
- [ ] Performance limits (CLAUDE.md) on the church PC, with the real library: a click, search, fade, PDF and video feel as listed; app ready within 10 s of launch.
- [ ] A phone tap reaches the projector within about 0.3 s on the church Wi-Fi.
- [ ] After a two-hour service the app is as quick as at the start and uses under 2.5 GB (Task Manager).
- [ ] In the installed build (not `tauri dev`), Windows and Linux: fades over a blurred background photo are as smooth
      as over black, and the log has no `background not drawn ahead` line.
- [ ] An animated GIF background keeps moving on the projector.
- [ ] A theme with a blurred background image looks the same as before on the projector (soft, not blocky) and its fade is smooth; a blurred background picked for the first time appears sharp for a moment, then blurred.
- [ ] Importing the church's own VideoPsalm songbooks and Bible: counts match VideoPsalm, accents intact, numbers in order.
- [ ] Downloading a Bible from getBible works through the church's internet connection.
- [ ] Left on overnight (Saturday to Sunday): the day's backup is taken on the first round of the new day.
- [ ] The installed (release) build writes `churchdisplay.log` in its log folder; Settings → Registro «Apri la cartella»
      opens it in Explorer and «Copia il registro» puts the log on the clipboard (paste it into a message).
- [ ] A window error reaches the log in the installed build (WebView2): e.g. a PDF that can't be drawn shows up as an
      `output:` or `operator:` line in «Copia il registro».

## Linux (WebKitGTK)
- [ ] PDF draws in the packaged app (AppImage or `tools/wk-shot.py`).
- [ ] Video (MP4 H.264 and WebM) plays with sound in the **released AppImage**, not only in a dev build.
- [ ] The projector window lands on the right monitor (see linux-wayland-output.md).
- [ ] Settings → Registro «Apri la cartella» opens the log folder in the file manager (`xdg-open`).

## Real phones and tablets (iPhone Safari, Android Chrome)
- [ ] Held sideways: tabs rail and live controls column on the chosen sides; upright tablet layouts; Bible tab layouts.
- [ ] Typing in the search box doesn't zoom the page; nothing sits under the notch or the home bar.
- [ ] The phone locked or left idle for a few minutes, then woken: it reconnects and shows what is on air.
- [ ] Video: poster frame and position shown; the seek bar and ±10 s are easy with a thumb.

## Sync over a real cloud folder
- [ ] Two PCs on a real Google Drive for desktop folder: an edit on one arrives on the other; Drive's own delays and
      conflict copies don't break a round.

## Import from other software (tried only on other projects' test files)
- [ ] A real OpenLP library (`songs.sqlite`) and an OpenLyrics export import with the right songbooks, numbers and verse order.
- [ ] A real OpenSong `Songs` folder imports (files without extension).
- [ ] A real OpenLP Bible (`.sqlite`) and a downloaded Zefania XML import with the right book names.
- [ ] WebKitGTK and WebView2 file dialogs let you pick files without an extension (OpenSong), many at once.
- [ ] An EasyWorship or ProPresenter library taken through OpenLP → OpenLyrics arrives intact.

## People
- [ ] Hallway test: someone who has never used the app runs a song, a Bible verse, a PDF, blank and logo, with no help.
      Note where they hesitate.
- [ ] Someone untrained runs the phone remote (song, verses, blank, logo) with no help.
- [ ] The long-offline question (send the held edits or discard them) is understood without explanation.
- [ ] A full rehearsal of a Sunday service on the church PC with the projector and a phone.
- [ ] Readability on the real projector from the back of the room: theme sizes, outline/shadow, contrast.
