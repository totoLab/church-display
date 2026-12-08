#!/usr/bin/env python3
"""Watch a belief run in the browser. Replays a trace written by `autopilot-spike --belief --trace FILE`
over a WebSocket (stdlib only; no dependency). usage: viz.py TRACE [--audio REC.wav] [--port 8765]
Open http://localhost:8765 . Lyrics in the trace stay on this machine; keep the trace out of git."""
import argparse, base64, hashlib, http.server, json, socketserver, struct, threading, time

ap = argparse.ArgumentParser()
ap.add_argument("trace"); ap.add_argument("--port", type=int, default=8765)
ap.add_argument("--audio", help="recording to play in the page; the display follows its clock")
a = ap.parse_args()
lines = open(a.trace).read().splitlines()
head, frames = lines[0], [json.loads(l) for l in lines[1:]]
PAGE = open(__file__.rsplit("/", 1)[0] + "/viz.html", "rb").read()

def send(sock, text):
    b = text.encode()
    n = len(b)
    hdr = bytes([0x81, n]) if n < 126 else bytes([0x81, 126]) + struct.pack(">H", n) if n < 65536 else bytes([0x81, 127]) + struct.pack(">Q", n)
    sock.sendall(hdr + b)

class H(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"  # Firefox refuses a WebSocket upgrade answered with HTTP/1.0
    def log_message(self, *x): pass
    def audio(self):
        data = open(a.audio, "rb").read()
        lo, hi, code = 0, len(data) - 1, 200
        if (r := self.headers.get("Range", "")).startswith("bytes="):
            x, _, y = r[6:].partition("-")
            lo, hi, code = int(x or 0), int(y) if y else len(data) - 1, 206
        self.send_response(code)
        self.send_header("Content-Type", "audio/mpeg" if a.audio.endswith(".mp3") else "audio/wav")
        self.send_header("Accept-Ranges", "bytes"); self.send_header("Content-Length", str(hi - lo + 1))
        if code == 206: self.send_header("Content-Range", f"bytes {lo}-{hi}/{len(data)}")
        self.send_header("Connection", "close"); self.end_headers()
        try: self.wfile.write(data[lo:hi + 1])
        except OSError: pass

    def do_GET(self):
        if self.path == "/audio" and a.audio:
            return self.audio()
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
            send(s, head)  # everything at once: the page shows the frame for the audio clock, so seeking works
            for f in frames: send(s, json.dumps(f))
            send(s, json.dumps({"end": True})); time.sleep(3600)
        except OSError:
            pass

class S(socketserver.ThreadingMixIn, http.server.HTTPServer): daemon_threads = True; allow_reuse_address = True
print(f"http://localhost:{a.port}  ({len(frames)} frames)")
S(("", a.port), H).serve_forever()
