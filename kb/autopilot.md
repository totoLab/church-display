# Autopilot (post-MVP, not built)

**Research summary (every approach, results, conclusions): [autopilot-research.md](autopilot-research.md).** As of
2026-11-27 neither engine can drive the screen alone: speech-to-text goes deaf in a loud room, following an earlier
marked performance per slide section keeps going but makes wrong moves (honest scores: T14).
Every test run, with its setup, command and score: [autopilot-tests.md](autopilot-tests.md).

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
| Whisper split at pauses + "local agreement" (whisper_streaming, SimulStreaming, WhisperLiveKit) | simulated, ~3 s delay | good | barely (small models); large-v3-turbo runs in 0.45 s per window on a Vulkan GPU (whisper.cpp) | fallback; mostly Python, would need a Rust rebuild on `whisper-rs`. Tested as windows on the GPU 2026-12-08 (T15) |
| Voxtral Realtime (Mistral, open weights, Apache 2.0) | yes, < 0.5 s | yes | no (4B params, ~16 GB GPU) | wrong hardware |
| NVIDIA Parakeet TDT v3 | no (batch; run on 8 s windows in T16) | yes, no way to force it | yes (4.5 cores) | weaker than Nemotron 3.5 (T16) |
| sherpa-onnx streaming Zipformer | yes | no Italian model found | yes | none exists |
| NVIDIA Nemotron 3.5 multilingual streaming int8 (sherpa-onnx, 2026-06 release) | yes, 560 ms chunks | yes (`it`), 19 transcription-ready locales | yes (2 cores, 1 GB) | safe CPU option, hears little mid-song (T16) |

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
A phone recording from church, 174 s: a few seconds of speech, then one song sung and played by the band
(Grande è il Signore 171, 3 slides: chorus marked "(x2)", verse, chorus). Lyrics read from the user's songbook with
`vp-song.py`, kept out of git. Slide times estimated from the recognised words (nobody marked them by ear): chorus
repeat ends ~96 s, verse to ~133 s, chorus after.

