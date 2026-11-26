# Autopilot (post-MVP, not built)

Follow the song on air by ear: listen to the room and move to the next slide as it is sung.

## Scope (user's decision, 2026-11-26)
- Works on the song on air only. It never chooses a song, never shows Bible verses, never listens "globally".
- Off by default. The operator turns it on on purpose (planned: key `A`, a button in the slide column, the phone remote).
- Switches itself off when that song leaves the air (another song, Bible, Blank, Logo). Turning it on again is a new, deliberate act.
- Manual next/prev keeps working while it runs; autopilot re-syncs from wherever the operator put it.

## Why the narrow scope helps the engine
The words to expect are known in advance: the lyrics of one song. So recognition does not need a good transcript,
only "which line of this song is being sung". The recognizer is limited to the song's own words, and the matcher only
has to decide between "still this slide", "next slide" and "back to the chorus".

## Streaming engine (research, 2026-11-26)
| Option | Streaming | Italian | Runs on a plain CPU | Verdict |
|---|---|---|---|---|
| Vosk, small Italian model (~50 MB), word list = the song | yes, partial results under 1 s | yes | yes | **chosen for the spike** |
| Whisper split at pauses + "local agreement" (whisper_streaming, SimulStreaming, WhisperLiveKit) | simulated, ~3 s delay | good | barely (small models) | fallback; mostly Python, would need a Rust rebuild on `whisper-rs` |
| Voxtral Realtime (Mistral, open weights, Apache 2.0) | yes, < 0.5 s | yes | no (4B params, ~16 GB GPU) | wrong hardware |
| NVIDIA Parakeet TDT v3 | no (batch) | yes | yes | not streaming |
| sherpa-onnx streaming Zipformer | yes | no Italian model found | yes | only if one appears |

Integration plan: `cpal` mic capture → 16 kHz mono → `vosk` crate (MIT; ship `libvosk` DLL/.so as a Tauri resource,
download the model on first use) with the word list of the song on air, reloaded when the song changes → fuzzy match of
partial results against the slides → advance → WebSocket to the UI.

## Spike results (2026-11-26, branch `autopilot-spike`, code in `spikes/autopilot/`)
Test audio: a synthetic Italian song (`fixtures/canto-di-prova.txt`, 4 slides, chorus twice) read by espeak-ng,
clean and mixed with pink noise + a low drone. Spoken, not sung.

| | Answer |
|---|---|
| Word list on the small Italian model? | **Yes.** It ships the lookahead graph (`HCLr.fst`/`Gr.fst`) that runtime grammars need. `Model::find_word` reports words missing from its vocabulary (0 of 47 here). |
| Licence | Apache 2.0 (model list on alphacephei.com). `libvosk` is Apache 2.0 too; the `vosk` crate MIT. |
| Word list vs open vocabulary | Word list: near-perfect transcript. Open: garbage on the same audio ("città di napoli", "temevo chat"), 5x slower. |
| Speed | 57-73x real time on one CPU core; model loads in 0.5 s. |
| Follower, clean / noisy / heavy noise | 3/3 slide changes, 0 wrong, every time; switches 0.8-2.1 s before the new slide's first word (one 2 s late at the heaviest noise). |
| Real singing | See "Real recording" below. |

### Real recording (2026-11-26)
A phone recording from church, 174 s: a few seconds of speech, then one song with band and congregation
(Grande è il Signore 171, 3 slides: chorus marked "(x2)", verse, chorus). Lyrics read from the user's songbook with
`vp-song.py`, kept out of git. Slide times estimated from the recognised words (nobody marked them by ear): chorus
repeat ends ~96 s, verse to ~133 s, chorus after.

| | Result |
|---|---|
| Open vocabulary | Speech: near-perfect. Singing: fragments of whole lines, mostly the repeated chorus; the rest invented words (place names). |
| Word list | 43 recognised utterances, all real song words; many short (1-3 words). 21x real time open, 50-58x with the list. |
| Follower | Chorus held for its "(x2)" repeat; verse shown 4.8 s **before** the estimated change (during the chorus's last line, as an operator would); last chorus **13.6 s late**; 0 wrong moves. |
| Why late | 108-160 s is the loudest part (band + full congregation, ~-17 dB): Vosk caught almost no content words there, so neither rule had anything to go on. |

Verdict: following works where words get through and never went wrong; when the room gets loud, recognition gets
sparse. Usable as an assistant that the operator can override with → at any time, not as a hands-off driver. Next tests:
a recording from the sound desk (cleaner) instead of a phone in the room, and more songs.

Follower lessons (all in `follow.rs` tests):
- Track the position inside the slide, forward only: each heard word must come after the last one matched (up to 6 words
  ahead; further only if the previous word sits just before it). A chorus that starts and ends with the same line made the
  "last line heard" rule fire on the next pass's first line.
- Move on with 2 content words left: that is the slide's last line, the moment a good operator presses next. Waiting for the
  very last word missed the change when it was swallowed by the music.
- Honour repeat markers at the end of a slide ("(x2)", "x 3", "(bis)"): VideoPsalm writes them in the lyrics.
- Jumps: real singing gives scattered words, never a whole opening line, so judge which slide explains the recent words
  best anywhere in it (at least 3 words, 2 more than the slide on air); nearest forward copy wins between identical choruses.
- Ignore short function words (`e`, `la`, `ci`, `tua`, `[unk]`...): they are the first lost under noise and say nothing about position.
- Track words "since the last change": Vosk partials hold the whole utterance until a pause, so after moving on, the
  already-heard words of that utterance are skipped.

Packaging notes: `libvosk.so` is 26 MB (Linux); the Windows zip brings `libvosk.dll` plus MinGW runtime DLLs to ship
next to the exe. The model (48 MB) should be downloaded on first use of autopilot, not bundled.

## Service log: real slide timings from Sundays (2026-11-26)
The app appends every on-air command to `<app data>/service-log/YYYY-MM-DD.jsonl` (UTC date; Linux
`~/.local/share/org.churchdisplay.app/`, Windows `%APPDATA%\org.churchdisplay.app\`). One JSON line per command:
`t` (Unix ms), `by` (`operator` or `phone`), the command as sent, and the state it led to (`kind`, `song_id`, `title`,
`index`, `label`, `slides`, `blank`, `logo`). Always on: the crew would not remember to switch it on. No lyrics in it.

To get test data: record the room during the service and note when the recording started (the phone's file time is
usually enough; clap and press → at the same moment if you want it exact), then
`spikes/autopilot/log-to-truth.py LOG --start "2026-11-29 10:31:05" --db library.sqlite --out DIR` writes, per song
on air, `NN-truth.txt` for `--truth` and `NN-song.txt` for `--song` (seconds from the start of the recording). Cut the
WAV or not: times are from the recording's start. The operator's presses are a human's timing (often a little late or
early), so the truth is "when the operator moved", not "when the first word was sung".

## Still to verify
1. More real songs, and a recording from the sound desk instead of a phone in the room (one phone recording tested so far, see above).
2. Windows build and the mic path on real hardware (`--features mic` compiles on Linux; not run, no mic here).
3. Songs with words missing from the model's vocabulary (names, archaic words): how many, and whether to fall back to the
   `[unk]` token or to sound-alike spellings.
4. Test audio must be public-domain hymns or self-written text (no copyrighted lyrics, see CLAUDE.md).
