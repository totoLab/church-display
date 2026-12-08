#!/usr/bin/env python3
"""Sweep the --bursts follower parameters on cached Whisper words. Tunes on the non-held-out copies only.
usage: sweep.py            greedy search, one parameter at a time
       sweep.py SWEEP [--predict]   score one setting on both groups"""
import glob, itertools, os, re, subprocess, sys
root = os.path.abspath(os.path.join(os.path.dirname(__file__), "../../.."))
A, BIN = f"{root}/samples/autopilot", f"{root}/spikes/autopilot/target/release/autopilot-spike"
HELD = ("127_rec624", "171_rec379", "204_rec325", "371_rec640")
tests = [os.path.basename(t)[:-len("-truth.txt")] for t in sorted(glob.glob(f"{A}/copies/*-truth.txt"))]
env = dict(os.environ, LD_LIBRARY_PATH=os.path.expanduser("~/.local/share/vosk/vosk-linux-x86_64-0.3.45"))

def score(sweep, predict, held):
    tot = [0, 0, 0, 0]  # made, changes, within 5 s, wrong
    for n in tests:
        if n.startswith(HELD) != held:
            continue
        out = subprocess.run([BIN, "--song", f"{A}/songs/{n.split('_')[0]}.txt", "--wav", f"{A}/work/{n}.wav",
                              "--words", f"{A}/work/{n}.cpp.words", "--truth", f"{A}/copies/{n}-truth.txt",
                              "--quiet", "--bursts"] + (["--predict"] if predict else []),
                             capture_output=True, text=True, check=True, env=dict(env, SWEEP=sweep)).stdout
        m = re.search(r"(\d+)/(\d+) changes made, (\d+)", out)
        near = sum(abs(float(d)) <= 5 for d in re.findall(r"([+-][\d.]+)s$", out.split("delta")[-1], re.M))
        tot = [a + b for a, b in zip(tot, [int(m[1]), int(m[2]), near, int(m[3])])]
    return tot

if len(sys.argv) > 1:
    for held in (False, True):
        print("held out" if held else "tuned   ", "made %d/%d, within 5 s %d, wrong %d" % tuple(score(sys.argv[1], "--predict" in sys.argv, held)))
    sys.exit()

GRID = dict(window=[6, 8, 10, 14, 20], lookahead=[4, 6, 8, 12], end=[0, 1, 2, 3], margin=[1, 2, 3, 4], share=[0.3, 0.5, 0.7],
            min=[3, 4, 5, 6], dwell=[0, 4, 6, 8, 10, 12], predict=[0, 1])
best = dict(window=14, lookahead=4, end=0, margin=2, share=0.3, min=4, dwell=6, predict=1)  # the current Params::bursts
def value(p):
    made, _, near, wrong = score(",".join(f"{k}={v}" for k, v in p.items() if k != "predict"), p["predict"], False)
    return made + near - wrong, (made, near, wrong)
top = value(best)
print("start", top)
for _ in range(3):
    for k, values in GRID.items():
        for v in values:
            r = value(dict(best, **{k: v}))
            if r[0] > top[0]:
                best, top = dict(best, **{k: v}), r
                print(k, v, r)
print(best, top)
