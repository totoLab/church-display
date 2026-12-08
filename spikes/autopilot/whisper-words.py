#!/usr/bin/env python3
"""Whisper as the autopilot's ears (instead of Vosk). One worker, whenever free, transcribes the latest
WINDOW seconds; only words that end after the previous pass are emitted (no double feed). A result counts
from audio time + measured compute time, so a slow PC gives late words, as it would live. `--ideal` = zero
compute time: the ceiling, are the ears good enough at all?

Output, one line per pass: `READY<TAB>words<TAB>SUNG times, one per word` (audio time each word ended). Feed it to the spike with `--words FILE`.
usage: whisper-words.py AUDIO.wav > words.txt   [--model large-v3-turbo] [--window 8] [--threads 8] [--ideal] [--live]
Needs faster-whisper (README: separate venv). No lyrics prompt (it makes Whisper write lines nobody sang).
Prints real lyrics: keep the output out of git.
"""
import argparse, json, os, re, subprocess, sys, tempfile, time, wave

import numpy as np
from faster_whisper import WhisperModel

ap = argparse.ArgumentParser()
ap.add_argument("audio")
ap.add_argument("--model", default="large-v3-turbo")
ap.add_argument("--window", type=float, default=8.0)
ap.add_argument("--threads", type=int, default=8)
ap.add_argument("--step", type=float, default=1.0, help="seconds between passes (at most one per step)")
ap.add_argument("--engine", choices=["fw", "cpp"], default="fw", help="fw = faster-whisper (CPU), cpp = whisper.cpp (Vulkan GPU)")
ap.add_argument("--cpp-dir", default=os.path.expanduser("~/.local/share/whispercpp"))
ap.add_argument("--cpp-model", default="ggml-large-v3-turbo-q5_0.bin")
ap.add_argument("--ideal", action="store_true", help="results available at audio time, compute ignored")
ap.add_argument("--live", action="store_true", help="AUDIO is a recording still growing (16 kHz mono s16le, research/live.sh); "
                "READY is the audio recorded when the words came out, model reload included; ends when it stops growing for 3 s")
a = ap.parse_args()

rate = 16000
if a.live:
    length = float("inf")
    recorded = lambda: os.path.getsize(a.audio) / 2 / rate if os.path.exists(a.audio) else 0.0

    def audio(start, end):
        with open(a.audio, "rb") as f:
            f.seek(int(start * rate) * 2)
            return np.frombuffer(f.read(int((end - start) * rate) * 2), dtype=np.int16).astype(np.float32) / 32768
else:
    with wave.open(a.audio) as f:
        assert f.getframerate() == 16000 and f.getnchannels() == 1, "need 16 kHz mono WAV"
        pcm = np.frombuffer(f.readframes(f.getnframes()), dtype=np.int16).astype(np.float32) / 32768
    length = len(pcm) / rate
    audio = lambda start, end: pcm[int(start * rate):int(end * rate)]
model = WhisperModel(a.model, device="cpu", compute_type="int8", cpu_threads=a.threads) if a.engine == "fw" else None
TMP = tempfile.mkdtemp()


def transcribe_cpp(chunk, start):
    """whisper.cpp, one word per segment. Cost = its own timings minus the model load (a live
    integration keeps the model loaded)."""
    wav = os.path.join(TMP, "w.wav")
    with wave.open(wav, "wb") as f:
        f.setnchannels(1); f.setsampwidth(2); f.setframerate(16000)
        f.writeframes((chunk * 32767).astype(np.int16).tobytes())
    out = os.path.join(TMP, "w")
    r = subprocess.run([f"{a.cpp_dir}/src/build/bin/whisper-cli", "-m", f"{a.cpp_dir}/{a.cpp_model}", "-l", "it",
                        "-f", wav, "-bs", "1", "-ml", "1", "-oj", "-of", out], capture_output=True, text=True)
    t = {k: float(v) for k, v in re.findall(r"(load|total) time =\s+([\d.]+) ms", r.stderr)}
    ws = []  # a token starting with a space begins a new word; the others continue the last one
    for x in json.load(open(out + ".json"))["transcription"]:
        if not re.search(r"\w", x["text"]):
            continue
        end = start + x["offsets"]["to"] / 1000
        if ws and not x["text"].startswith(" "):
            ws[-1] = (end, ws[-1][1] + x["text"])
        else:
            ws.append((end, x["text"].strip()))
    return ws, (t["total"] - t["load"]) / 1000




WORD = r"[\w’']+"


def norm(w):
    return " ".join(re.findall(WORD, w.lower()))


def looks_invented(words, seconds):
    if len(words) > 4 * seconds:
        return True
    low = [w.lower() for w in words]
    grams = [tuple(low[i:i + 4]) for i in range(len(low) - 3)]
    return len(grams) != len(set(grams))


clock, last_end, costs, kept, dropped = 2.0, 0.0, [], 0, 0
# Whisper stretches a window's last word to the window's end, so a held word ends at every pass's edge and looks new
# each time ("guida" at 18.00, 19.00, 20.00 ...). A word that ended at the edge is not sent again by the next pass.
edge_word = None
while True:
    if a.live:  # wait for the audio to reach the clock, then take all there is
        idle = time.monotonic()
        while recorded() < clock and time.monotonic() - idle < 3:
            time.sleep(0.05)
        if recorded() < clock:
            break
        clock = recorded()
    clock = min(clock, length)
    start = max(0.0, clock - a.window)
    c0 = time.monotonic()
    chunk = audio(start, clock)
    if a.engine == "cpp":
        ws, cost = transcribe_cpp(chunk, start)
    else:
        segs, _ = model.transcribe(chunk, language="it", word_timestamps=True,
                                   beam_size=1, vad_filter=False, condition_on_previous_text=False)
        ws = [(start + w.end, w.word) for s in segs for w in (s.words or [])]
        cost = time.monotonic() - c0
    costs.append(cost)
    # ponytail: live pays whisper-cli's model reload (~0.6 s) every pass; a persistent whisper-server removes it.
    ready = recorded() if a.live else clock if a.ideal else clock + cost
    fresh = [(e, w) for e, w in ws if e > last_end]
    if fresh and edge_word and norm(fresh[0][1]) == edge_word:
        fresh = fresh[1:]
    if ws and looks_invented([w for _, w in ws], clock - start):
        dropped += 1
        ws = []
    elif fresh:
        toks = [(e, t) for e, w in fresh for t in re.findall(WORD, w)]
        # third column: audio time each word was sung (ready - that = how late it arrived)
        print(f"{ready:.2f}\t{' '.join(t for _, t in toks)}\t{' '.join(f'{e:.2f}' for e, _ in toks)}", flush=True)
        kept += 1
    if ws:
        e, w = max(ws)
        last_end, edge_word = max(last_end, e), (norm(w) if e >= clock - 0.05 else None)
    if clock >= length:
        break
    clock = clock + a.step if a.ideal or a.live else max(ready, clock + a.step)

c = np.array(costs)
print(f"whisper {a.engine}:{a.model}{' (ideal)' if a.ideal else ''}: {len(c)} passes, {kept} kept, {dropped} dropped as invented; "
      f"compute median {np.median(c):.2f}s, 90th pct {np.percentile(c, 90):.2f}s, max {c.max():.2f}s", file=sys.stderr)
