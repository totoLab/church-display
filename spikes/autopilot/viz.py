#!/usr/bin/env python3
"""Watch a belief run in the browser, over a WebSocket (stdlib only; no dependency).
usage: viz.py --data samples/autopilot --spike target/release/autopilot-spike [--port 8765]
  The page lists every marked copy; picking one (engine, BELIEF settings, melody) runs the follower on it and replays it
  with its recording. research/viz.sh starts it this way. With «live» ticked it runs research/live.sh on the copy
  instead: the recording is fed at real speed as if it were the microphone, and the page shows each decision as it comes.
   or: viz.py TRACE [--audio REC.wav]   replay one trace written by `autopilot-spike --belief --trace FILE`.
Open http://localhost:8765 . Lyrics in the traces stay on this machine; keep them out of git."""
import argparse, base64, glob, hashlib, http.server, json, os, re, signal, socketserver, struct, subprocess, time, urllib.parse

ap = argparse.ArgumentParser()
ap.add_argument("trace", nargs="?"); ap.add_argument("--port", type=int, default=8765)
ap.add_argument("--audio", help="recording to play in the page; the display follows its clock")
ap.add_argument("--data", help="samples/autopilot: copies/*-truth.txt, songs/, work/ (16 kHz WAVs, words, melody)")
ap.add_argument("--spike", help="autopilot-spike binary")
a = ap.parse_args()

def copies():
    """Every marked copy with the engines it has words for and whether it has a melody file."""
    out = []
    for t in sorted(glob.glob(f"{a.data}/copies/*-truth.txt")):
        n = os.path.basename(t)[:-len("-truth.txt")]
        eng = sorted(os.path.basename(w).split(".")[-2] for w in glob.glob(f"{a.data}/work/{n}.*.words"))
        out.append({"name": n, "engines": eng, "melody": os.path.exists(f"{a.data}/work/{n}.mel")})  # live needs no words
    return out

def run(q):
    """Run the follower on one copy; returns (trace lines, summary). Names are checked against the list."""
    n, e = q.get("copy", [""])[0], q.get("engine", ["cpp"])[0]
    c = next((c for c in copies() if c["name"] == n and e in c["engines"]), None)
    if not c: raise ValueError("unknown copy or engine")
    w, tr = f"{a.data}/work/{n}", f"{a.data}/work/{n}.trace.jsonl"
    cmd = [a.spike, "--song", f"{a.data}/songs/{n.split('_')[0]}.txt", "--wav", w + ".wav", "--words", f"{w}.{e}.words",
           "--truth", f"{a.data}/copies/{n}-truth.txt", "--belief", "--quiet", "--trace", tr]
    if q.get("melody", ["0"])[0] == "1" and c["melody"]: cmd += ["--melody", w + ".mel"]
    env = dict(os.environ, BELIEF=q.get("belief", [""])[0])
    r = subprocess.run(cmd, env=env, capture_output=True, text=True)
    if r.returncode: raise ValueError(r.stderr.strip().splitlines()[-1] if r.stderr.strip() else "follower failed")
    keep = [l.strip() for l in r.stdout.splitlines() if re.search(r"changes made|wrong slide|matched", l)]
    return open(tr).read().splitlines(), " · ".join(keep)
