# Autopilot test register

Every test run of the autopilot spike (`spikes/autopilot/`), so any of them can be rerun and compared.
What the results mean and what was decided: [autopilot.md](autopilot.md). No lyrics here: slides are named by number.

## Setup (home laptop, Linux, 12 threads, 7 GB RAM)

| Piece | Where | How |
|---|---|---|
| libvosk 0.3.45 | `~/.local/share/vosk/vosk-linux-x86_64-0.3.45/` | Linux zip from the vosk-api GitHub releases |
| Vosk model | `~/.local/share/vosk/vosk-model-small-it-0.22/` | alphacephei.com models page (48 MB zip) |
| Spike build | `spikes/autopilot/target/release/autopilot-spike` | `export VOSK_LIB_DIR=~/.local/share/vosk/vosk-linux-x86_64-0.3.45 RUSTFLAGS="-L $VOSK_LIB_DIR"; cargo build --release` (tests also need `LD_LIBRARY_PATH=$VOSK_LIB_DIR`) |
| Lyrics CTC model (T9) | `~/.local/share/autopilot-ctc/` (`aligner-int8.onnx` + venv with onnxruntime, transformers) | Hugging Face `redbaty/ytm-lyrics-aligner` |
| Whisper | venv `~/.local/share/autopilot-whisper/` (faster-whisper 1.2.1, ctranslate2 4.9.1) | `uv venv -p 3.13 ~/.local/share/autopilot-whisper && uv pip install -p ~/.local/share/autopilot-whisper/bin/python faster-whisper`; models download from Hugging Face on first use |
| Data | `samples/autopilot/` (gitignored, holds lyrics and recordings) | `room/` room recordings, `multitrack/` per-singer tracks + vocal buses, `copies/` other Sundays (tests), `songs/` slide files, `work/` 16 kHz WAVs (regenerable) |
| User's timing | `<audio>-truth.txt` next to its audio (`NNN-truth.txt` for room and multitrack) | `drive.py REC --mark FILE` (app running) or `mark.py REC FILE SONG` (no app); one `seconds slide` line per change, slide from 0 |
| Scripts | `spikes/autopilot/research/` | `prepare.sh` (slide files + vocal buses), `vosk-board.sh`, `ref-board.sh`, `ctc_hear.py`, `ctc_follow.py` |

Test inputs (they hold lyrics, so they stay in `samples/`): `spikes/autopilot/research/prepare.sh` writes the slide
files to `samples/autopilot/songs/NNN.txt` (`vp-song.py`, blank line between slides) and mixes the vocal buses. The boards
make the 16 kHz WAVs in `work/` on demand, and remake one when its recording is newer: T4's old scores came from a
stale 127 WAV. In the commands below, `$T` was the session scratchpad: today `$T/NNN.txt` is `songs/NNN.txt` and
`$T/NNN.wav` is `work/<recording name>.wav`.
Scoring: `--truth FILE` prints, per expected change, the autopilot's time and the delta (negative = early), then
"N/M changes made, K extra or wrong". A change counts if the right slide goes on air after the previous expected change
and before the next one.

## Recordings

| Song | Length | Slides | User's timing |
|---|---|---|---|
| 171 | 174 s | 3: chorus "(x2)", verse, chorus | 96.9 s → 2, 130.2 s → 3 |
| 108 | 178 s | 3: verse "(x2)", chorus "(×2)", last line of the chorus | not marked |
| 127 | 321 s (re-merged 2026-11-26 23:23, the 120 s before the song cut) | 6: verse, bridge, chorus, verse, bridge, chorus | 28.6, 56.5, 115.6, 143.2, 170.1 s |
| 253 | 151 s | 1 | not needed |

## T1. Synthetic song (espeak-ng)
`./make-test-audio.sh fixtures/canto-di-prova.txt $T/ap`, then `autopilot-spike --model $M --song fixtures/canto-di-prova.txt --wav $T/ap/{clean,noisy}.wav --truth $T/ap/truth.txt --quiet`.
Truth: 9.53, 17.13, 26.13 s. Before the run, `make-test-audio.sh` needed `LC_ALL=C` (it wrote "9,53").

| Version | Clean | Noisy |
|---|---|---|
| First home run (2026-11-26) | 3/3: −2.83, −1.83, −1.93 s | 3/3: −1.93, −1.83, −1.93 s |
| End-of-slide hold, 1 s head start | 3/3 (unchanged) | 3/3: −1.83, −1.73, −1.83 s |
| Hold, no head start (current) | 3/3: −2.83, −1.83, −1.93 s | 3/3: −0.83, −0.73, −0.83 s |

0 wrong moves in every run. Rerun after every follower change.

## T2. Sound-desk recordings, unscored (Vosk + word list)
`autopilot-spike --model $M --song $T/NNN.txt --wav $T/NNN.wav`

| Step | 171 | 108 | 127 | 253 |
|---|---|---|---|---|
| First run | 91.2 → 2, 146.6 → 3 | 113.0 → 2 | 12 changes | none |
| After `(×2)`, markers, elisions, word endings | same | same | 11 changes | none |
| Word-list coverage | 46/46 words | 37/37 | 59/60 (`moristi` missing) | 34/34 |
| After ranking by distinctive words | same | 114.9 → 2 | 8 changes | none |

Speed: 22-25x real time with the word list. Vosk hears about one content word every 2-5 s while the band sings.

## T3. Song 171 against the user's timing
`autopilot-spike ... --song $T/171.txt --wav $T/171.wav --truth ../../samples/autopilot/room/171-truth.txt [--predict] [--hints FILE]`

| Version | → slide 2 (96.9 s) | → slide 3 (130.2 s) | Wrong |
|---|---|---|---|
| Change as soon as the last line starts | 91.2 s (−5.7) | 146.6 s (+16.4) | 0 |
| Hold for the last line, 1 s head start (user: "too early") | 93.9 s (−3.0) | 146.6 s (+16.4) | 0 |
| Hold, no head start (user: OK by ear) | 94.9 s (−2.0) | 146.6 s (+16.4) | 0 |
| + `--predict`, slide ≥ 50% heard | 94.9 s (−2.0) | 146.6 s (+16.4) | 0 |
| + `--predict`, slide ≥ 40% heard | 94.9 s (−2.0) | 133.8 s (+3.6) | 0 |
| + Whisper hints, lyrics prompt | 102.0 s (+5.1) | 126.0 s (−4.2) | 1 |
| + Whisper hints, no prompt | 94.9 s (−2.0) | 146.6 s (+16.4) | 0 |

The 40% threshold was tuned on this song: confirm on others. With the prompt, the extra move was a jump to the
identical chorus copy (slide 3) at 54.9 s; with hints also moving the position (removed) it came from an "(x2)"
pass counted early.

