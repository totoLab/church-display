#!/usr/bin/env python3
"""sherpa-onnx engines as the autopilot's ears, CPU only. Same output as whisper-words.py: `SECONDS<TAB>words`,
SECONDS = when the words would be available (audio time + measured compute, with backlog).

  --engine nemotron   Nemotron 3.5 multilingual streaming int8 (true streaming, 100 ms chunks, language it)
  --engine parakeet   Parakeet TDT 0.6B v3 int8 (offline model: latest WINDOW s whenever free, like whisper-words.py)

usage: sherpa-words.py AUDIO.wav --engine nemotron|parakeet > words.txt
Needs the sherpa venv (README). Prints real lyrics: keep the output out of git. Stats (compute, CPU, RSS) on stderr.
"""
import argparse, os, re, resource, sys, time, wave

import numpy as np
import sherpa_onnx as so

ap = argparse.ArgumentParser()
ap.add_argument("audio")
ap.add_argument("--engine", choices=["nemotron", "parakeet"], required=True)
ap.add_argument("--dir", default=os.path.expanduser("~/.local/share/sherpa"))
ap.add_argument("--threads", type=int, default=8)
ap.add_argument("--window", type=float, default=8.0)
ap.add_argument("--step", type=float, default=1.0)
a = ap.parse_args()

with wave.open(a.audio) as f:
    assert f.getframerate() == 16000 and f.getnchannels() == 1, "need 16 kHz mono WAV"
    pcm = np.frombuffer(f.readframes(f.getnframes()), dtype=np.int16).astype(np.float32) / 32768
rate, length = 16000, len(pcm) / 16000
cpu0, wall0 = time.process_time(), time.monotonic()
costs = []


def files(d):
    p = f"{a.dir}/{d}/"
    return dict(encoder=p + "encoder.int8.onnx", decoder=p + "decoder.int8.onnx", joiner=p + "joiner.int8.onnx",
                tokens=p + "tokens.txt", num_threads=a.threads, model_type="nemo_transducer")


if a.engine == "nemotron":
    rec = so.OnlineRecognizer.from_transducer(**files("sherpa-onnx-nemotron-3.5-asr-streaming-0.6b-560ms-int8-2026-06-11"))
    st = rec.create_stream()
    st.set_option("language", "it")
    emitted, avail, chunk = 0, 0.0, 1600  # 100 ms
    for i in range(0, len(pcm), chunk):
        t_audio = min(i + chunk, len(pcm)) / rate
        c0 = time.monotonic()
        st.accept_waveform(rate, pcm[i:i + chunk])
        while rec.is_ready(st):
            rec.decode_stream(st)
        cost = time.monotonic() - c0
        costs.append(cost)
        avail = max(avail, t_audio) + cost  # work queues up if a chunk takes longer than 100 ms
        words = rec.get_result(st).split()
        if len(words) > emitted:
            print(f"{avail:.2f}\t{' '.join(words[emitted:])}", flush=True)
            emitted = len(words)
else:
    d = "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8"
    rec = so.OfflineRecognizer.from_transducer(**files(d))
    clock, last_end = 2.0, 0.0
    while True:
        clock = min(clock, length)
        start = max(0.0, clock - a.window)
        c0 = time.monotonic()
        st = rec.create_stream()
        st.accept_waveform(rate, pcm[int(start * rate):int(clock * rate)])
        rec.decode_stream(st)
        cost = time.monotonic() - c0
        costs.append(cost)
        ws = []  # a token starting with a space begins a new word
        for tok, ts in zip(st.result.tokens, st.result.timestamps):
            if ws and not tok.startswith(" "):
                ws[-1] = (start + ts, ws[-1][1] + tok)
            elif tok.strip():
                ws.append((start + ts, tok.strip()))
        ready = clock + cost
        fresh = [w for e, w in ws if e > last_end]
        if fresh:
            print(f"{ready:.2f}\t{' '.join(fresh)}", flush=True)
            last_end = max(e for e, _ in ws)
        if clock >= length:
            break
        clock = max(ready, clock + a.step)

c, wall, cpu = np.array(costs), time.monotonic() - wall0, time.process_time() - cpu0
print(f"{a.engine}: {len(c)} passes; compute median {np.median(c):.2f}s, 90th pct {np.percentile(c, 90):.2f}s, max {c.max():.2f}s; "
      f"CPU {cpu:.0f}s for {length:.0f}s of audio ({cpu / length:.1f} cores avg), wall {wall:.0f}s, "
      f"peak RSS {resource.getrusage(resource.RUSAGE_SELF).ru_maxrss // 1024} MB", file=sys.stderr)
