"""Offline follower over ctc_hear.py output: 8 s of heard text vs each slide by char trigrams; moves forward only."""
import re, sys
def norm(s): return re.sub(r"[^a-zàèéìòù' ]", " ", s.lower().replace("’", "'"))
slides = [b for b in open(sys.argv[1]).read().split("\n\n") if b.strip()]
slides = [norm(re.sub(r"^#.*\n", "", b)) for b in slides]
tri = lambda s: {s[i:i+3] for i in range(len(s) - 2) if " " not in s[i:i+3]}
st = [tri(s) for s in slides]
heard = [(float(l.split("s", 1)[0]), norm(l.split("s", 1)[1])) for l in open(sys.argv[2])]
truth = [tuple(map(float, l.split())) for l in open(sys.argv[3])][1:]
cur, streak, moves = 0, 0, []
for i, (t, _) in enumerate(heard):
    txt = " ".join(h for tt, h in heard if t - float(sys.argv[4]) < tt <= t)
    h = tri(txt)
    if len(h) < 6: streak = 0; continue
    sc = [len(h & s) / len(h) for s in st]
    best = max(range(cur + 1, min(cur + 3, len(slides))), key=lambda k: sc[k], default=None)
    streak = streak + 1 if best is not None and sc[best] > sc[cur] + 0.1 else 0
    if streak >= int(sys.argv[5]): cur, streak = best, 0; moves.append((t + 2, cur))  # +2: end of the chunk
for tt, k in truth:
    m = [mt for mt, mk in moves if mk == int(k)]
    print(f"{tt:7.1f}s slide {int(k)+1}  " + (f"{m[0]:7.1f}s {m[0]-tt:+6.1f}s" if m else "missed"))
print("moves", [(round(t, 1), k + 1) for t, k in moves])