## T4. Song 127 against the user's timing
`autopilot-spike ... --song $T/127.txt --wav $T/127.wav --truth ../../samples/autopilot/room/127-truth.txt [--predict]`

Current recording (321 s, 2026-11-27):

| Version | Made | → 2 | → 3 | → 4 | → 5 | → 6 | Wrong |
|---|---|---|---|---|---|---|---|
| Vosk small | 3/5 | −0.4 | +18.3 | −35.5 | missed | missed | 3 |
| Vosk small + `--predict` | 2/5 | −0.4 | +1.9 | missed | missed | missed | 2 |

Vosk small hears ~8 content words from 115 to 170 s (verse 2 and bridge), most of them in 3-6 slides; the one word only
slide 4 has came as a partial result and was dropped from the final one. So the follower stays on the chorus.

Stale: the 2026-11-27 rows (full 441 s file, `127c` cut, Whisper hints) ran on a WAV of the older 441 s merge,
whose first 120 s were not the song; that is what T7 saw. Not comparable, rerun if needed.

## T5. Bigger model: Whisper as simulated streaming
`whisper-stream.py $T/127.txt $T/127.wav $T/127.log 170 MODEL` (venv python, `-I`): every 2 s, transcribe the
last 8 s with the lyrics as prompt, 4 threads, int8. Counts lyric content words heard in the first 170 s of 127,
against Vosk's log of the same audio.

| Engine | Lyric words heard | Compute per 2 s step | Live? |
|---|---|---|---|
| Vosk small + word list | 23 | ~0.1 s | yes |
| Whisper base | 55 | median 2.76 s, max 32.6 s | no |
| Whisper tiny | 117 (inflated by invented lines) | median 1.43 s, max 24.9 s | only between stalls |
| Whisper small | killed: out of memory (8 threads, app and editor open) | | |

## T6. Whisper tiny as a background check
`whisper-hints.py $T/NNN.txt $T/NNN.wav [--no-prompt] > $T/NNN.hints`: one worker, whenever free, transcribes the
latest 8 s; each result counts from audio time + measured compute time. Results with more than 4 words/s or a
repeated 4-word run are dropped. Scores in T3/T4 ("+ Whisper hints").

| Run | Passes | Kept | Dropped | Compute median / 90th pct / max |
|---|---|---|---|---|
| 127c, prompt | 69 | 64 | 5 | 0.73 / 8.17 / 23.6 s |
| 171, prompt | 74 | 67 | 6 | 0.68 / 2.33 / 25.5 s |
| 127c, no prompt | 112 | 90 | 3 | 0.73 / 3.07 / 12.2 s |
| 171, no prompt | 91 | 66 | 2 | 0.67 / 3.53 / 8.9 s |

## T7. What the old 441 s merge of 127 held (unprompted Whisper, read by hand)
0-72 s other singing (words not in the song), 75-125 s a spoken prayer, the song from ~130 s. Resolved 2026-11-27: the
file in `samples/autopilot/room/` (then `samples/audio/`) was already re-merged without those 120 s and the user's marks fit it; T5, T6 and the old T4
rows used a stale WAV of the older merge.

## T8. Vosk large Italian (`vosk-model-it-0.22`)
`~/.local/share/vosk/vosk-model-it-0.22/` (1.3 GB zip, 2.0 GB unpacked; needs ~4 GB free to unzip). Same commands with
`--model` pointing there. Its graph is fixed (`HCLG.fst`), so the word list is ignored: with or without `--free` the
runs are identical.

| Song | Large model | Small + word list (T3/T4) | Speed large / small |
|---|---|---|---|
| 171 | 1/2: → 2 at −36.2 s, → 3 missed, 1 wrong | 2/2, 0 wrong | 5-6x / 44x real time |
| 127 | 1/5: → 2 at −4.5 s, rest missed, 1 wrong | 3/5 | 6x / 44x |

Lyric words heard (final results, words over 3 letters that are in the song; all / from 115 to 170 s):

| Song | Small + list | Small free | Large free |
|---|---|---|---|
| 127 | 37 / 3 (of 39 long words) | 15 / 4 (of 74) | 25 / 7 (of 96) |
| 171 | 31 (of 31) | 17 (of 57) | 20 (of 50) |

The large model hears a few more lyric words than the small one without a list, and many more words that are not in the song;
the word list on the small model beats both. A bigger Vosk model is not the way forward.

## T9. Lyrics CTC model on full mixes (`redbaty/ytm-lyrics-aligner`, int8 ONNX)
w2v-BERT 2.0 fine-tuned on sung lyrics with the band (no separation), MIT, 0.6B params, 921-char vocab (Latin included;
Italian not reported). `aligner-int8.onnx` 587 MB in `~/.local/share/autopilot-ctc/`, venv there (onnxruntime +
transformers for `SeamlessM4TFeatureExtractor`; golden front-end check matches exactly). Scripts in the session
`spikes/autopilot/research/`: `ctc_hear.py` (greedy decode, N s windows + 2 s context), `ctc_follow.py` (toy follower).
- 30 s windows: killed for running out of memory (~6 GB free). 12 s windows: 1.26 GB RSS, 168 s compute for 321 s of audio (4 threads,
  ~1.9x real time including the context overlap). Tight but possible live.
- Hearing: whole phrases through verse 2 and the bridge of 127 (115-170 s), where Vosk caught ~8 words. Best ears so far.
- Toy follower (char trigrams, forward only): 127 **5/5 in order, 0 wrong**, but +9 to +14 s late (window 6 s, streak 1).
- As `--hints` into the Vosk follower: worse (2/5, 2-3 wrong). The hints path expects whole-window Whisper checks.
- Next: score each slide by CTC likelihood (forced alignment of slide text over the last few seconds) instead of greedy text.

## Not tested yet
- 108 against the user's timing.
- Microphone input live (`--features mic`), Windows, the church PC.
- ~~Whisper on a faster PC, or with more memory free.~~ Done 2026-12-08 on a desktop, large-v3-turbo on a GPU: T15.

## T10. Multitrack vocals (vocals-only bus), 2026-11-27
Per-singer WAVs (48 kHz mono) in `samples/autopilot/multitrack/<recording>/`, mixed with ffmpeg `amix=normalize=0` + `alimiter`
into `bus-<n>-<title>.wav` next to them (371 = 588-845 s and 204 = 1015-1212 s of recording 1-2-3; 87 = recording 4).
- **Tracks of one recording don't necessarily start together.** Recording 4 (tracks in file-name order): singer 2 +450 ms early, singer 3 440 ms late (the file
  lengths differ by the same amounts). Measure with cross-correlation of 10 ms envelopes before mixing; 1-2-3 was within 10 ms.
