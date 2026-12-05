// What the operator window measures of a new video: its length and a poster frame. Rejects what this PC's webview
// can't play (codecs differ: see kb/video.md), so nothing unplayable gets into the list.
export function probe(url) {
  const v = document.createElement('video');
  v.crossOrigin = 'anonymous'; // the packaged window is another origin than the core: keep the canvas readable
  v.muted = true;
  v.preload = 'auto';
  // In the page, though unseen: WebKitGTK draws a detached <video> on a canvas as solid black.
  v.style.cssText = 'position:fixed;left:0;top:0;width:2px;height:2px;opacity:0;pointer-events:none';
  document.body.append(v);
  return new Promise((ok, fail) => {
    const timer = setTimeout(() => fail(new Error('timeout')), 30000);
    const done = (f, x) => {
      clearTimeout(timer);
      v.onerror = v.onloadedmetadata = v.onseeked = null;
      v.removeAttribute('src'); // let go of the file
      v.load();
      v.remove();
      f(x);
    };
    v.onerror = () => done(fail, new Error(v.error?.message || 'error'));
    v.onloadedmetadata = () => {
      // No picture = an audio-only file, or a video codec this PC lacks.
      if (!v.videoWidth || !Number.isFinite(v.duration) || !v.duration) return done(fail, new Error('no picture or length'));
      v.currentTime = v.duration / 10; // past the intro: many videos open on black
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
