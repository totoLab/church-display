// What the operator window measures of a new video: its length and a poster frame. Rejects what this PC's webview
// can't play (codecs differ: see kb/video.md), so nothing unplayable gets into the list.
export function probe(url) {
  const v = document.createElement('video');
  v.crossOrigin = 'anonymous'; // the packaged window is another origin than the core: keep the canvas readable
  v.muted = true;
  v.preload = 'auto';
  return new Promise((ok, fail) => {
    const timer = setTimeout(() => fail(new Error('timeout')), 30000);
    const done = (f, x) => {
      clearTimeout(timer);
      v.onerror = v.onloadedmetadata = v.onseeked = null;
      v.removeAttribute('src'); // let go of the file
      v.load();
      f(x);
    };
    v.onerror = () => done(fail, new Error(v.error?.message || 'error'));
    v.onloadedmetadata = () => {
      // No picture = an audio-only file, or a video codec this PC lacks.
      if (!v.videoWidth || !Number.isFinite(v.duration) || !v.duration) return done(fail, new Error('no picture or length'));
      v.currentTime = Math.min(1, v.duration / 10);
    };
    v.onseeked = () => {
      const k = Math.min(1, 640 / Math.max(v.videoWidth, v.videoHeight));
      const canvas = document.createElement('canvas');
      canvas.width = Math.round(v.videoWidth * k);
      canvas.height = Math.round(v.videoHeight * k);
      canvas.getContext('2d').drawImage(v, 0, 0, canvas.width, canvas.height);
      const duration = v.duration;
      canvas.toBlob((poster) => done(ok, { duration, poster }), 'image/jpeg', 0.82);
    };
    v.src = url;
  });
}