- The soloist's song (Se ciò non è Amor) is not on the backing-vocal tracks and could not be located.
- Truth marks: `spikes/autopilot/mark.py` (plays the file, shows the slides, Enter = next) when the app isn't running.
- Recording 4's alignment and the bus cuts are in `research/prepare.sh`.
- Scores against the user's marks (Vosk small + word list; `--predict` makes no difference here):

| Song | Vosk follower | CTC toy follower |
|---|---|---|
| 87 (aligned bus) | **6/6, 0 wrong**, −2.4 to +1.9 s | 6/6, +2.4 to +7.3 s late |
| 371 | 6/7, **5 wrong** (two quick double steps at 129 and 144-146 s, a jump back at 153, 6 skipped, 7 retaken at 222); the rest within ±1.6 s | 6/7, starts 80 s early on slide 3, then +2.5 to +6.4 s |
| 204 (sung twice) | **5/5, 0 wrong** incl. the restart; changes 5.6-6.1 s early, restart +8.1 s | 2/5 (forward-only, can't restart) |

- On a clean vocals-only bus the Vosk follower is as good as on 171: when it moves, it is within ~2 s. Its failures on 371 are
  over-eager moves (`EndOfSlide` firing twice in a second), not deafness: the follower's rules, not the engine, are next.
- The CTC slide-per-10 s view (trigram best match) suggested 87 had a returning chorus; the marks show it doesn't. Don't trust
  that view for structure.

## T11. Follower fixes from the multitrack marks (2026-11-27)
Scoreboard (Vosk small + word list, `--predict`; changes made, wrong moves, mean |delta|):

| Song | Before | Leftover fix | + `end_remaining` 2 → 1 |
|---|---|---|---|
| 87 | 6/6, 0, 1.2 s | same | 6/6, 0, **0.8 s** |
| 204 | 5/5, 0, 6.3 s | same | 5/5, 0, **4.5 s** (still 2.5-4.6 s early) |
| 371 | 6/7, **5 wrong**, 3.5 s | **7/7, 0, 0.9 s** | 7/7, 0, **0.7 s** |
| 171 | 2/2, 0, 2.8 s | same | 2/2, 0, 2.3 s |
| 127 | 2/5, 2, 1.1 s | same | 2/5, 2, 1.5 s (room audio; hearing-limited, see T7/T8) |

- **Leftover words**: every slide of 371 ends with the same line. The follower moved with words of the old slide still
  to come; heard after the move, they matched the end of the new slide too, so it moved again within a second. Now the
  old slide's remaining words (`tail`) are swallowed when they come first after a move (`leftover` in `follow.rs`).
- **`end_remaining` 1**: with 2 it moved a whole held phrase early on slow songs (204); 0 helps 204 but hurts 87.
  204 stays early: its last words are sung slowly, and the operator moves when the next slide starts.
- The jump back at 153 s in 371 was the follower recovering from the double step, not a bug of its own.

## T12. Following against an earlier performance (no speech recognition), 2026-11-27
`spikes/autopilot/refalign.py REF REF_TRUTH TEST [--truth T]`: chroma (80-2000 Hz) + log-mel normalised per file, every
0.1 s; online time warping (reference may stay or advance 1-2 frames per frame); a slide changes when the reference position
passes one of its marks. Also a full offline warping as a baseline. numpy + ffmpeg only; ~1 s per song.
References = the marked recordings (171, 127 room; 204, 371 vocals bus). Tests = `samples/autopilot/copies/` (other Sundays).
- Same performance, different cut (171/127 rec1003; offset by cross-correlation, so exact truth): online **+0.2-0.3 s** on
  every change. The offline baseline slipped 9 s on one change, so it is not a stand-in for marks.
- Other performances, online vs offline baseline (not truth), all changes within ~3 s: 171 12/19, 204 6/11, 127 0/9 (first
  4 changes usually agree, the last one +13-25 s), 371 0/5.
- Clear structure failures: 171 rec337/rec523 (~300 s, song sung twice; reference once): nonsense. A reference only covers
  the structure it was sung in.
- 371's reference is a bad one: on the backing-vocal bus slide 1 lasts 129 s, little sung (likely the soloist's verse,
  not on those tracks), while room recordings of 371 are ~145 s in all.
- Next: true marks on a few tests to tell which of online/offline is right where they disagree.
- **With the user's marks on 5 tests** (online delta per change; `--anywhere` = start/end free in the reference):

| Test | refalign default | refalign `--anywhere` | Vosk follower |
|---|---|---|---|
| 127 rec368 | −2.9 … −5.7 s, 5/5 | same | 0/5 (hears ~20 fragments) |
| 127 rec263 (rcy) | +12.7, +60.7, +25.7, −2.5, −4.1 | −4.2, −29.3, −88.5, −2.5, −4.1 | 0/5 |
| 171 rec516 | +56.0, +24.0 | **+12.0, +1.1** | 0/2 |
| 204 rec521 (cut starts on slide 2) | +25.6 … +86.7 | −0.5 then −14 … −116 (latched onto the 2nd pass) | 0/5 |
| 371 rec304 (room) | constant **+70 s** (vocals-bus reference has ~70 s more before slide 2; tracking itself locked) | −16 … +3.9, 2 missed | 1/9 |

- Vosk is effectively deaf on these older room recordings (15-20 short, mostly wrong finals per song).
- Reference following works when the performance has the reference's structure (127 rec368, the same-performance cuts)
  and fails on any structure change: extra lead-in, a cut start, a song sung twice vs once. A monotonic warp can't
  jump; the next step would be warping per slide section with jumps between sections (like the Vosk follower's `Jump`).

## T13. Per-section reference following (`refalign.py --sections --song FILE`), 2026-11-27
The reference's marks cut it into slide sections (204's reference: 1 2 3 1 2 3). Online warping as in T12, plus: any frame may
jump to the start of any section, for `P_END` from a section's last frame or `P_ANY` from elsewhere; free start. Slide on
air = slide of the section holding the best path, after it leads for `HOLD` frames. Slides with identical text
(127: 2=5, 3=6; 371: 2=4=6=8) count as one, in the follower and in scoring (moving between them changes nothing on screen).
Sweep (P_END 3-200, P_ANY 9-2000, HOLD 1-3 s): penalties up to ~100 help, then flat. Chosen: P_END 100, P_ANY 300, HOLD 20 (2 s).

