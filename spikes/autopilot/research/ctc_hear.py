"""Greedy-decode a WAV with the music lyrics CTC model: 30 s windows, 2 s context, keep centre 26 s."""
import json, sys, time, numpy as np, soundfile as sf, onnxruntime as ort
from transformers import SeamlessM4TFeatureExtractor
D = sys.argv[1]; wav, sr = sf.read(sys.argv[2], dtype="float32")
fe = SeamlessM4TFeatureExtractor()   # defaults = the model's extractor (80 mel, stride 2)
vocab = {v: k for k, v in json.load(open(f"{D}/vocab.json")).items()}
blank = min(vocab)  # check below
so = ort.SessionOptions(); so.intra_op_num_threads = 4; so.enable_cpu_mem_arena = False
s = ort.InferenceSession(f"{D}/aligner-int8.onnx", so)
# golden check of the front end
g = json.load(open(f"{D}/frontend-golden.json"))
f = fe(np.array(g["input"], dtype=np.float32), sampling_rate=16000, return_tensors="np")["input_features"][0]
print("golden max diff", float(np.abs(f - np.array(g["features"] if "features" in g else g["output"])).max()), file=sys.stderr)
print("vocab 0..3", [vocab.get(i) for i in range(4)], file=sys.stderr)
W, C = int(sys.argv[4]) * sr, 2 * sr
out = []
for start in range(0, len(wav), W - 2 * C):
    a = max(0, start - C); seg = wav[a:start + W - C]
    t0 = time.time()
    x = fe(seg, sampling_rate=16000, return_tensors="np")["input_features"]
    lp = s.run(None, {"features": x.astype(np.float32), "attention_mask": np.ones(x.shape[:2], np.int64)})[0][0]
    dt = time.time() - t0
    fps = lp.shape[0] / (len(seg) / sr)
    for i, k in enumerate(lp.argmax(1)):
        t = a / sr + i / fps
        if start / sr <= t < (start + W - 2 * C) / sr: out.append((t, int(k)))
    print(f"window {start/sr:6.1f}s  {len(seg)/sr:4.1f}s audio  {dt:5.2f}s compute", file=sys.stderr)
np.save(sys.argv[3], np.array(out))
prev, line, lt = None, "", 0.0
for t, k in out:
    if k != prev and k != 0:
        line += vocab[k]
    prev = k
    if t - lt >= 2.0:
        print(f"{lt:6.1f}s {line.replace('|', ' ').strip()}"); line, lt = "", t
