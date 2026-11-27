# Autopilot research: following a sung song by ear (2026-11-26 … 27)

The question: can ChurchDisplay move through the slides of the song on air by itself, by listening to the room, on the
church's plain laptop (CPU only), in Italian, with a band and a congregation singing? This page sums up everything tried,
with the numbers. Every run, its exact command and full output is in the test register,
[autopilot-tests.md](autopilot-tests.md) (T1-T13); scope and design notes are in [autopilot.md](autopilot.md).

**Answer so far:** speech-to-text is not reliable enough (user's call, 2026-11-27). Following the room's audio
against an earlier, marked performance of the same song, slide section by slide section, found 50 of 52 slide changes on
11 marked test recordings, at about 3 s from the operator, with 9 wrong moves. That is the direction to build on.

## Data

All of it in `samples/autopilot/` (gitignored: recordings and lyrics). Truth = the user moving the slides by ear
(`drive.py --mark` with the app, `mark.py` without), one `seconds slide` line per change.

| Set | What | Marked |
|---|---|---|
| `room/` | One service, sound-desk/phone recordings: 171, 127 (marked), 108, 253 | 171, 127 |
| `multitrack/` | Three backing singers' own tracks from another service; mixed into vocal-only "buses" for 87, 204, 371 | 87, 204, 371 |
| `copies/` | 51 other performances of 127, 171, 204, 371 from 2023-2026 services (found by the user's matching tool) | 9 + 2 derived (below) |

The two `rec1003` copies are the same performance as the room references, cut differently: their offset was found by
cross-correlation, so their truth is exact (derived from the reference's marks, not marked by hand).
Songs are numbered by their songbook (Grande è il Signore: 127, 171, 204; Inni di Lode: 87, 371).

## Approach 1: speech recognition, then match words to slides

### Engines (CPU, Italian, live)

| Engine | Result | Verdict |
|---|---|---|
| **Vosk small Italian (50 MB) + word list = the song's words** | Streams, 44-57x real time. With the list, almost everything it outputs is a real lyric word; open vocabulary on singing is mostly invented words (T1-T3). | Chosen for the spike |
| Vosk large Italian (2 GB, T8) | Fixed graph, can't take a word list; 6x real time; hears more words, but mostly not in the song: 127 1/5, 171 1/2 | Worse |
| Whisper tiny/base, simulated streaming (T5) | Hears 2-5x more lyric words, but 1.4-2.8 s median compute per 2 s step, stalls up to 33 s; small ran out of memory; with the lyrics as prompt it writes lines that weren't sung | Not live on this CPU |
| Whisper tiny as a background "which slide" check (T6) | Helps a little in T3/T4, never decisive | Dropped |
| Lyrics CTC model for full mixes, w2v-BERT 0.6B int8 ONNX (T9) | Best ears: whole phrases through the loudest part of 127 where Vosk heard ~8 words. 1.9x real time, 1.3 GB RAM (30 s windows ran out of memory). Toy follower 5/5 in order but ~10 s late | Promising ears, too heavy and too late as tried |
| Voxtral Realtime (Mistral, 4B) | Italian streaming, < 0.5 s, but needs a ~16 GB GPU | Wrong hardware |
| Parakeet TDT v3, sherpa-onnx streaming Zipformer | Parakeet is batch-only; no Italian streaming Zipformer exists | Not applicable |

### The follower (words → slides, `spikes/autopilot/src/follow.rs`)
Tracks the position inside the slide on air (forward only, up to 6 words ahead per heard word), moves on when 1 content
word is left ("end of slide"), or jumps when the last 6 words match another slide clearly better (words weighted by
how few slides hold them). Fixes found from the user's marks (T11):
- After a move, the old slide's leftover words are swallowed: all of 371's slides end with the same line, so those words
  finished the new slide too and it moved again within a second (371: 5 wrong moves → 0).
- Move with 1 word left, not 2: 2 was a whole held phrase early on slow songs (204).

### How far it got

| Recordings | Result |
|---|---|
| Clean vocals-only buses (87, 204, 371) | 18/18 changes, 0 wrong, 0.7-4.5 s |
| Recent room recordings (171, 127) | 171 2/2; 127 2/5: in its loud verse 2 and bridge it hears almost nothing |
| 11 marked test copies (other Sundays) | **23/52 changes**, 2 wrong; 0 changes at all on 4 of them (15-20 short, mostly wrong fragments per song) |

Where words get through it is accurate; where the room is loud or the recording older, it goes deaf, and no engine
that runs on this laptop hears enough better. A bigger or slower model would not fix the live timing.

## Approach 2: follow the audio against an earlier performance (no transcription)

Idea from real-time lyrics alignment research (KAIST, ICASSP 2024; JKU 2021): keep one past performance of each song with
its slide times; live, align the room's sound to it and change slide when the alignment passes a recorded change. The
church sings the same songs every few weeks, in the same arrangement, and the service log already records slide
changes, so references could build themselves.

`spikes/autopilot/refalign.py`, numpy + ffmpeg only, ~1 s of CPU per song:
- Features every 0.1 s: chroma 80-2000 Hz (melody) + 40-band log-mel normalised per file (so a vocals-only reference and
  a room recording compare). Cost = 1 − cosine, summed.
- **Plain (T12):** online time warping, the reference may stay or advance 1-2 frames per frame. Exact on the same
  performance (+0.2 s), but a monotonic warp can't follow any change of structure: an extra lead-in shifted every change
  by 70 s, a cut start or a song sung twice vs once broke it.
- **Per section (T13, `--sections`):** the reference's marks cut it into slide sections (204's: 1 2 3 1 2 3). Within a
  section the same warping; any frame may jump to the start of any section (penalty 100 from a section's end, 300 from
  inside one); free start; starts on slide 1, as the operator puts the song on air; a new slide must lead 2 s before
  it goes on air. Slides with identical text (a chorus written out twice) count as one.

### Results on the 11 marked test copies

| Test | Per-section follower | Vosk follower |
|---|---|---|
| 127 rec1003 (same performance) | 5/5, 0 wrong, +2.2 s | 2/5 |
| 127 rec263 (youth group) | 5/5, 1 wrong, mean 5.4 s (worst +15.7) | 0/5 |
| 127 rec368 | 5/5, 0 wrong, 1.5 s | 0/5 |
| 127 rec624 * | 5/5, 2 wrong, 1.2 s | 4/5, 7.0 s |
| 171 rec1003 (same performance) | 2/2, 0 wrong, +2.1 s | 2/2 |
| 171 rec379 * | 2/2, 0 wrong, 2.2 s | 2/2, 16.2 s |
| 171 rec516 | 2/2, 0 wrong, 8.4 s (worst +13.9) | 0/2 |
| 204 rec325 * | 5/5, 0 wrong, 2.4 s | 5/5, 4.3 s |
| 204 rec521 (cut starts on slide 2) | 5/5, 2 wrong, 5.5 s (worst +15.8) | 0/5 |
| 371 rec304 | 7/9, 2 wrong, 3.2 s | 1/9, 2 wrong |
| 371 rec640 * | 7/7, 2 wrong, 2.1 s | 7/7, 4.5 s |
| **Total** | **50/52, 9 wrong** | **23/52, 2 wrong** |

\* marked after the parameters were tuned (held out): 19/19 changes, ~2 s.
The jump penalties and the hold were tuned on the other 7, so those numbers are optimistic.
The two misses are the final repeat of slides 1-2 in 371 rec304: its reference (the vocals bus) doesn't contain it.

## Conclusions
1. Speech-to-text works on clean vocals and on recent, quiet recordings, and goes deaf on loud or older ones. On this
   hardware nothing hears enough better to fix that. Not the engine to build on.
2. Following a reference performance per slide section is the most reliable approach found: it follows melody, which
   survives the room, and handles repeats, cut starts and different lead-ins.
3. What it needs:
   - one marked reference performance per song. Recording the room audio alongside the existing service log would make
     every Sunday a new marked reference;
   - a reference with the whole song: a vocals-only bus misses parts sung by a soloist (371).
4. Still open:
   - the fixed 2 s hold before every change;
   - three changes 14-16 s late;
   - ~1 wrong move per song (often a 2 s visit to another slide and back), which is visible on the projector;
   - choosing among several references per song;
   - songs sung in a structure the reference never had;
   - a live run on the mic, and a Rust port.
   Those decide whether it can drive the screen or should start as a suggestion the operator confirms.

## Reproduce
```
spikes/autopilot/research/prepare.sh       # slide files (songs/) + vocal buses, from samples/
spikes/autopilot/research/ref-board.sh     # per-section follower on every marked copy (env P_END P_ANY HOLD)
spikes/autopilot/research/vosk-board.sh    # Vosk follower on every marked recording (needs the release build)
spikes/autopilot/refalign.py REF REF_TRUTH TEST [--truth T] [--sections --song FILE | --anywhere]
```
Setup (libvosk, models, venvs): [autopilot-tests.md](autopilot-tests.md#setup-home-laptop-linux-12-threads-7-gb-ram).

## Sources
- Park, Yong, Kwon, Nam: [A Real-Time Lyrics Alignment System Using Chroma and Phonetic Features for Classical Vocal
  Performance](https://arxiv.org/abs/2401.09200), ICASSP 2024 ([project page](https://laurenceyoon.github.io/real-time-lyrics-alignment/))
- [On-Line Audio-to-Lyrics Alignment Based on a Reference Performance](https://arxiv.org/abs/2107.14496), 2021
- [mrfakename/w2v-bert-2.0-music-lyrics-ctc](https://huggingface.co/mrfakename/w2v-bert-2.0-music-lyrics-ctc) and its
  ONNX export [redbaty/ytm-lyrics-aligner](https://huggingface.co/redbaty/ytm-lyrics-aligner) (MIT)
- [Voxtral Realtime](https://mistral.ai/news/voxtral-transcribe-2/), [sherpa-onnx pretrained models](https://k2-fsa.github.io/sherpa/onnx/pretrained_models/index.html),
  [Vosk models](https://alphacephei.com/vosk/models)