def live(q, s):
    """Run research/live.sh on one copy and send its trace frames as they are written; stop it when the page goes."""
    n = q.get("copy", [""])[0]
    if not any(c["name"] == n for c in copies()): raise ValueError("unknown copy")
    src = next(f for f in glob.glob(f"{a.data}/copies/{glob.escape(n)}.*") if not f.endswith("-truth.txt"))
    out = f"{a.data}/live/{time.strftime('%Y%m%d-%H%M%S')}-{n}"
    env = dict(os.environ, BELIEF=q.get("belief", [""])[0] or "mel=0.01,melpace=1,melcue=0.5", OUT=out,
               MELODY=q.get("melody", ["1"])[0])
    p = subprocess.Popen([os.path.dirname(os.path.abspath(__file__)) + "/research/live.sh", n.split("_")[0], src], env=env,
                         start_new_session=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        send(s, json.dumps({"live": out}))
        pos, part, tr = 0, b"", out + "/trace.jsonl"
        while True:
            done = p.poll() is not None
            if os.path.exists(tr):
                with open(tr, "rb") as f:
                    f.seek(pos); chunk = f.read()
                pos += len(chunk); *lines, part = (part + chunk).split(b"\n")
                for l in lines: send(s, l.decode())
            if done: break
            time.sleep(0.1)
        log = open(out + "/follower.log").read() if os.path.exists(out + "/follower.log") else ""
        send(s, json.dumps({"summary": " · ".join(l.strip() for l in log.splitlines() if re.search(r"changes made|wrong slide", l))}))
        send(s, json.dumps({"end": True})); time.sleep(3600)
    finally:
        if p.poll() is None: os.killpg(p.pid, signal.SIGINT)  # live.sh's trap stops the rest and keeps the recording

PAGE = open(__file__.rsplit("/", 1)[0] + "/viz.html", "rb").read()

def send(sock, text):
    b = text.encode()
    n = len(b)
    hdr = bytes([0x81, n]) if n < 126 else bytes([0x81, 126]) + struct.pack(">H", n) if n < 65536 else bytes([0x81, 127]) + struct.pack(">Q", n)
    sock.sendall(hdr + b)

class H(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"  # Firefox refuses a WebSocket upgrade answered with HTTP/1.0
    def log_message(self, *x): pass
    def audio(self, path):
        data = open(path, "rb").read()
        lo, hi, code = 0, len(data) - 1, 200
        if (r := self.headers.get("Range", "")).startswith("bytes="):
            x, _, y = r[6:].partition("-")
            lo, hi, code = int(x or 0), int(y) if y else len(data) - 1, 206
        self.send_response(code)
        self.send_header("Content-Type", "audio/mpeg" if path.endswith(".mp3") else "audio/wav")
        self.send_header("Accept-Ranges", "bytes"); self.send_header("Content-Length", str(hi - lo + 1))
        if code == 206: self.send_header("Content-Range", f"bytes {lo}-{hi}/{len(data)}")
        self.send_header("Connection", "close"); self.end_headers()
        try: self.wfile.write(data[lo:hi + 1])
        except OSError: pass

    def json(self, obj):
        b = json.dumps(obj).encode()
        self.send_response(200); self.send_header("Content-Type", "application/json"); self.send_header("Content-Length", str(len(b)))
        self.send_header("Connection", "close"); self.end_headers(); self.wfile.write(b)

    def do_GET(self):
        url = urllib.parse.urlparse(self.path); q = urllib.parse.parse_qs(url.query)
        if url.path == "/list":
            return self.json({"copies": copies() if a.data else [], "single": bool(a.trace)})
        if url.path == "/audio":
            n = q.get("copy", [""])[0]
            if a.data and any(c["name"] == n for c in copies()): return self.audio(f"{a.data}/work/{n}.wav")
            if a.audio: return self.audio(a.audio)
            self.send_error(404); return
        if self.headers.get("Upgrade", "").lower() != "websocket":
            self.send_response(200); self.send_header("Content-Type", "text/html; charset=utf-8"); self.send_header("Content-Length", str(len(PAGE)))
            self.send_header("Connection", "close"); self.end_headers()
            self.wfile.write(PAGE); return
        key = self.headers["Sec-WebSocket-Key"]
        acc = base64.b64encode(hashlib.sha1((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest()).decode()
        self.send_response(101); self.send_header("Upgrade", "websocket"); self.send_header("Connection", "Upgrade")
        self.send_header("Sec-WebSocket-Accept", acc); self.end_headers()
        s = self.connection
        try:
            if a.data and q.get("live", ["0"])[0] == "1":
                try: return live(q, s)
                except ValueError as err:
                    send(s, json.dumps({"error": str(err)})); time.sleep(3600); return
            if a.data and "copy" in q:
                try: lines, summary = run(q)
                except ValueError as err:
                    send(s, json.dumps({"error": str(err)})); time.sleep(3600); return
            else:
                lines, summary = open(a.trace).read().splitlines(), ""
            head, frames = lines[0], [json.loads(l) for l in lines[1:]]
            send(s, json.dumps({"summary": summary}))
            send(s, head)  # everything at once: the page shows the frame for the audio clock, so seeking works
            for f in frames: send(s, json.dumps(f))
            send(s, json.dumps({"end": True})); time.sleep(3600)
        except OSError:
            pass

class S(socketserver.ThreadingMixIn, http.server.HTTPServer): daemon_threads = True; allow_reuse_address = True
if not (a.trace or (a.data and a.spike)): ap.error("give a TRACE, or --data and --spike")
print(f"http://localhost:{a.port}")
S(("", a.port), H).serve_forever()
