#!/usr/bin/env python3
"""Simulated streaming Whisper: every STEP s, transcribe the last WINDOW s, keep the words that end in
the newest STEP. Prompt = the song's lyrics (vocabulary bias). Reports compute time per step (must be
< STEP to keep up live) and how many lyric content words were heard, vs Vosk's log.

usage: whisper-stream.py SONG.txt AUDIO.wav VOSK.log UNTIL_SECONDS MODEL [WINDOW STEP]
"""
import re, sys, time, unicodedata
import numpy as np, wave
from faster_whisper import WhisperModel

song, audio, vosk_log, until, model_name = sys.argv[1:6]
until = float(until)
WINDOW = float(sys.argv[6]) if len(sys.argv) > 6 else 8.0
STEP = float(sys.argv[7]) if len(sys.argv) > 7 else 2.0

STOP = set("che del dal nel per con non una uno gli dei sul nei tra fra noi voi mio tuo suo tua sua mia chi poi sia era dell nella della unk".split())

def fold(t):
    t = unicodedata.normalize("NFD", t.lower())
    t = "".join(c for c in t if unicodedata.category(c) != "Mn")
    return [w for w in re.split(r"[^a-z0-9]+", t) if w]

def content(t):
    return [w for w in fold(t) if len(w) > 2 and w not in STOP]

text = open(song, encoding="utf-8").read()
lyrics = "\n".join(l for l in text.splitlines() if not l.startswith("#"))
vocab = set(content(lyrics))
def lyric(w):  # same tolerance idea as follow::same: exact, or prefix of a shortened form
    return w in vocab or any(len(v) >= 6 and (w.startswith(v) or v.startswith(w)) and abs(len(w) - len(v)) <= 2 for v in vocab)

with wave.open(audio) as f:
    pcm = np.frombuffer(f.readframes(f.getnframes()), dtype=np.int16).astype(np.float32) / 32768
rate = 16000

t0 = time.time()
model = WhisperModel(model_name, device="cpu", compute_type="int8", cpu_threads=4)
print(f"model {model_name} loaded in {time.time() - t0:.1f}s")
prompt = " ".join(lyrics.split())[:600]

heard, costs = [], []
t = STEP
while t <= until:
    start = max(0.0, t - WINDOW)
    chunk = pcm[int(start * rate):int(t * rate)]
    c0 = time.time()
    segs, _ = model.transcribe(chunk, language="it", initial_prompt=prompt, word_timestamps=True,
                               beam_size=1, vad_filter=False, condition_on_previous_text=False)
    words = [(start + w.end, w.word) for s in segs for w in (s.words or [])]
    costs.append(time.time() - c0)
    new = [(e, w) for e, w in words if t - STEP < e <= t]
    hits = [w for e, w in new for x in content(w) if lyric(x)]
    if new:
        print(f"{t:7.1f}s  ({costs[-1]:.2f}s)  {' '.join(w.strip() for _, w in new)}   [{len(hits)} lyric]")
    heard += hits
    t += STEP

# Vosk: lyric content words in final results up to `until`
vosk = []
for line in open(vosk_log, encoding="utf-8"):
    m = re.match(r"\s*([\d.]+)s\s+final\s+(.*)", line)
    if m and float(m[1]) <= until:
        vosk += [x for x in content(m[2]) if lyric(x)]
costs = np.array(costs)
print(f"\nwhisper {model_name}: {len(heard)} lyric words in {until:.0f}s; per {STEP:.0f}s step: median {np.median(costs):.2f}s, max {costs.max():.2f}s "
      f"({'keeps up' if np.percentile(costs, 90) < STEP else 'TOO SLOW'} for live)")
print(f"vosk small + word list: {len(vosk)} lyric words in the same {until:.0f}s")
