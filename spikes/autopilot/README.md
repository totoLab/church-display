# Autopilot spike

Throwaway test, not part of the app: can Vosk follow the song on air by ear, on a plain CPU?
Background and decisions: [../../kb/autopilot.md](../../kb/autopilot.md).

It loads one song, limits Vosk to that song's words, feeds audio in 100 ms chunks like a live stream,
and prints when it would change slide.

## Setup
1. **libvosk** from https://github.com/alphacep/vosk-api/releases (v0.3.45):
   `vosk-linux-x86_64-0.3.45.zip` or `vosk-win64-0.3.45.zip`. Unzip, set `VOSK_LIB_DIR` to that folder.
   On Windows also put `libvosk.dll` (and the other DLLs in the zip) next to the built `.exe` or on `PATH`.
2. **Model**: https://alphacephei.com/vosk/models/vosk-model-small-it-0.22.zip (48 MB, Apache 2.0). Unzip anywhere.
3. Microphone input needs the `mic` feature (Linux: `apt install libasound2-dev`).

## Run
```
cargo build --release --features mic
# live, from the default microphone
target/release/autopilot-spike --model PATH/vosk-model-small-it-0.22 --song fixtures/canto-di-prova.txt --mic
# from a file (16 kHz, 16-bit mono WAV) and scored against expected slide times
./make-test-audio.sh fixtures/canto-di-prova.txt /tmp/ap        # espeak-ng reads the song
target/release/autopilot-spike --model ... --song fixtures/canto-di-prova.txt --wav /tmp/ap/noisy.wav --truth /tmp/ap/truth.txt
```
`--free` switches off the word list (open vocabulary) to compare. `--quiet` hides the partial results.

To try a real recording, take the song from a VideoPsalm songbook with
`./vp-song.py SONGBOOK.json 171 > /tmp/song.txt` (number or part of the title), convert the audio with `ffmpeg -i in.m4a -ac 1 -ar 16000 -sample_fmt s16 out.wav`, write the song as a
text file (slides separated by a blank line) and, for scoring, a truth file with one `seconds slide_index` line per slide
(index from 0). Keep real lyrics and recordings out of git (copyright).

From a real service, `./log-to-truth.py` writes both files from the app's service log and the time the recording
started (see the script's header and kb/autopilot.md).

## Against the real app
Start ChurchDisplay (`npm run tauri dev`), put a song on air, then:
```
./drive.py RECORDING.mp3                 # autopilot listens, then plays it aloud and moves the slides in the app
./drive.py RECORDING.mp3 --mark t.txt    # you move the slides while it plays: saves your timing as truth
./drive.py RECORDING.mp3 --truth t.txt   # autopilot, scored against your timing
```
The word list is built from the slides on air in the app. The terminal shows what Vosk hears (partial words
in grey, final words in bold, position in the slide) and each slide change. Live state only, no library writes.

## Whisper (engine comparison and background check)
A separate venv, not needed for the rest: `uv venv -p 3.13 ~/.local/share/autopilot-whisper && uv pip install -p ~/.local/share/autopilot-whisper/bin/python faster-whisper`.
```
~/.local/share/autopilot-whisper/bin/python -I whisper-hints.py SONG.txt REC.wav --no-prompt > hints.txt
target/release/autopilot-spike --model ... --song SONG.txt --wav REC.wav --hints hints.txt --truth t.txt
```
`--predict` moves on when a slide's predicted end has passed. Every run so far and its score:
[../../kb/autopilot-tests.md](../../kb/autopilot-tests.md).

## Code
- `src/follow.rs`: the follower (pure logic, unit-tested): position inside the slide, repeats, jumps.
- `src/main.rs`: Vosk setup, word list, WAV / microphone input, scoring.
- `whisper-hints.py`: Whisper tiny as a late background check of which slide is sung (`--hints`).
- `whisper-stream.py`: Whisper as simulated streaming against a Vosk log (lyric words heard, compute per step).
- `drive.py`: replays the autopilot on the app over its WebSocket, or records the operator's timing.
- `vp-song.py`: one song from a VideoPsalm songbook in the spike's format (same parsing as `src-tauri/src/import.rs`).
- `mark.py`: record the operator's timing without the app (plays the file, shows the slides, Enter = next slide).
- `refalign.py`: follows a song against an earlier marked performance, no speech recognition (`--sections` = per
  slide section; `--whole-file` = the old, non-causal normalisation). See [../../kb/autopilot-research.md](../../kb/autopilot-research.md).
- `research/`: `prepare.sh` (slide files + vocal buses into `samples/autopilot/`), `vosk-board.sh` and `ref-board.sh`
  (score every marked recording), `ctc_hear.py`/`ctc_follow.py` (lyrics CTC model test, T9).

Data for all of it lives in `samples/autopilot/` (gitignored): `room/`, `multitrack/`, `copies/` (recordings and
`*-truth.txt` marks), `songs/` (slide files, lyrics), `work/` (16 kHz WAVs, regenerable).
