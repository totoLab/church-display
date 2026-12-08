#!/usr/bin/env python3
"""Background check for the autopilot: Whisper says *which slide* is being sung, a few seconds late.

Simulates the live setup honestly: one worker, which, whenever it is free, transcribes the latest WINDOW
seconds of audio. Its answer only counts from when that work would have finished (audio time + measured
compute time), so a slow PC gives late hints, as it would live.

Output, one line per accepted result: `SECONDS<TAB>words` (SECONDS = when the result is available).
Feed it to the spike with `--hints FILE`.

usage: whisper-hints.py SONG.txt AUDIO.wav > hints.txt   [--model tiny] [--window 8] [--no-prompt]
Needs faster-whisper (see README: separate venv). Spike tool: prints real lyrics, keep its output out of git.
"""
import argparse, re, sys, time, wave

import numpy as np
from faster_whisper import WhisperModel

ap = argparse.ArgumentParser()
ap.add_argument("song"); ap.add_argument("audio")
ap.add_argument("--model", default="tiny")
ap.add_argument("--window", type=float, default=8.0)
ap.add_argument("--threads", type=int, default=4)
ap.add_argument("--no-prompt", action="store_true", help="don't bias Whisper with the lyrics")
a = ap.parse_args()

lyrics = " ".join(l for l in open(a.song, encoding="utf-8").read().splitlines() if not l.startswith("#"))
prompt = None if a.no_prompt else " ".join(lyrics.split())[:600]
with wave.open(a.audio) as f:
    assert f.getframerate() == 16000 and f.getnchannels() == 1, "need 16 kHz mono WAV"
    pcm = np.frombuffer(f.readframes(f.getnframes()), dtype=np.int16).astype(np.float32) / 32768
rate, length = 16000, len(pcm) / 16000

model = WhisperModel(a.model, device="cpu", compute_type="int8", cpu_threads=a.threads)


def looks_invented(words, seconds):
    """The lyrics prompt makes Whisper write out lines nobody sang, or loop one."""
    if len(words) > 4 * seconds:  # faster than anyone sings
        return True
    low = [w.lower() for w in words]
    grams = [tuple(low[i:i + 4]) for i in range(len(low) - 3)]
    return len(grams) != len(set(grams))  # the same 4 words twice in one window


clock, costs, kept, dropped = 1.0, [], 0, 0
while clock < length:
    start = max(0.0, clock - a.window)
    c0 = time.monotonic()
    segs, _ = model.transcribe(pcm[int(start * rate):int(clock * rate)], language="it", initial_prompt=prompt,
                               beam_size=1, vad_filter=False, condition_on_previous_text=False)
    words = [w for s in segs for w in re.findall(r"[\w’']+", s.text)]
    cost = time.monotonic() - c0
    costs.append(cost)
    ready = clock + cost
    if words and not looks_invented(words, clock - start):
        print(f"{ready:.2f}\t{' '.join(words)}", flush=True)
        kept += 1
    elif words:
        dropped += 1
    clock = max(ready, clock + 1.0)  # free again: take the newest audio (at most one pass per second)

c = np.array(costs)
print(f"whisper {a.model}: {len(c)} passes, {kept} kept, {dropped} dropped as invented; "
      f"compute median {np.median(c):.2f}s, 90th pct {np.percentile(c, 90):.2f}s, max {c.max():.2f}s", file=sys.stderr)
