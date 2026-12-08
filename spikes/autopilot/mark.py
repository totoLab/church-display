#!/usr/bin/env python3
"""Mark slide changes by ear, without the app: mark.py RECORDING TRUTH_FILE SONG_FILE [--from SECONDS]
SONG_FILE is the spike's song format (vp-song.py output): the slide on air is printed, plus the next one's first line.
The recording plays; press Enter when the next slide should appear, or type a slide number + Enter to jump
(e.g. 1 when a song starts over). q + Enter stops. Writes the same truth format as drive.py --mark.
"""
import subprocess, sys, time

wav, out = sys.argv[1], sys.argv[2]
blocks = open(sys.argv[3]).read().split("\n\n")
slides = [s for s in ("\n".join(l for l in b.splitlines() if l.strip() and not l.startswith("#")) for b in blocks) if s]


def show(i):
    print("\n" * 2 + f"=== slide {i + 1}/{len(slides)} ===")
    print(slides[i] if i < len(slides) else "(past the last slide)")
    if i + 1 < len(slides):
        print(f"--- next ({i + 2}): {slides[i + 1].splitlines()[0]} ...")

start = float(sys.argv[sys.argv.index("--from") + 1]) if "--from" in sys.argv else 0.0
player = subprocess.Popen(["ffplay", "-nodisp", "-autoexit", "-loglevel", "quiet", "-ss", str(start), wav])
t0, slide, marks = time.monotonic() - start, 0, [(0.0, 0)]
print("Enter = next slide, number = go to that slide, q = stop")
show(0)
try:
    for line in sys.stdin:
        t = time.monotonic() - t0
        line = line.strip()
        if line == "q":
            break
        slide = int(line) - 1 if line.isdigit() else slide + 1
        marks.append((round(t, 1), slide))
        print(f"{t:6.1f}s marked")
        show(slide)
finally:
    player.terminate()
    with open(out, "w") as f:
        f.writelines(f"{t} {s}\n" for t, s in marks)
    print(f"{len(marks) - 1} changes saved to {out}")
