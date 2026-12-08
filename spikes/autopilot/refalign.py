#!/usr/bin/env python3
"""Follow a song against an earlier, marked performance of it (no speech recognition).

refalign.py REF_AUDIO REF_TRUTH TEST_AUDIO [--truth TEST_TRUTH] [--anywhere | --sections]
--sections: follow per slide section with jumps between them (env P_END, P_ANY, HOLD tune it).
--song FILE: the song's slides (vp-song.py format); slides with identical text count as one.
--whole-file: normalise the test with its whole file (not causal; the old, optimistic setting).
--anywhere: the test may start and end anywhere in the reference (not only within 15 s of its ends).
--live: TEST_AUDIO is a recording still growing (16 kHz mono s16le, research/live.sh); needs --dump, written as it goes.
--dump FILE: with --sections, write the melody's view for the belief follower (autopilot-spike --melody): per frame
  'arrival_s slide frac p_0 .. p_n', slide = slide of the best path, frac = how far through its section (0-1),
  p_s = softmax over slides of -(best path cost ending in s - best overall) / TEMP (env, default 20).

Features every 0.1 s: chroma (melody) + log-mel shape normalised per file (so a vocals-only reference
and a room recording compare). Online: time warping that sees only audio up to now; when the position
in the reference passes one of its slide changes, that slide goes on air. Offline: full time warping of
the whole test against the reference, the best this method can do, as a baseline when no marks exist.
Truth files: 'seconds slide_index' lines (drive.py --mark, mark.py).
"""
import subprocess, sys
import numpy as np

SR, HOP, N = 16000, 1600, 4096  # 0.1 s frames, 256 ms window
SLACK = 150                     # frames (15 s) the test may start/end inside the reference (--anywhere: all)


def load(path):
    raw = subprocess.run(["ffmpeg", "-v", "error", "-i", path, "-ac", "1", "-ar", str(SR), "-f", "f32le", "-"],
                         capture_output=True, check=True).stdout
    return np.frombuffer(raw, np.float32)