| Test (user's marks) | Sections follower | T12 plain warping | Vosk |
|---|---|---|---|
| 127 rec263 (rcy) | 5/5, 1 wrong, mean 5.4 s (worst +15.7) | worst +60.7 s | 0/5 |
| 127 rec368 | **5/5, 0 wrong, mean 1.5 s** | 5/5, −3 … −6 s | 0/5 |
| 171 rec516 | 2/2, 0 wrong, +13.9 / +3.0 s | +56 / +24 s | 0/2 |
| 204 rec521 (cut starts on slide 2) | 4/5 (missed the change at 0.8 s), 2 wrong, mean 6.4 s | +26 … +87 s | 0/5 |
| 371 rec304 (vocals-bus reference) | 7/9, 2 wrong, mean 3.2 s (missed the final repeat of slides 1-2) | constant +70 s | 1/9 |
| 171 / 127 rec1003 (same performance) | 2/2 and 5/5, 0 wrong, +2.1 s (= HOLD) | +0.2 s | |

Totals: 30/33 changes, 5 wrong moves, mean ~3.8 s. Caveat: parameters were tuned on these same 7 recordings; needs
marks on fresh copies to confirm. The 2 s hold is a fixed delay on every change.
- **Held-out check** (4 fresh copies marked after tuning: 127 rec624, 171 rec379, 204 rec325, 371 rec640): 19/19 changes,
  mean ~2 s. Wrong moves were mostly the first seconds (it began on whatever slide the first frame matched best).
  Now it starts on slide 1, as the operator puts the song on air. All 11 marked tests (including the two rec1003
  copies of the reference performance): **50/52 changes, 9 wrong moves** (several are a 2 s visit to another slide and
  back), mean ~3 s; misses = the final repeat of slides 1-2 in 371 rec304, which the vocals-bus reference doesn't contain.
  With "start on slide 1", 204 rec521 is 5/5 (the 4/5 in the table above is from before it).
- **Superseded by T14:** these numbers normalise the test audio with its whole file (not possible live), score with a
  −20/+40 s window, and mix tuned, held-out and same-performance tests.

## T14. Honest rescore of T13, 2026-11-27
Three changes to `refalign.py`, then `research/ref-board.sh` and `research/vosk-board.sh` rerun:
1. One scoring rule for both followers: `score_moves` now does what `score` in `src/main.rs` does (first move to the
   slide after the previous true change and before the next one; other moves wrong). Alone, it changed nothing: still
   50/52, 9 wrong.
2. Live normalisation: the test's log-mel is normalised with running mean/std of the frames so far (`features(live=True)`);
   the reference keeps its whole file. `--whole-file` restores the old setting.
3. Tests reported in three groups, and "within 5 s" counted, since the rule above accepts a move 40 s early.

Live per test (`made, wrong | delta per change`):

| Test | Live | Vosk deltas |
|---|---|---|
| 127 rec1003 (same) | 5/5, 2 wrong, +2.1 ×5 | |
| 171 rec1003 (same) | 2/2, 0 wrong, +2.1 ×2 | |
| 127 rec263 | 5/5, 1 wrong: +1.9 +10.6 +11.4 −0.6 −2.2 | 0/5 |
| 127 rec368 | 5/5, 5 wrong: +1.4 −1.6 +1.0 −1.0 −3.8 | 0/5 |
| 171 rec516 | 2/2, 0 wrong: +6.5 +3.0 | 0/2 |
| 204 rec521 | 5/5, 0 wrong: +1.6 +1.5 +13.8 +4.5 +2.8 | 0/5 |
| 371 rec304 | 5/9, 4 wrong: +1.2 +14.9 +1.5 miss +12.0 miss miss miss +22.9 | 1/9, 2 wrong |
| 127 rec624 † | 5/5, 2 wrong: −21.8 −2.1 +13.9 −1.1 −2.7 | +2.9 −2.7 miss +8.8 −13.6 |
| 171 rec379 † | 2/2, 2 wrong: −39.8 +4.1 | +17.5 +14.9 |
| 204 rec325 † | 5/5, 2 wrong: −23.0 −28.5 +20.7 −0.0 +2.6 | −4.0 −3.5 +8.6 +2.1 −3.1 |
| 371 rec640 † | 7/7, 0 wrong: +2.6 +1.3 +2.9 +1.7 +1.9 +1.7 +2.6 | +17.2 +7.5 −1.3 −1.3 −1.7 −1.1 −1.2 |

† held out, but "start on slide 1" was added after seeing them.

| Group | Live | Whole-file | Vosk |
|---|---|---|---|
| Tuned (5 tests, 26 changes) | 22 made, 15 within 5 s, 10 wrong | 24, 19, 5 wrong | 1, 1, 2 wrong |
| Held out (4 tests, 19 changes) | 19 made, 13 within 5 s, 6 wrong | 19, 19, 4 wrong | 18, 10, 0 wrong |

Also tried, not kept: seeding the running statistics with the reference's, worth `w` frames (env `PRIOR`, all 11 tests):
w=0 48/52 made, 18 wrong; w=50 44/52, 12 wrong; w=300 38/52, 11 wrong; w=1000 33/52, 5 wrong. No weight helps
consistently, and choosing one here would be tuning on the test set again.

## Setup, desktop (2026-12-08): 12 threads, 15 GB RAM, AMD RX 5700 XT (8 GB, Vulkan/RADV, no CUDA)

| Piece | Where | How |
|---|---|---|
| faster-whisper venv | `~/.local/share/autopilot-whisper/` | as in the laptop setup above; models `large-v3-turbo`, `medium` in the Hugging Face cache |
| whisper.cpp with Vulkan | `~/.local/share/whispercpp/src/build/bin/whisper-cli`, model `~/.local/share/whispercpp/ggml-large-v3-turbo-q5_0.bin` (574 MB, Hugging Face `ggerganov/whisper.cpp`) | `cmake -B build -DGGML_VULKAN=1 -DCMAKE_PREFIX_PATH=...`; the SPIRV-Headers package was missing, so it was built into `whispercpp/prefix` (no root needed; on Arch `spirv-headers` does the same) |
| sherpa-onnx venv | `~/.local/share/sherpa/` (`venv/`, models next to it) | `uv pip install sherpa-onnx`; models from the sherpa-onnx `asr-models` GitHub release: `sherpa-onnx-nemotron-3.5-asr-streaming-0.6b-560ms-int8-2026-06-11`, `sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8` (about 650 MB each) |
| Scripts | `spikes/autopilot/` | `whisper-words.py` (`--engine fw|cpp`, `--ideal`, `--step`), `sherpa-words.py` (`--engine nemotron|parakeet`), `research/whisper-board.sh` (faster-whisper only), `research/gpu-sample.sh` (GPU busy/VRAM/power from sysfs while a command runs) |

All three engines write the same words file (`SECONDS<TAB>words`, SECONDS = audio time + measured compute, with backlog) and are
scored by the spike with `--words FILE --predict --truth T`, which skips Vosk and feeds the lines to `follower.finalize`.
Information only flows forward (each pass sees audio up to its clock) and compute time delays the words, but it is a replay of a
file, not a live run: whisper-cli reloads the model on every call (about 0.57 s, subtracted from the cost), and nothing else
competes for the CPU/GPU.

## T15. Whisper large-v3-turbo as the ears, 2026-12-08
`whisper-words.py REC.wav --engine cpp > REC.words` (whisper.cpp, Vulkan GPU, q5_0, 8 s window, one pass per second at most,
Italian forced, no prompt, `-ml 1` with sub-word tokens merged on the leading space), then the spike with `--words`.
Without the merge the words came out as fragments ("ir à") and 171 scored 0/2.

| Test (user's marks) | Whisper turbo, GPU | Vosk (T14) |
|---|---|---|
| 171 rec1003 | 2/2, 2 wrong: +7.6 s, then slide 3 24 s early | 2/2, 0 wrong |
| 127 rec368 | **5/5, 0 wrong**: −4.3 −2.4 −5.4 −3.8 −2.3 s (all early: `--predict`/end-of-slide rules) | 0/5 |
| 371 rec304 | 8/9, 4 wrong: +7.8 +1.3 −0.1 −0.5, then slides 6 and 7 about 17 s early, 8 missed, last two +10 to +12 s | 1/9, 2 wrong |

Slides 2, 4, 6, 8 of 371 have identical text, which probably explains the early moves at 6 and 7 (not checked in `follow.rs`).
- Speed on the GPU: compute median 0.45-0.47 s per 8 s window (90th pct 0.48 s, max 1.46 s). The same model on the CPU:
  faster-whisper int8 8 threads 6.2 s per window (median, 171, ideal run); whisper.cpp CPU 11.8 s for one window.
- GPU while running 127 (238 s of audio, sampled every 0.5 s): busy avg 54% (above 5% in 64% of samples), peak 99%; VRAM peak 1438 MB
  of 8176 (idle desktop 524 MB, so the model is about 0.9 GB); card power avg 120 W, peak 237 W. Includes the per-call model reload.
- First faster-whisper "ideal" run (zero compute time) on 171: 2/2, 2 wrong, so the early jump on 171 is the follower, not latency.

## T16. CPU-only engines, sherpa-onnx, 2026-12-08
`sherpa-words.py REC.wav --engine nemotron|parakeet`, 8 threads, int8.
- **Nemotron 3.5 multilingual streaming** (560 ms chunks): true streaming in 100 ms chunks, `set_option("language", "it")`.
  The option works: same clip gives Italian spelling with `it`, Spanish spelling with `auto` and `es`, nothing with `en`.
- **Parakeet TDT 0.6B v3**: offline model, so the Whisper window scheme (8 s, one pass per second). The sherpa API has no language
  option; its output on a test line leaned to Spanish spelling.

| Test | Nemotron 3.5 | Parakeet v3 |
|---|---|---|
| 171 rec1003 | **2/2, 0 wrong**, +1.9 +1.6 s | 2/2, 2 wrong (slide 2 at −36.9 s) |
| 127 rec368 | 2/5, 0 wrong (−4.2, −8.3, rest missed) | 2/5, 0 wrong (−3.8, −11.3, rest missed) |
| 371 rec304 | 3/9, 0 wrong (+12.3, −0.7, +16.9) | 1/9, 3 wrong (+5.0) |

| Cost (whole recording, wall time includes the replay) | Nemotron 3.5 | Parakeet v3 |
|---|---|---|
| Wall time per audio time | about 0.2x (5x real time) | about 0.5x (2x real time) |
| CPU, average cores | 1.8-2.0 | 4.4-4.6 |
| Compute | 0.10-0.16 s per 100 ms chunk that triggers a decode | 0.51-0.52 s per 8 s window (max 1.5 s once) |
| Peak RSS | about 1.0 GB | about 1.2 GB |

Both keep up with real time on this CPU. Nemotron never made a wrong move but hears little of the middle of a song.

## T17. Hotwords on Nemotron (not scored), 2026-12-08
sherpa-onnx `hotwords_file` with the song's distinctive words, `modeling_unit="bpe"`, `bpe_vocab=tokens.txt` (the real sentencepiece
model was not available), on one 8 s clip. The config is accepted. `modified_beam_search` without hotwords returned nothing;
with hotwords at score 2 the text equalled greedy decoding; at score 6 it wrote song words in loops. No gain, so no board run.
Not tried: scores between 2 and 6, the model's real tokenizer, hotwords on Parakeet.

## Not tested yet (added 2026-12-08)
- Whisper medium, and faster-whisper with the honest (non-ideal) latency on the full set; 171 rec379 and the other marked copies for the GPU and sherpa engines.
- Moonshine (no official Italian; only a community fine-tune of the small streaming model), Nemotron on CUDA (needs an NVIDIA card).
- A live microphone run with Whisper, a persistent model instead of a process per window, the church PC's GPU.
- Fuzzy-matching heard words to the nearest song word before the follower sees them.

## T18. GPU Whisper and Nemotron on every marked copy, 2026-12-08
`research/engine-board.sh cpp|nemotron` (desktop; same engines and `--predict` follower as T15/T16). Deltas in seconds.

| Test | Whisper turbo, GPU | Nemotron 3.5, CPU |
|---|---|---|
| 127 rec1003 | 5/5, 2 wrong: -1.52 +2.38 -4.02 -11.92 +3.28 | 2/5, 1 wrong: -1.92 -4.52 miss miss miss |
| 127 rec263 | 5/5, 2 wrong: +11.30 -6.90 -1.60 -16.60 -6.10 | 4/5, 0 wrong: miss +18.40 +2.50 -3.40 -2.10 |
| 127 rec368 | 5/5, 0 wrong: -4.30 -2.40 -5.40 -3.80 -2.30 | 2/5, 0 wrong: -4.20 -8.30 miss miss miss |
| 127 rec624 | 5/5, 4 wrong: -4.20 -1.90 -3.70 -21.80 -2.10 | 4/5, 1 wrong: -4.50 miss +22.40 -0.70 +28.30 |
| 171 rec1003 | 2/2, 2 wrong: +7.59 -23.71 | 2/2, 0 wrong: +1.89 +1.59 |
| 171 rec379 | 2/2, 4 wrong: -66.20 -25.10 | 2/2, 0 wrong: -1.50 -0.70 |
| 171 rec516 | 2/2, 2 wrong: -33.90 +0.50 | 0/2, 0 wrong: miss miss |
| 204 rec325 | 5/5, 2 wrong: -3.60 -19.90 +10.00 -2.80 -19.50 | 2/5, 0 wrong: -6.20 miss miss miss -0.10 |
| 204 rec521 | 4/5, 0 wrong: miss +15.40 +13.00 -3.60 -18.40 | 3/5, 0 wrong: +9.60 -3.50 miss +23.10 miss |
| 371 rec304 | 8/9, 4 wrong: +7.80 +1.30 -0.10 -0.50 -17.10 -16.40 miss +10.40 +11.80 | 3/9, 0 wrong: miss +12.30 -0.70 +16.90 miss miss miss miss miss |
| 371 rec640 | 6/7, 2 wrong: miss +9.00 -0.50 -10.80 -1.10 -11.00 +0.30 | 6/7, 0 wrong: miss +11.90 +0.70 +1.30 -1.10 -0.50 +2.00 |

| 11 copies, 52 changes | made | within 5 s | wrong |
|---|---|---|---|
| Whisper turbo, GPU | 49 | 23 | 24 |
| Nemotron 3.5, CPU | 30 | 20 | 2 |
| Reference following, live (T14) | 48 | 35 | 18 |

Held out only (127 rec624, 171 rec379, 204 rec325, 371 rec640; 19 changes): Whisper 18 made, 9 within 5 s, 12 wrong;
Nemotron 14, 10, 1; reference following 19, 13, 6; Vosk 18, 10, 0.
Whisper compute stayed at 0.44-0.46 s median per window (max 1.46 s).

## T19. Follower tuned for Whisper (`--bursts --predict`), 2026-12-08
`research/sweep.py` (greedy, one parameter at a time) on T18's cached GPU words, tuned on 7 copies, checked on the 4 held-out ones.
Chosen (`Params::bursts`): window 14 (was 6), lookahead 4 (6), end_remaining 0 (1), jump_share 0.3 (0.5), jump_min 4 (3),
and a slide stays 6 s before it can be left. Requiring a jump twice in a row did not help (removed).
The end-of-slide hold stays one word's pace (`Params::default().end_remaining`); using 0 lost 2 changes within 5 s.

| Group (made, within 5 s, wrong) | Before (T18) | `--bursts` |
|---|---|---|
| Tuned, 7 copies, 33 changes | 31, 14, 12 | 31, 22, 4 |
| Held out, 4 copies, 19 changes | 18, 9, 12 | 18, 11, 4 |

Still bad: 171 rec379 and rec516 move to slide 2 35-45 s early (and come back). The default (Vosk, Nemotron) follower is unchanged.

## T20. Probabilistic follower (`--belief`, `src/belief.rs`), 2026-12-08
Belief over every content word (x2 slides twice); drift at `rate` words/s only while matched words keep arriving (`idle` 12 s); matched
words multiply the positions by 1 + gain × distinctiveness at the time they were sung (late words re-run the filter from then);
switch at 0.5, back within 4 s at 0.8, nothing before 3 matched words in 8 s. Params in `belief::Params`, override with `BELIEF="rate=0.6,..."`.
Run: `spikes/autopilot/research/belief-board.sh [rules|belief]` (`ENGINE=nemotron` for the other words files). Within 5 s counts early moves too (T19's 33 does not), so compare only inside this table.

| 11 copies, GPU Whisper words | Made | Within 5 s | Wrong moves | Wrong-slide share |
|---|---|---|---|---|
| Rules `--bursts` | 49/52 | 40 | 8 | 18.1% |
| Belief, first guess (rate 2.0, lat 2) | 37 | 15 | 31 | 34.3% |
| Belief, rate 0.6, lat 1, jump 0.5 (now default) | 52/52 | 48 | 0 | 9.9% |

- **The drift rate was the whole story**: singing is ~0.6 content words/s, not 2. Too fast and the belief runs ahead of the singers.
- The words files are old (no sung times), so each word's time is estimated as arrival − 1 s − 0.4 s per word before the last. Real
  times (`whisper-words.py` now writes them as a third column) are untested: regenerate the words files and compare.
- Tuned on all 11 copies, including the 4 held out for the rules, so this is **not a clean test**. Needs the new marked recordings.
- Nemotron words: belief 33/52, share 31.4%; rules (`--bursts` flags, not its default) 16/52, 48.8%.
- Slowest update 9 ms (limit 10) on a 5-slide song; replay on late words is the cost.
- Not built: R8 (operator changes), R9 anticipation beyond `lead`, song-pace estimate.
- Watch a run: `spikes/autopilot/research/viz.sh`, open http://localhost:8765 and pick any marked copy, engine, melody and `BELIEF` settings in the page (the pick is kept in the URL). It runs the follower with `--trace` (traces contain lyrics, keep them out of git).

### T20 follow-ups, 2026-12-08
- **Near-identical slides** (`similar` 0.95, `next` 3): no effect on the 11 copies (no near-duplicates in them; the repeated chorus of 371 is exact and was already picked right).
- **371_rec304_2142 is late (2.5-10 s on every change) because the ears hear nothing sensible for ~10 s after each verse** ("Grazie a tutti" for the chorus). `lead` 2-6 helps it (25.7 → 20%) but costs the set (share 9.9 → 15-18%, wrong moves 2).
- **`end_boost`** (belief on a slide's last word leaves faster): 16-20 wrong moves at 2-8x. Left at 1 (off). Idea not tried: boost only after the last 2-3 words were heard in order.
- **Pace estimate** (`pace`, now default): each matched word gets its most likely position; the median slope over marks 4-20 s apart in the last 40 s (≥ 8 slopes) replaces the fixed `rate`, kept in 0.3-1.0 words/s.
  11 copies: within 5 s 48 → 52 (all), share 9.9 → 8.4%, wrong moves 0 → 2 (both on 127_rec368_1134). Worse on 127_rec1003 (4.9 → 12.0%) and 204_rec325 (3.6 → 4.5%); better on 8 others. Same caveat: tuned on these copies.

## T21. Melody as a second ear for the belief follower (`--melody`), 2026-12-08
`refalign.py --sections --dump FILE` writes, every 0.1 s (causal, live normalisation), the slide of the melody's best path,
how far through its section, and a probability per slide (softmax of path costs, `TEMP` 20). `belief.rs` uses it two ways
(`BELIEF=`): `mel=W` multiplies every position by (p_melody(slide) + 0.01)^W each tick; `melpace=1` drifts at the melody's
speed through its slide after 3 s with no matched word. Run: `MELODY=1 [ENGINE=nemotron] BELIEF=... research/belief-board.sh`.

*(Within-5-s column corrected 2026-12-08 after the board's string-comparison bug, see T22; made, wrong and share were right.)*

| 11 copies (made, within 5 s, wrong, share) | GPU Whisper | Nemotron 3.5 |
|---|---|---|
| Belief alone | 52, 39, 2, 8.4% | 33, 19, 1, 26.6% |
| `mel=0.005,lead=1` | 51, 42, 0, 7.5% | 44, 23, 0, 22.2% |
| `mel=0.01,melpace=1` | 50, 41, 0, 7.8% | **47, 27, 0, 16.9%** |
| `mel=0.01,melpace=1,lead=1` | 49, 42, 2, 7.4% | 47, 27, 0, 16.8% |

- The evidence is applied 10 times a second and melody frames are strongly correlated, so it must be very weak: 0.05 already hurts.
- On Whisper words there is almost nothing left to win (2 wrong moves → 0). On Nemotron words melody fills the deaf stretches:
  19 → 27 changes within 5 s, 33 → 47 made, share 26.6 → 16.9%. Both together beat either alone on Nemotron.
- Same caveat as T13-T20: reference penalties and belief parameters were tuned on these copies. Needs freshly marked copies.

## T22. Anticipation: phrase cue vs `lead`, 2026-12-08
**Correction first:** `belief-board.sh` compared the delta as a string (`"+2.50" < 0` is true in awk), so every late move counted
as "within 5 s". Fixed (`d+=0`). The real T20 figure on GPU Whisper is **39/52** within 5 s, not 52; the T20/T21 "within 5 s"
columns are too high by the same bug (made, wrong and share are unaffected).

The belief follower is late: median +2.8 s after the marks (p90 +6.4) on GPU Whisper. Your marks come before the next slide is sung.
Tried a **phrase cue** (`BELIEF=cue=F`, `belief.rs` `cue_move`): once ≥ `thr` of the belief is past `F` of the shown slide's last line
(and ≤ 1-`thr` before it), show where the slide goes next (next slide, or wherever the drift's `jump` and the outside belief point);
the old slide's tail then counts as the new one, so it doesn't bounce back.
Tuned on the 11 old copies, checked on the 8 copies marked 2026-12-08 (Nemotron words only, no GPU words yet; first look at them, no tuning on them).

| (made, within 5 s, within 2 s, wrong, share, median delay) | |
|---|---|
| **11 old, GPU Whisper** | |
| Belief | 52/52, 39, 17, 2, 8.4%, +2.8 s |
| `lead=1` / `2` / `3` | 51, 41, 18, 2, 8.3% / 51, 41, 17, 2, 8.9% / 51, 41, 14, 4, 9.5%, −0.9 s |
| `cue=0` / `0.25` / `0.5` / `0.75` | 52, 29, 4, **13**, 16.0% / 52, 39, 14, 11, 11.8% / 52, 40, 21, 5, 9.8% / = belief |
| `lead=1,cue=0.5` | = `lead=1` |
| `mel=0.005` | 52, 42, 18, 0, 7.8%, +2.6 s |
| `mel=0.005,cue=0.5` | 52, 42, 20, **12**, 9.6% |
| `mel=0.005,lead=1` | 51, 42, **24**, 0, **7.5%**, +2.0 s |
| **8 fresh, Nemotron** | |
| Belief | 25/37, 15, 9, 0, 30.8%, +2.3 s |
| `cue=0.5` | = belief |
| `mel=0.01,melpace=1` | 31/37, 25, 9, 0, 21.7%, +3.0 s |
| `mel=0.01,melpace=1,lead=1` | 31, 25, 11, 0, **21.2%**, +2.2 s |
| `mel=0.01,melpace=1,cue=0.5` | 31, 24, 8, 2, 22.5% |

- **The phrase cue does not pay.** By the time the last line's words reach the follower (Whisper windows, ~2 s late) the line is
  nearly over, so the cue fires barely earlier than the belief already would. Fired earlier (`cue` ≤ 0.25) it moves on wrong slides:
  last lines shared with other slides (refrains) put belief in the "tail" of the wrong one. Left in the code, off (`cue=-1`).
- `lead=1` (drift 1 s ahead) is the cheap, safe part of anticipation: about −0.7 s median, a few more changes within 2 s, no
  extra wrong moves with melody. `lead` ≥ 2 starts to cost (T20 follow-ups said the same).
- Melody is still the big win on the fresh copies (share 30.8 → 21.7%, made 25 → 31): it confirms T21 on unseen data.
- Not tried: a cue from the melody (refalign's `frac` through the section is on time, the words are not); GPU words for the fresh copies.

### T21 held out: 8 freshly marked copies (127 rec476, rec274; 171 rec1004, rec621; 204 rec482, rec637; 371 rec293, rec542), 37 changes
Marked by the user after T21's tuning, nothing tuned on them. Scored with the fixed board (GPU Whisper words generated for them too). `ONLY='rec(476_170|...)$' research/belief-board.sh`.

| (made, within 5 s, wrong, share) | GPU Whisper | Nemotron 3.5 |
|---|---|---|
| Belief alone | 37, 32, 2, 8.6% | 25, 15, 0, 30.8% |
| `mel=0.01` | 37, 35, 2, 6.9% | 28, 18, 0, 23.9% |
| `melpace=1` | 37, 34, 0, 8.2% | 27, 15, 2, 27.9% |
| `mel=0.01,melpace=1` | 37, 35, 0, 6.2% | **31, 25, 0, 21.7%** |
| `lead=1` | 37, 33, 0, 7.4% | 25, 15, 0, 29.8% |
| `mel=0.005,lead=1` (T22's pick) | 37, 35, 0, 6.1% | 28, 17, 0, 25.0% |
| `mel=0.01,melpace=1,lead=1` | **37, 36, 0, 5.6%** | 31, 25, 0, 21.2% |
| Melody alone (`refalign --sections`) | 37 made, 9 wrong moves, two copies 20 s off | |

- The T21 result holds on unseen copies: Whisper + melody 35/37 within 5 s, 0 wrong. The two late changes are both on 127 rec274
  (older, quiet WAV). Melody alone makes 9 wrong moves; words alone 2; together 0.
- Nemotron 204 rec637 stays 0/5 even with melody (melody alone gets 5/5): the belief never starts, because its start rule waits
  for 3 matched words in 8 s and Nemotron hears too few. Letting a confident melody start it is the obvious next change.

## T23. Melody cue: change slide when the melody does (`melcue`), 2026-12-08
Seen in the replay (371 rec542): the melody switches slide within about 1 s of the marks, but the follower waited 2-5 s for the words.
`BELIEF=melcue=F`: when the melody has moved from the shown slide to the next one (by text) and stayed there `melhold` 0.5 s, move
if the belief holds at least F on the last `meltail` 40% of the shown slide plus the next slide; only within `melfresh` 3 s of
the melody's move. The board now also prints changes within 2 s and the median delay (positive = late).

| (made, within 5 s, within 2 s, wrong, share, median delay) | GPU Whisper | Nemotron 3.5 |
|---|---|---|
| Old 11 copies, `mel=0.01,melpace=1` | 50, 41, 18, 0, 7.8%, +2.5 s | 47, 27, 15, 0, 16.9%, +3.1 s |
| Old 11, + `melcue=0.5` | 50, 42, 26, 0, 6.8%, +0.8 s | 47, 30, 22, 0, 15.3%, +0.8 s |
| New 8 copies, `mel=0.01,melpace=1` | 37, 35, 19, 0, 6.2%, +2.0 s | 31, 25, 9, 0, 21.7%, +3.0 s |
| New 8, + `melcue=0.5` | **37, 37, 32, 0, 3.3%, +0.3 s** | 31, 26, 19, 0, 19.1%, +0.3 s |

- `melcue=0.3` is as good on Whisper but costs 2-4 wrong moves elsewhere; 0.7 gives back most of the gain.
- Without the freshness rule the cue fired 9-12 s after the melody had wandered onto the next slide (171 rec621: 1% → 22% wrong
  slide; 204 rec482: 4% → 17%). The rule was added after seeing that on the new copies, so they are **no longer a clean
  held-out set** for the cue: the next marked copies are.
- Unit test: `melody_cue_needs_a_fresh_move_from_the_shown_slide`.

## T24. Repeated edge words, leftover last line, melody start, 2026-12-08
Found in the replay page (`research/viz.sh`, which now lists every marked copy):
- **Whisper repeats a held word once per pass.** It stretches a window's last word to the window's end, so "guida" ended at 18.00,
  19.00, 20.00 … and each pass sent it as new (204 rec637: 60 of 196 lines). The belief zig-zagged between the slide's end and the
  next slide. `whisper-words.py` now drops a word that repeats the previous pass's edge word; all `cpp.words` regenerated
  (old files kept as `*.cpp.words.old`).
- **Late last line pulled the follower back** (204 rec637, new words: 3 → 2 → 3 at 57 s): Whisper stamps the line at its window's
  edge, after the move. After any move to the next slide, belief on the old slide's last line now counts as the slide on air
  (the phrase cue's `cued` rule, for every forward move).
- **Melody can start the follower**: besides 3 matched words in 8 s, the follower starts when the belief (≥ `thr`) and the melody
  agree on a slide other than the one on air. Nemotron on 204 rec637: 0/5 → 5/5, 0 wrong, share 72.6% → 11.2%.

| Nemotron, `mel=0.01,melpace=1,melcue=0.5` (made, within 5 s, within 2 s, wrong, share, median delay) | Before (T23) | Now |
|---|---|---|
| Old 11 copies | 47, 30, 22, 0, 15.3%, +0.8 s | 48, 30, 22, 0, 15.1%, +0.8 s |
| New 8 copies | 31, 26, 19, 0, 19.1%, +0.3 s | **36, 30, 24, 0, 10.7%, +0.3 s** |

Still open: 204 rec637's return to slide 1 at 94 s is late (+5.5 s Whisper, +18.9 s Nemotron) because the melody stays on slide 3
with 85%. GPU Whisper scores wait for the regenerated words.

## T25. Live pipeline (`research/live.sh`), 2026-12-08
`live.sh SONG [AUDIO]`: ffmpeg records 16 kHz mono s16le to a growing file (microphone, `MIC=` pulse source; or AUDIO fed at
real speed with `-re`), and three processes follow it as it grows, each taking its clock from the file's length:
`whisper-words.py --live` (GPU Whisper, words file), `refalign.py --live` (melody frames, flushed per frame; needs a marked
reference, else words only) and `autopilot-spike --belief --live RAW` (tails both files, prints the slide changes).
Default `BELIEF=mel=0.01,melpace=1,melcue=0.5`. Runs are kept in `samples/autopilot/live/DATE-SONG/` (audio, words, mel, trace).
- ffmpeg writes a file in 256 KB blocks (8 s of audio): `-flush_packets 1` is needed for a live clock.
- Live melody frames are identical to the offline dump (127 rec274, 1891 frames).
- 204 rec637 fed at real speed (GPU shared with a Whisper regeneration): 5/5, 0 wrong, share 4.6% (offline replay 4.5%);
  words reach the follower 1.0 s after they are sung (median; p90 1.2 s, max 1.7 s), model reload included; slowest update 0.1 ms.
- In the replay page (`research/viz.sh`), tick **live** and press Load: the picked copy goes through `live.sh` as if it were
  the microphone, the page plays it from the same click and draws each decision as it arrives (frames every 0.5 s, on time).
  Closing the page or picking another copy stops the run (within a few seconds); the run folder keeps everything.
- Checked from outside (2026-12-08, 127 rec1003 at real speed, 229 s): a watcher logged how much audio was recorded when each
  line appeared on disk. Words: written at most 0.06 s after their READY stamp (the stamp is honest); words reach the follower
  1.3 s after sung (mean, max 3.7 s). Melody frames: 0.1 s behind the recording (max 0.18 s after the first 5 s; 1.3 s at start,
  loading the reference). No line ever appeared ahead of the recording, and the follower only reads what is on disk: no lookahead.
  5/5, 0 wrong, share 1.5%. `pulse default` grows at 32000 B/s with `-flush_packets 1`. The run's teardown kills Whisper before
  it prints its summary (whisper.log empty). The follower needs `VOSK_LIB_DIR` to rebuild (`cargo build --release --features mic`).
- Not yet: a microphone run in the room; `whisper-server` (persistent model, saves ~0.6 s a pass).

### T24 rescore: Whisper words without the repeated edge words, 2026-12-08
All 19 `cpp.words` regenerated with the fix (old ones kept as `*.cpp.words.old`). Follower `mel=0.01,melpace=1,melcue=0.5`:

| (made, within 5 s, within 2 s, wrong, share) | Old words (repeats) | New words |
|---|---|---|
| Old 11 copies | 50, 43, 26, 0, 6.7% | 50, 39, 26, 0, 7.2% |
| New 8 copies | 37, 37, 32, 0, 3.3% | 37, 36, 28, 0, 3.7% |
| Old 11, words only | 52, 39, 17, 2, 8.4% | 51, 37, 19, 2, 9.4% |
| New 8, words only | 37, 32, 15, 0, 8.4% | 37, 31, 21, 0, 7.4% |

- The repeats were accidental evidence: a held word re-sent every second kept the belief where the singers were. Most of the
  loss is 371 rec304 (7 → 4 within 5 s), where Whisper hears almost nothing after each verse; the 204 copies lose 1-2% share.
- Raising `gain` to make up for it (old 11 copies, new words): 12 → 42 within 5 s but 2 wrong moves, 16-24 → 4 wrong. Not kept.
- Kept the fix: the repeats also caused the zig-zag and the 3-2-3 flicker, and their effect depends on how long a word is held.
