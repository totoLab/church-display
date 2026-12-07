#!/usr/bin/env python3
"""Whisper as the autopilot's ears (instead of Vosk). One worker, whenever free, transcribes the latest
WINDOW seconds; only words that end after the previous pass are emitted (no double feed). A result counts
from audio time + measured compute time, so a slow PC gives late words, as it would live. `--ideal` = zero
compute time: the ceiling, are the ears good enough at all?

Output, one line per pass: `SECONDS<TAB>words`. Feed it to the spike with `--words FILE`.
usage: whisper-words.py AUDIO.wav > words.txt   [--model large-v3-turbo] [--window 8] [--threads 8] [--ideal]
Needs faster-whisper (README: separate venv). No lyrics prompt (it makes Whisper write lines nobody sang).
Prints real lyrics: keep the output out of git.
"""
import argparse, re, sys, time, wave

import numpy as np
from faster_whisper import WhisperModel

ap = argparse.ArgumentParser()
ap.add_argument("audio")
ap.add_argument("--model", default="large-v3-turbo")
ap.add_argument("--window", type=float, default=8.0)
ap.add_argument("--threads", type=int, default=8)
ap.add_argument("--step", type=float, default=1.0, help="seconds between passes (at most one per step)")
ap.add_argument("--ideal", action="store_true", help="results available at audio time, compute ignored")
a = ap.parse_args()

with wave.open(a.audio) as f:
    assert f.getframerate() == 16000 and f.getnchannels() == 1, "need 16 kHz mono WAV"
    pcm = np.frombuffer(f.readframes(f.getnframes()), dtype=np.int16).astype(np.float32) / 32768
rate, length = 16000, len(pcm) / 16000
model = WhisperModel(a.model, device="cpu", compute_type="int8", cpu_threads=a.threads)


WORD = r"[\w’']+"


def looks_invented(words, seconds):
    if len(words) > 4 * seconds:
        return True
    low = [w.lower() for w in words]
    grams = [tuple(low[i:i + 4]) for i in range(len(low) - 3)]
    return len(grams) != len(set(grams))


clock, last_end, costs, kept, dropped = 2.0, 0.0, [], 0, 0
while True:
    clock = min(clock, length)
    start = max(0.0, clock - a.window)
    c0 = time.monotonic()
    segs, _ = model.transcribe(pcm[int(start * rate):int(clock * rate)], language="it", word_timestamps=True,
                               beam_size=1, vad_filter=False, condition_on_previous_text=False)
    ws = [(start + w.end, w.word) for s in segs for w in (s.words or [])]
    cost = time.monotonic() - c0
    costs.append(cost)
    ready = clock if a.ideal else clock + cost
    fresh = [w for e, w in ws if e > last_end]
    if ws and looks_invented([w for _, w in ws], clock - start):
        dropped += 1
    elif fresh:
        text = " ".join(re.findall(WORD, " ".join(fresh)))
        print(f"{ready:.2f}\t{text}", flush=True)
        kept += 1
        last_end = max(e for e, _ in ws)
    if clock >= length:
        break
    clock = clock + a.step if a.ideal else max(ready, clock + a.step)

c = np.array(costs)
print(f"whisper {a.model}{' (ideal)' if a.ideal else ''}: {len(c)} passes, {kept} kept, {dropped} dropped as invented; "
      f"compute median {np.median(c):.2f}s, 90th pct {np.percentile(c, 90):.2f}s, max {c.max():.2f}s", file=sys.stderr)