| | Result |
|---|---|
| Open vocabulary | Speech: near-perfect. Singing: fragments of whole lines, mostly the repeated chorus; the rest invented words (place names). |
| Word list | 43 recognised utterances, all real song words; many short (1-3 words). 21x real time open, 50-58x with the list. |
| Follower | Chorus held for its "(x2)" repeat; verse shown 4.8 s **before** the estimated change (during the chorus's last line, as an operator would); last chorus **13.6 s late**; 0 wrong moves. |
| Why late | 108-160 s is the loudest part (the whole band at full volume, ~-17 dB): Vosk caught almost no content words there, so neither rule had anything to go on. |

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

### Sound-desk recordings (2026-11-26)
Four songs from one service, recorded from the sound desk (171, 108, 127, 253 of "Grande è il Signore"; 2.5-7 min).
- Even from the desk, Vosk gets about **one word every 2-5 s** while the band sings, often a short one
  (`io`, `ma`, `tu`). That sparseness, not vocabulary, is the limit.
- 171: same as the phone recording (verse on time, last chorus ~13 s late). 253: one slide, no wrong moves.
- 108: chorus shown ~15 s late. Its last slide only repeats the chorus's last line, so it can't be told apart by ear.
- 127 (7 min, sung in a different order and with more repeats than the slides): many jumps, some only 0.3 s apart.
  Can't be scored without the operator's real timing (`drive.py --mark`).
- Fixes: `(×2)` (multiplication sign) is a repeat marker too; markers are kept out of the word list; curly `’`
  elisions; the small model spells elisions as the bare letter (`t` + `innalziamo`); lyrics' dropped endings
  (`eleviam`, `adorazion`, `passeran`) are listened for as the full word and matched back by prefix. Vocabulary
  coverage went to 100% except `moristi`, with no change in decisions.
- `drive.py` plays a recording and moves the slides in the running app as the autopilot decided, with the word
  list taken from the song on air, and shows what Vosk hears in the terminal.

### Pace prediction (2026-11-26)
- `follow::Pace`: seconds per content word measured from the first placed word of the slide to the latest
  (not from when the slide went on air, so an intro or a lost word doesn't skew it); with fewer than 3 placed
  words, the median pace of the finished slides. Predicted end = latest placed word + words left × pace;
  "(x2)" counts both passes.
- 171's verse: predicted end 132.2 s vs ~133 s estimated real change, where the follower was 14 s late. Chorus:
  97.5 s vs ~96 s. 108 is too sparse (pace swings 1.5-5.7 s/word).
- `--predict` (opt-in) moves on 1.5 s after the predicted end, if ≥ 40% of the slide was heard with its own pace (was 50%, see the scored run below).
  No effect on 171/108 (the verse had only 40% heard); on 127 it replaced some jumps. Unscored until truth exists.
- User: the change to the next slide came too early (when the last line started). `EndOfSlide` fires with
  2 content words left, which is the *start* of a short last line. Now the change is held for
  2 × pace (max 5 s), or until words of the new slide arrive: 171 moved from 91.2 s to 94.9 s. A 1 s head start
  (2 × pace − 1 s) was still "a second too early" for the user, so there is none.
- 2026-11-27, from the user's marks on multitrack vocals: `end_remaining` is now 1, and the old slide's leftover words
  are swallowed after a move (371 double-stepped because all its slides end the same way). See T11 in
  [autopilot-tests.md](autopilot-tests.md).

### Ranking with distinctive words (2026-11-26)
- User: slides share words, so rank them. Every result now scores every slide (`Follower::ranking`, shown on the
  "at" line): a weighted LCS of the recent words, each slide word weighing 1 / number of *different* slides holding
  it (the chorus written twice counts once, so its words stay distinctive against the verses). Jumps use these
  scores with the same thresholds as before.
- Effect: 127 went from 11 to 8 changes (two jumps on shared words gone); 108's chorus jump 1.9 s later; 171 and
  the synthetic songs unchanged.

### First scored run: the user's own timing of 171 (`drive.py --mark`, 2026-11-26)
User's changes: 96.9 s, 130.2 s. Autopilot: 94.9 s (−2.0 s), 146.6 s (+16.4 s), 0 wrong. The prediction had put
the verse's end at 132.2 s, but `--predict` needed 50% of the slide heard and only 40% was. At 40%: +3.6 s,
same moves on 108/127/253. Tuned on the song it was scored on, so it needs confirming on others.
Marked times include the operator's reaction to the sound, while the user also judged 93.9 s "a second early"
by watching: both point to changing right at the line's end, not before.

### Bigger model? Whisper as simulated streaming (2026-11-26)
User: "maybe the model is too small or the pc is too slow", and it must stream. Test: faster-whisper (int8, 4 threads,
separate venv), every 2 s transcribe the last 8 s with the song's lyrics as prompt; first 170 s of 127, home laptop (7 GB RAM).
| | lyric words heard | cost per 2 s step |
|---|---|---|
| Vosk small + word list | 23 | 23x real time |
| Whisper base | 55 | median 2.8 s: can't keep up |
| Whisper tiny | 117 (inflated by loops) | median 1.4 s, spikes of 17-25 s |
- Whisper hears whole lines where Vosk gets single words, and shows a spoken prayer at ~90-110 s (one cause of 127's wrong jumps).
- Whisper encodes a full 30 s window on every pass however little audio is new, so streaming it costs a lot on a CPU.
- The lyrics prompt makes it hallucinate: it writes out lines not being sung, or loops one (slide 4's opening line three times in one result). Never trust
  a Whisper result that is longer than the audio could hold.
- "small" was killed for running out of memory (7 GB laptop with the app and the editor open); the spikes are likely memory too.
- Direction (2026-11-26, superseded 2026-12-08, see the last section): Vosk stays the live engine (timing); Whisper tiny as a slower background check of *which slide* is sung.
  Re-measure on the church PC before deciding.

### Background check with Whisper tiny (2026-11-27)
- `whisper-hints.py`: one worker, whenever free, transcribes the latest 8 s; each result counts from audio time +
  measured compute time (honest lateness). The spike takes them with `--hints`; `Follower::hint` ranks the slides on
  them and jumps only if another slide wins by the usual margin, never back to the slide just left within 10 s.
- Moving the position on hints was tried and removed: stale words ended a "(x2)" pass early, then a hint jumped to the
  chorus copy.
- **The lyrics prompt is harmful**: Whisper writes the prompt's lines into every window (slide 4's lines from 48 to 60 s
  while something else was sung), and into a spoken prayer. A per-result loop filter can't catch the same invented
  line in every window. Without a prompt it misspells but invents nothing.
- Scores with the prompt: 171 −2.0/+16.4 s → +5.1/−4.2 s (1 extra); 127 worse (1/5). Without prompt: 171 same as Vosk
  alone, 127 same changes but 6 wrong moves instead of 3. Every run: [autopilot-tests.md](autopilot-tests.md).
- Unprompted Whisper shows what 127's recording really holds: 0-40 s and 40-72 s other singing (words not in the
  song), 75-125 s a spoken prayer, the song itself from ~130 s (slide 1), slide 2 ~161 s, chorus
  ~180 s. Resolved: that was a stale WAV of an older merge; the current 321 s file fits the user's marks (T7).

## 127 on the current recording, and the large Vosk model (2026-11-27)
- Small + word list: → 2 −0.4 s, → 3 +1.9 s (`--predict`), then stuck on the chorus. From 115 to 170 s (verse 2,
  bridge) it hears ~8 content words, mostly shared by 3-6 slides. The limit is hearing, not the follower.
- The large Italian model (2 GB) can't take a word list, runs at 6x real time, and scores worse (127 1/5, 171 1/2):
  more words heard, mostly not in the song. Small + word list stays the engine. Details: T8 in
  [autopilot-tests.md](autopilot-tests.md).
- Compute on the laptop: median 0.7 s per pass, 90th percentile 2-8 s, worst 9-25 s.

## Bigger ears on a GPU, and CPU-only engines (2026-12-08)
User: "can we try the approach with a bigger transcription model?" then "can it run live?", "why not the GPU?", then a list of CPU-friendly engines.
Full tables: [autopilot-tests.md](autopilot-tests.md) T15-T17.
- **Whisper large-v3-turbo is too slow on this CPU (6 s per 8 s window) but fast on a GPU**: whisper.cpp with Vulkan on an AMD RX 5700 XT
  takes 0.45 s, so it can keep up live. (faster-whisper cannot use this card: CTranslate2 is CUDA only.) With a quantized model: 127 5/5,
  371 8/9, 171 2/2 (0 to 4 wrong moves). Its transcripts are far better than Vosk's on room recordings.
- **The remaining errors are the follower's**: early moves on repeated or identical sections (371 slides 6-8, 171 slide 3), and every
  change on 127 about 2-5 s early. The follower was built around Vosk's word-by-word output; Whisper delivers whole lines in bursts.
- **CPU-only: Nemotron 3.5 streaming is the one worth keeping** (2 cores, 1 GB, real time, no wrong moves in 3 recordings, but it misses
  much of 127 and 371). Parakeet v3 is weaker and heavier. Moonshine has no official Italian.
- Not yet decided: which engine the app would ship, and whether it can assume a GPU. The church PC's hardware is unknown.
- Caveats: replays of files (whisper-cli reloads the model on each call; the 0.57 s load is subtracted from the cost), three recordings, one pass each.
- **All 11 marked copies (T18):** Whisper makes 49/52 changes but 24 wrong moves and only 23 within 5 s; Nemotron 30/52 with 2
  wrong. Neither beats reference following on timing (35 within 5 s). The three-recording picture above flattered Whisper.
- **Whisper-specific follower (`--bursts`, T19):** wrong moves 24 → 8, within 5 s 23 → 33 of 52; held out alone 12 → 4 wrong.
  Still not hands-off: song 171 can jump 40 s early.

## Still to verify
Speech-to-text items (word-list vocabulary gaps, `--predict` threshold, 108 marks) are on hold since 2026-11-27.
For reference following, see "Still open" in [autopilot-research.md](autopilot-research.md#conclusions):
1. A live run on the mic, then a Rust port of `refalign.py --sections`.
2. Recording the room audio next to the service log, so each Sunday becomes a marked reference.
3. Choosing among several references of a song; songs sung in a structure no reference has.
4. Automatic advance or suggestion only, decided on the live run.
5. Windows build and the mic path on real hardware (`--features mic` compiles on Linux; not run, no mic here).
6. Test audio in the repo must be public-domain hymns or self-written text (no copyrighted lyrics, see CLAUDE.md).

Gotcha: shell scripts that do arithmetic with `printf`/`bc` must run under `LC_ALL=C`; an Italian locale prints decimal commas (`make-test-audio.sh` produced a wrong truth file until it did).
