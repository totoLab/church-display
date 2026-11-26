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

## Spike results (2026-11-26, branch `claude/autopilot-spike`, code in `spikes/autopilot/`)
Test audio: a synthetic Italian song (`fixtures/canto-di-prova.txt`, 4 slides, chorus twice) read by espeak-ng,
clean and mixed with pink noise + a low drone. Spoken, not sung.

| | Answer |
|---|---|
| Word list on the small Italian model? | **Yes.** It ships the lookahead graph (`HCLr.fst`/`Gr.fst`) that runtime grammars need. `Model::find_word` reports words missing from its vocabulary (0 of 47 here). |
| Licence | Apache 2.0 (model list on alphacephei.com). `libvosk` is Apache 2.0 too; the `vosk` crate MIT. |
| Word list vs open vocabulary | Word list: near-perfect transcript. Open: garbage on the same audio ("città di napoli", "temevo chat"), 5x slower. |
| Speed | 57-73x real time on one CPU core; model loads in 0.5 s. |
| Follower, clean / noisy / heavy noise | 3/3 slide changes, 0 wrong, every time; switches 0.8-2.1 s before the new slide's first word (one 2 s late at the heaviest noise). |
| Real singing | **Not tested.** No recording here; next step needs a real one (see README). |

Follower lessons (all in `follow.rs` tests):
- Ignore short function words (`e`, `la`, `ci`, `tua`...): they are the first lost under noise and say nothing about position.
- A chorus pasted twice (as VideoPsalm stores it) made the follower hop between the copies. Fix: a jump must explain more of
  the heard words than the slide on air does, and never jump while most heard words belong to the slide on air.
- Track words "since the last change": Vosk partials hold the whole utterance until a pause, so after moving on, the
  already-heard words of that utterance are skipped.

Packaging notes: `libvosk.so` is 26 MB (Linux); the Windows zip brings `libvosk.dll` plus MinGW runtime DLLs to ship
next to the exe. The model (48 MB) should be downloaded on first use of autopilot, not bundled.

## Still to verify
1. Accuracy on real congregational singing over music, recorded in church (the big unknown).
2. Windows build and the mic path on real hardware (`--features mic` compiles on Linux; not run, no mic here).
3. Songs with words missing from the model's vocabulary (names, archaic words): how many, and whether to fall back to the
   `[unk]` token or to sound-alike spellings.
4. Test audio must be public-domain hymns or self-written text (no copyrighted lyrics, see CLAUDE.md).
