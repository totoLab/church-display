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

## To verify in the spike
1. The small Italian model accepts a runtime word list (Vosk small models usually do, big ones do not).
2. Accuracy on real congregational singing over music. If poor, autopilot only highlights the suggested slide.
3. The model's licence allows shipping or downloading it from an MIT project.
4. Test audio must be public-domain hymns or self-written text (no copyrighted lyrics, see CLAUDE.md).
