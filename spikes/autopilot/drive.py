#!/usr/bin/env python3
"""Try the autopilot against the real app, on the song you put on air.

1. In ChurchDisplay, put a song on air (any slide).
2. drive.py RECORDING            the autopilot listens to the recording (word list = the slides on air,
                                 taken from the app), then the recording plays aloud and the slides
                                 move in the app at the moments it decided.
   drive.py RECORDING --mark F   the recording plays and YOU move the slides (→ ←, phone, ...);
                                 your slide changes are saved to F as a truth file.
   drive.py RECORDING --truth F  like the first form, and scores the autopilot against F.
   --from SECONDS                start playback later (the autopilot still listens from 0).

The autopilot only uses audio heard up to each decision, so replaying its decisions in step with the
sound shows what live mode would do. Sends the phone remote's WebSocket commands (goto): live state
only, nothing is written to the library. Needs `websockets`, ffmpeg/ffplay, a release build of the spike
(VOSK_LIB_DIR set at build time) and the model (VOSK_MODEL, default ~/.local/share/vosk/...).
"""
import argparse, asyncio, json, os, re, subprocess, sys, tempfile, time
from pathlib import Path

import websockets

HERE = Path(__file__).resolve().parent
SPIKE = HERE / "target" / "release" / "autopilot-spike"
MODEL = os.environ.get("VOSK_MODEL", str(Path.home() / ".local/share/vosk/vosk-model-small-it-0.22"))


def song_file(state, path):
    """The slides on air, in the spike's song format (slides separated by a blank line)."""
    slides = ["\n".join(l for l in s["text"].splitlines() if l.strip()) for s in state["slides"]]
    path.write_text(f"# {state['title']} ({state['subtitle']})\n" + "\n\n".join(slides) + "\n", encoding="utf-8")
    return len(slides)


def listen(song, recording, tmp, truth, predict):
    """Run the autopilot over the whole recording; returns its log lines."""
    wav = tmp / "in.wav"
    subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-i", recording, "-ac", "1", "-ar", "16000", "-sample_fmt", "s16", wav], check=True)
    cmd = [SPIKE, "--model", MODEL, "--song", song, "--wav", wav] + (["--truth", truth] if truth else []) + (["--predict"] if predict else [])
    out = subprocess.run(cmd, capture_output=True, text=True, check=True).stdout
    (tmp / "autopilot.log").write_text(out, encoding="utf-8")
    return out.splitlines()


def events(lines):
    """(seconds, ("move", slide from 0, rule) | ("partial"|"final", words) | ("at", "k/n of slide s"))."""
    ev, last = [], 0.0
    for line in lines:
        if m := re.match(r"\s*([\d.]+)s\s+>>> slide (\d+) \((\w+)\)", line):
            last = float(m[1]); ev.append((last, ("move", int(m[2]) - 1, m[3])))
        elif m := re.match(r"\s*([\d.]+)s\s+(partial|final)\s+(.*)", line):
            last = float(m[1]); ev.append((last, (m[2], m[3].strip())))
        elif m := re.match(r"\s*([\d.]+)s\s+(last line: slide \d+ in [\d.]+s)", line):
            last = float(m[1]); ev.append((last, ("hold", m[2])))
        elif m := re.match(r"\s+(at \d+/\d+ of slide \d+.*)", line):
            ev.append((last, ("at", m[1])))
    return ev


BOLD, DIM, GREEN, OFF = ("\033[1m", "\033[2m", "\033[32m", "\033[0m") if sys.stdout.isatty() else ("",) * 4
CLEAR = "\r\033[K" if sys.stdout.isatty() else ""


ENDS = [None]  # predicted end of the slide on air, for the countdown