def mel_bank(n_mels=40, lo=80.0, hi=5000.0):
    mel = lambda f: 2595 * np.log10(1 + f / 700)
    edges = 700 * (10 ** (np.linspace(mel(lo), mel(hi), n_mels + 2) / 2595) - 1)
    f = np.arange(N // 2 + 1) * SR / N
    fb = np.zeros((N // 2 + 1, n_mels))
    for m in range(n_mels):
        a, b, c = edges[m:m + 3]
        fb[:, m] = np.clip(np.minimum((f - a) / (b - a), (c - f) / (c - b)), 0, None)
    return fb


unit = lambda a: a / (np.linalg.norm(a, axis=1, keepdims=True) + 1e-8)


def raw_features(frames):
    """Unit chroma and raw log-mel of windowed frames (rows)."""
    S = np.abs(np.fft.rfft(frames * np.hanning(N), axis=1)) ** 2
    f = np.arange(N // 2 + 1) * SR / N
    band = (f >= 80) & (f <= 2000)
    pc = ((np.round(12 * np.log2(f[band] / 440)) + 9) % 12).astype(int)
    return unit(np.sqrt(S[:, band] @ np.eye(12)[pc])), np.log(S @ mel_bank() + 1e-8)


def features(x, live=False):
    """Chroma and log-mel per frame, log-mel normalised per band. A reference was recorded earlier, so it uses its
    whole file's statistics; `live` (the test) uses running statistics of the frames up to now, as a live follower
    must. Seeding them with the reference's statistics was tried and did not help (kb/autopilot-tests.md, T14)."""
    starts = np.arange(0, max(len(x) - N, 1), HOP)
    chroma, logmel = raw_features(np.stack([x[s:s + N] for s in starts]))
    if live:
        n = np.arange(1, len(logmel) + 1)[:, None]
        mean = np.cumsum(logmel, 0) / n
        std = np.sqrt(np.maximum(np.cumsum(logmel ** 2, 0) / n - mean ** 2, 0))
    else:
        mean, std = logmel.mean(0), logmel.std(0)
    logmel = (logmel - mean) / (std + 1e-8)
    return chroma, unit(logmel)


def live_frames(path, stall=3.0):
    """Frames of a recording as it grows (16 kHz mono s16le, research/live.sh), as `features(live=True)` would give
    them, one (chroma, log-mel) pair at a time. Ends when the file stops growing for `stall` s."""
    import os, time
    buf, pos, n, s1, s2, idle = np.zeros(0, np.float32), 0, 0, 0.0, 0.0, time.monotonic()
    while True:
        size = os.path.getsize(path) if os.path.exists(path) else 0
        if size - pos >= 2 * HOP:
            with open(path, "rb") as f:
                f.seek(pos); raw = f.read((size - pos) // 2 * 2)
            pos += len(raw); idle = time.monotonic()
            buf = np.r_[buf, np.frombuffer(raw, np.int16).astype(np.float32) / 32768]
        elif time.monotonic() - idle > stall:
            return
        else:
            time.sleep(0.05); continue
        k = (len(buf) - N) // HOP + 1  # complete frames in buf
        if k <= 0:
            continue
        chroma, logmel = raw_features(np.stack([buf[i * HOP:i * HOP + N] for i in range(k)]))
        buf = buf[k * HOP:]
        for c, m in zip(chroma, logmel):
            n += 1; s1 = s1 + m; s2 = s2 + m * m
            mean = s1 / n
            m = (m - mean) / (np.sqrt(np.maximum(s2 / n - mean ** 2, 0)) + 1e-8)
            yield c, m / (np.linalg.norm(m) + 1e-8)


def cost(test, ref, i=None):
    """1 - cosine similarity, chroma + mel, of test frame i (or all) against every reference frame."""
    (tc, tm), (rc, rm) = test, ref
    sl = slice(None) if i is None else slice(i, i + 1)
    return (1 - tc[sl] @ rc.T) + (1 - tm[sl] @ rm.T)


def online(test, ref):
    """Reference position after each test frame. Steps: reference stays, +1 or +2 frames (test up to 2x
    faster); each cell keeps the path with the lowest average cost; position = best cell."""
    M = len(ref[0])
    INF = np.inf
    S = np.full(M, INF); L = np.ones(M)
    c0 = cost(test, ref, 0)[0]
    S[:SLACK] = c0[:SLACK]  # SLACK is the module global, set by main
    pos = [int(np.argmin(S))]
    for i in range(1, len(test[0])):
        c = cost(test, ref, i)[0]
        cand_S = np.stack([S, np.r_[INF, S[:-1]], np.r_[INF, INF, S[:-2]]])
        cand_L = np.stack([L, np.r_[1, L[:-1]], np.r_[1, 1, L[:-2]]])
        k = np.argmin((cand_S + c) / (cand_L + 1), axis=0)
        S = cand_S[k, np.arange(M)] + c
        L = cand_L[k, np.arange(M)] + 1
        pos.append(int(np.argmin(S / L)))
    return np.array(pos)


def offline(test, ref):
    """Full time warping (steps (1,0), (1,1), (1,2)), free start/end within SLACK. Reference frame per test frame."""
    C = cost(test, ref)
    T, M = C.shape
    D = np.full((T, M), np.inf); B = np.zeros((T, M), np.int8)
    D[0, :SLACK] = C[0, :SLACK]
    for i in range(1, T):
        prev = np.stack([D[i - 1], np.r_[np.inf, D[i - 1, :-1]], np.r_[np.inf, np.inf, D[i - 1, :-2]]])
        B[i] = np.argmin(prev, axis=0)
        D[i] = prev[B[i], np.arange(M)] + C[i]
    j = M - SLACK + int(np.argmin(D[-1, M - SLACK:]))
    path = np.zeros(T, int)
    for i in range(T - 1, -1, -1):
        path[i] = j
        j -= int(B[i, j])
    return path


def same_text(song_file):
    """Per slide: the first slide with identical text (a chorus written out twice shows the same thing)."""
    import re
    blocks = [re.sub(r"^#.*\n?", "", b).strip() for b in open(song_file).read().split("\n\n") if b.strip()]
    return [blocks.index(b) for b in blocks]


def sections(frames, ref, marks, p_end, p_any, hold, canon, dump=None, temp=20.0):
    """Slide changes from following the reference *per slide section* (its marks cut it into sections).
    Within a section: the online warping above. Any frame may jump to the start of any section: from a section's
    last frame for `p_end`, from anywhere else for `p_any` (a slide cut short). Free start. The slide on air is
    the slide of the section holding the best path; a new one must lead for `hold` frames.
    `frames`: (chroma, log-mel) rows of the test, any iterable (live_frames when live); `dump(t, slide, frac, p)` per frame."""
    M = len(ref[0])
    t = np.arange(M) * HOP / SR
    sec = np.searchsorted([m[0] for m in marks], t, side="right") - 1      # section of each reference frame
    slide = np.array([canon[marks[k][1]] for k in sec])
    starts = np.r_[0, np.flatnonzero(np.diff(sec)) + 1]
    ends = np.r_[starts[1:] - 1, M - 1]
    INF = np.inf
    row = lambda fr: (1 - fr[0] @ ref[0].T) + (1 - fr[1] @ ref[1].T)
    frames = iter(frames)
    S = row(next(frames)).copy()
    out, shown, lead, run = [], canon[marks[0][1]], None, 0  # the operator puts the song on air at its first slide
    for i, fr in enumerate(frames, 1):
        c = row(fr)
        best = np.minimum(np.minimum(S, np.r_[INF, S[:-1]]), np.r_[INF, INF, S[:-2]])
        best[starts] = np.minimum(best[starts], min(S[ends].min() + p_end, S.min() + p_any))
        S = best + c
        j = int(np.argmin(S))
        now = int(slide[j])
        if dump is not None:
            k = sec[j]
            per = np.array([S[slide == canon[q]].min() if (slide == canon[q]).any() else INF for q in range(len(canon))])
            p = np.exp(-(per - S[j]) / temp)
            dump(i * HOP / SR + N / SR, now, (j - starts[k]) / max(ends[k] - starts[k], 1), p / p.sum())
        run = run + 1 if now == lead else 1
        lead = now
        if now != shown and run >= hold:
            shown = now
            out.append((i * HOP / SR + N / SR, now))
    return out


def score_moves(got, want, label, canon):
    """Same rule as the Vosk spike's `score` (src/main.rs): a true change counts if the first move to its slide
    comes after the previous true change and before the next one; every other move is wrong."""
    print(f"  {label}")
    deltas, frm = [], 0.0
    for k, (wt, ws) in enumerate(want):
        until = want[k + 1][0] if k + 1 < len(want) else np.inf
        hit = next((g for g in got if canon[g[1]] == canon[ws] and frm < g[0] < until), None)
        frm = wt
        if hit is None:
            print(f"    {wt:7.1f}s slide {ws + 1}  missed"); continue
        d = hit[0] - wt; deltas.append(d)
        print(f"    {wt:7.1f}s slide {ws + 1}  {hit[0]:7.1f}s  {d:+6.1f}s")
    wrong = len(got) - len(deltas)
    print(f"    {len(deltas)}/{len(want)} matched, {wrong} wrong moves" +
          (f", mean |delta| {np.mean(np.abs(deltas)):.1f} s, worst {max(deltas, key=abs):+.1f} s" if deltas else ""))


def read_truth(p):
    return [(float(t), int(s)) for t, s in (l.split() for l in open(p) if l.strip())]


def changes(pos, marks, delay):
    """Slide changes in test time: the first frame whose reference position passes each later mark,
    the position only ever moving forward. Slide shown = the reference's slide at that point."""
    out, top, k = [], -1, 1
    for i, p in enumerate(pos):
        top = max(top, p)
        while k < len(marks) and top * HOP / SR >= marks[k][0]:
            out.append((i * HOP / SR + delay, marks[k][1])); k += 1
    return out


def score(got, want, label):
    print(f"  {label}")
    deltas = []
    for (wt, ws), g in zip(want, got + [None] * len(want)):
        if g is None or g[1] != ws:
            print(f"    {wt:7.1f}s slide {ws + 1}  missed"); continue
        deltas.append(g[0] - wt)
        print(f"    {wt:7.1f}s slide {ws + 1}  {g[0]:7.1f}s  {g[0] - wt:+6.1f}s")
    if deltas:
        print(f"    {len(deltas)}/{len(want)} matched, mean |delta| {np.mean(np.abs(deltas)):.1f} s, worst {max(deltas, key=abs):+.1f} s")


def main():
    a = sys.argv[1:]
    ref_audio, ref_truth, test_audio = a[:3]
    marks = read_truth(ref_truth)
    env = lambda k, d: float(__import__("os").environ.get(k, d))
    ref = features(load(ref_audio))
    if "--live" in a:  # TEST_AUDIO is a growing raw recording: melody frames to --dump as they come
        canon = same_text(a[a.index("--song") + 1]) if "--song" in a else list(range(max(m[1] for m in marks) + 1))
        with open(a[a.index("--dump") + 1], "w") as f:
            def emit(t, s, fr, p):
                f.write(f"{t:.2f} {s} {fr:.3f} " + " ".join(f"{x:.4g}" for x in p) + "\n"); f.flush()
            sections(live_frames(test_audio), ref, marks, env("P_END", 100), env("P_ANY", 300), int(env("HOLD", 20)), canon, emit, env("TEMP", 20))
        return
    test = features(load(test_audio), live="--whole-file" not in a)
    global SLACK
    if "--anywhere" in a:
        SLACK = len(ref[0])
    if "--sections" in a:
        canon = same_text(a[a.index("--song") + 1]) if "--song" in a else list(range(max(m[1] for m in marks) + 1))
        dump = [] if "--dump" in a else None
        got = sections(zip(*test), ref, marks, env("P_END", 100), env("P_ANY", 300), int(env("HOLD", 20)), canon,
                       (lambda *x: dump.append(x)) if dump is not None else None, env("TEMP", 20))
        if dump is not None:
            with open(a[a.index("--dump") + 1], "w") as f:
                for t, s, fr, p in dump:
                    f.write(f"{t:.2f} {s} {fr:.3f} " + " ".join(f"{x:.4g}" for x in p) + "\n")
        print(f"{test_audio.split('/')[-1]}: {len(test[0]) / 10:.0f} s vs reference {len(ref[0]) / 10:.0f} s")
        if "--truth" in a:
            score_moves(got, read_truth(a[a.index("--truth") + 1])[1:], "sections vs true marks", canon)
        else:
            print("  moves:", [(round(t, 1), k + 1) for t, k in got])
        return
    delay = N / SR  # a frame is known once its whole window has arrived
    on = changes(online(test, ref), marks, delay)
    off = changes(offline(test, ref), marks, 0.0)
    print(f"{test_audio.split('/')[-1]}: {len(test[0]) / 10:.0f} s vs reference {len(ref[0]) / 10:.0f} s")
    if "--truth" in a:
        truth = read_truth(a[a.index("--truth") + 1])[1:]
        score(on, truth, "online vs true marks")
        score(off, truth, "offline vs true marks")
    score(on, off, "online vs offline baseline")


if __name__ == "__main__":
    main()
