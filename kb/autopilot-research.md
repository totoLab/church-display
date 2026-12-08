# Autopilot research: following a sung song by ear (2026-11-26 … 27)

The question: can ChurchDisplay move through the slides of the song on air by itself, by listening to the room, on the
church's plain laptop (CPU only), in Italian, with the band singing and playing? (Every recording is the band, not the congregation.) This page sums up everything tried,
with the numbers. Every run, its exact command and full output is in the test register,
[autopilot-tests.md](autopilot-tests.md) (T1-T14); scope and design notes are in [autopilot.md](autopilot.md).

**Answer so far:** neither approach can drive the screen yet. Speech-to-text (Vosk) goes deaf on loud or older room
recordings, but where it hears it makes no wrong moves (user's call, 2026-11-27: "speech to text is not it"). Following
the room's audio against an earlier, marked performance of the same song, slide section by slide section, keeps going
where Vosk is deaf, but makes about one wrong move per song. Scored honestly (live-only normalisation, one scoring rule,
test groups kept apart, T14), on the 9 test recordings that aren't the reference itself it lands 28 of 45 changes
within 5 s of the operator with 16 wrong moves; Vosk lands 11 with 2. An earlier, flattering count (50/52) used
non-causal features and mixed tuned, held-out and same-performance tests.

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
| Whisper large-v3-turbo on a Vulkan GPU (whisper.cpp q5_0, T15) | 0.45 s per 8 s window on an RX 5700 XT (the same model: 6 s on the CPU). 127: 5/5, 0 wrong; 371: 8/9, 4 wrong; 171: 2/2, 2 wrong. GPU busy about half the time, 1.4 GB VRAM peak | Best ears so far; needs a Vulkan GPU, follower rules not tuned for it |
| Nemotron 3.5 multilingual streaming int8, sherpa-onnx, CPU (T16) | True streaming, 2 cores, 1 GB. 171 2/2 with 0 wrong; 127 2/5 and 371 3/9, never a wrong move | The CPU-only candidate: safe, hears little mid-song |
| Parakeet TDT 0.6B v3 int8, sherpa-onnx, CPU (T16) | Offline model run on windows; 4.5 cores; Spanish-leaning, no language option. 5 of 16 changes, some wrong | Weaker than Nemotron |
| Moonshine v2 | No official Italian; community fine-tune of the small model only | Not tested |
| Nemotron streaming on CUDA | Needs an NVIDIA GPU | Not testable here |
| sherpa-onnx streaming Zipformer | No Italian model found | Not applicable |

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
*(Updated 2026-12-08: on a Vulkan GPU large-v3-turbo runs in 0.45 s per window and hears far more than Vosk, e.g. 127 5/5 with 0 wrong; the limit then moves to the follower's rules. CPU-only, Nemotron 3.5 is safe but hears little. See T15-T16.)*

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

### Results on the 11 marked test copies (T14)

Both followers scored by the same rule (`score` in `src/main.rs`, copied into `refalign.py`): a change counts if the
first move to its slide comes after the previous true change and before the next one; every other move is wrong.
That rule still accepts a move 40 s early, so "within 5 s" is the column that matters. The section follower
normalises the live audio with running statistics only (frames up to now); `--whole-file` gives the old, non-causal
numbers.

| Group | Section follower, live | Section follower, whole-file (old) | Vosk |
|---|---|---|---|
| Same performance as the reference (127, 171 rec1003): proves nothing, not counted | 7/7 within 5 s, 2 wrong | 7/7, 0 wrong | 4/7 made |
| Tuned on (127 rec263, rec368; 171 rec516; 204 rec521; 371 rec304): penalties and hold chosen here | 22/26 made, **15/26 within 5 s**, 10 wrong | 24/26, 19/26, 5 wrong | 1/26 made, 2 wrong |
| Held out (127 rec624, 171 rec379, 204 rec325, 371 rec640)† | 19/19 made, **13/19 within 5 s**, 6 wrong | 19/19, 19/19, 4 wrong | 18/19 made, **10/19 within 5 s**, 0 wrong |

† Not cleanly held out any more: "start on slide 1" was added after seeing their results. New marked copies are needed
for a true held-out score.

Per test (live): [autopilot-tests.md, T14](autopilot-tests.md). The non-causal normalisation was doing real work: going
live, the first seconds are normalised on almost nothing and the follower lands 20-40 s early on 4 changes. Seeding the
running statistics with the reference's did not help consistently (bus references don't fit room audio).
371 rec304 misses the final repeat of slides 1-2 in every setting: its reference (the vocals bus) doesn't contain it.

## Conclusions
1. Speech-to-text works on clean vocals and on recent, quiet recordings, and goes deaf on loud or older ones. On this
   hardware nothing hears enough better to fix that. Not the engine to build on.
2. Following a reference performance per slide section keeps following where Vosk is deaf (tuned group: 15/26 within
   5 s against 1/26): it follows melody, which survives the room, and handles repeats, cut starts and different lead-ins.
   On recordings where Vosk hears (held out) it is only a little better on timing and makes wrong moves Vosk doesn't.
   The two fail differently, so a combination is worth testing: sections for position, Vosk words as a check before a move.
3. What it needs:
   - one marked reference performance per song. Recording the room audio alongside the existing service log would make
     every Sunday a new marked reference;
   - a reference with the whole song: a vocals-only bus misses parts sung by a soloist (371).
4. Still open:
   - a causal normalisation that doesn't throw the first seconds off (live: 4 changes 20-40 s early);
   - fresh marked copies for a clean held-out score;
   - the fixed 2 s hold before every change;
   - ~1-2 wrong moves per song (often a 2 s visit to another slide and back), which is visible on the projector;
   - choosing among several references per song;
   - songs sung in a structure the reference never had;
   - a live run on the mic, and a Rust port.
   Those decide whether it can drive the screen or should start as a suggestion the operator confirms.

## Reproduce
```
spikes/autopilot/research/prepare.sh       # slide files (songs/) + vocal buses, from samples/
spikes/autopilot/research/ref-board.sh     # per-section follower on every marked copy (env P_END P_ANY HOLD)
spikes/autopilot/research/vosk-board.sh    # Vosk follower on every marked recording (needs the release build)
spikes/autopilot/refalign.py REF REF_TRUTH TEST [--truth T] [--sections --song FILE | --anywhere] [--whole-file]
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

## How other software does it (web survey, 2026-12-08; claims read, nothing run)
- **Products** claiming to follow singing: Worship Light, Pewbeam, SundayAssist, Aria, Kerygma, NaveLight (beta). None publishes accuracy.
  No native feature seen for ProPresenter or EasyWorship (one search, not proof).
- **[Lyric-Follow](https://github.com/Syrus555555/Lyric-Follow)** (ProPresenter add-on): Whisper, 5 s window each second, fuzzy LCS of the
  last ~6 words against the current and next 2-3 slides only; advances after 3 words of the next slide; asks for a sound-desk vocal feed.
- **[church-slides](https://github.com/martinmain93/church-slides)** (MIT, the only one found with measurements): not rules but a forward
  filter (a probability over every word position, repeats and jumps as transitions), fed by Whisper words plus chords/melody; late words
  re-filter the past. A switch needs half the probability; going straight back within 4 s needs 0.8; no leaving the blank before a phrase of
  the song is heard; hold while someone talks; a next-slide step waits for the last words or the next opening. Has an Assist mode (suggests,
  operator confirms) for slow PCs. Their code comments give wrong-slide shares of about 0.13-0.2 on their English recordings.
  Their research: vocal separation shelved (triple delay), hosted streaming recognisers deaf to sung band mixes (their `docs/research/`).