def show(t, e):
    """Partial words overwrite one line; finals and slide changes stay."""
    kind = e[0]
    if kind == "partial":
        if CLEAR:
            left = f"   [next slide in ~{ENDS[0] - t:.0f}s]" if ENDS[0] and ENDS[0] > t else ""
            print(f"{CLEAR}{DIM}{t:7.1f}s  …      {e[1]}{left}{OFF}", end="", flush=True)
    elif kind == "final":
        print(f"{CLEAR}{t:7.1f}s  heard  {BOLD}{e[1]}{OFF}", flush=True)
    elif kind == "hold":
        print(f"{CLEAR}{t:7.1f}s  {GREEN}{e[1]}{OFF}", flush=True)
    elif kind == "at":
        m = re.search(r"ends ≈ ([\d.]+)s", e[1])
        ENDS[0] = float(m[1]) if m else None
        print(f"{CLEAR}{'':16}{DIM}{e[1]}{OFF}", flush=True)
    else:
        ENDS[0] = None
        print(f"{CLEAR}{GREEN}{BOLD}{t:7.1f}s  >>> slide {e[1] + 1}  ({e[2]}){OFF}", flush=True)


def play(recording, start):
    return subprocess.Popen(["ffplay", "-nodisp", "-autoexit", "-loglevel", "error", "-ss", str(start), recording])


async def drive(ws, ev, recording, start):
    moves = [(t, e[1]) for t, e in ev if e[0] == "move"]
    await ws.send(json.dumps({"cmd": "goto", "index": max([i for t, i in moves if t <= start] or [0])}))
    player = play(recording, start)
    t0 = time.monotonic() - start
    try:
        for t, e in ev:
            if t <= start:
                continue
            await asyncio.sleep(max(0.0, t - (time.monotonic() - t0)))
            if player.poll() is not None:
                break
            if e[0] == "move":
                await ws.send(json.dumps({"cmd": "goto", "index": e[1]}))
            show(t, e)
        await asyncio.to_thread(player.wait)
    finally:
        player.terminate()


async def mark(ws, recording, start, out, song_id):
    await ws.send(json.dumps({"cmd": "goto", "index": 0}))
    marks, on_air = [(0.0, 0)], 0
    player = play(recording, start)
    t0 = time.monotonic() - start
    print("playing: move the slides in the app as you would live. Ctrl C stops early.", flush=True)
    try:
        while player.poll() is None:
            try:
                s = json.loads(await asyncio.wait_for(ws.recv(), 0.5))
            except asyncio.TimeoutError:
                continue
            if s.get("song_id") != song_id or s.get("kind") != "song":
                print("the song left the air: stopping"); break
            if s["index"] != on_air:
                on_air, t = s["index"], time.monotonic() - t0
                marks.append((round(t, 1), on_air))
                print(f"{t:7.1f}s  slide {on_air + 1}", flush=True)
    finally:
        player.terminate()
        Path(out).write_text("".join(f"{t} {i}\n" for t, i in marks))
        print(f"wrote {len(marks)} slide times to {out}")


async def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("recording")
    ap.add_argument("--mark", metavar="TRUTH_OUT")
    ap.add_argument("--truth", metavar="TRUTH_FILE")
    ap.add_argument("--predict", action="store_true", help="also move on when a slide's predicted end has passed")
    ap.add_argument("--from", dest="start", type=float, default=0.0)
    ap.add_argument("--port", type=int, default=int(os.environ.get("CHURCHDISPLAY_PORT", 7777)))
    a = ap.parse_args()

    async with websockets.connect(f"ws://127.0.0.1:{a.port}/ws", max_size=None) as ws:
        state = json.loads(await ws.recv())
        if state.get("kind") != "song" or not state.get("slides"):
            sys.exit("put a song on air in ChurchDisplay first")
        print(f"on air: {state['title']} ({state['subtitle']})")
        if a.mark:
            return await mark(ws, a.recording, a.start, a.mark, state["song_id"])
        tmp = Path(tempfile.mkdtemp(prefix="autopilot-"))
        n = song_file(state, tmp / "song.txt")
        print(f"{n} slides; listening to the recording (word list from the slides on air)...", flush=True)
        lines = listen(tmp / "song.txt", a.recording, tmp, a.truth, a.predict)
        print("\n".join(l for l in lines if l.startswith("word list") or "real time" in l))
        if a.truth:
            print("\n".join(lines[next(i for i, l in enumerate(lines) if l.startswith("expected")):]))
        print(f"(full log: {tmp / 'autopilot.log'})\nplaying...", flush=True)
        await drive(ws, events(lines), a.recording, a.start)


asyncio.run(main())
