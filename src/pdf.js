// PDF rendering with pdf.js (legacy build: it runs on older WebKitGTK too). Used by the projector and the operator's
// preview, and by the operator window to measure a new file (page count, margins, thumbnails). Phones never load a
// PDF: they get the thumbnails from the core.
import { getDocument, GlobalWorkerOptions, RenderingCancelledException } from 'pdfjs-dist/legacy/build/pdf.mjs';
import workerUrl from 'pdfjs-dist/legacy/build/pdf.worker.min.mjs?url';
import { docFileUrl, pdfFrame } from './live.svelte.js';
import { layout, visible } from './pdfmath.js';

GlobalWorkerOptions.workerSrc = workerUrl;

// Fonts, character maps, colour profiles and decoders ship with the app (see vite.config.js): never fetched from a CDN.
const data = (d) => new URL(`/pdfjs/${d}/`, location.href).href;
const OPTIONS = {
  cMapUrl: data('cmaps'), cMapPacked: true, standardFontDataUrl: data('standard_fonts'), wasmUrl: data('wasm'), iccUrl: data('iccs'),
  isEvalSupported: false, enableXfa: false, disableRange: true, disableStream: true, disableAutoFetch: true,
};

// Open documents, most recent last. A few stay open so going back and forth between two PDFs is instant.
const KEEP = 3;
const open = new Map(); // hash → loading task (closed with its `destroy`)
export function openDoc(hash) {
  let task = open.get(hash);
  if (task) {
    open.delete(hash);
  } else {
    task = getDocument({ ...OPTIONS, url: docFileUrl(hash) });
    task.promise.catch(() => open.get(hash) === task && open.delete(hash)); // a failed load is retried next time
  }
  open.set(hash, task);
  for (const [h, old] of open) {
    if (open.size <= KEEP) break;
    open.delete(h);
    old.destroy();
  }
  return task.promise;
}

/** Page `n` (1-based) with its size at scale 1 (PDF units, rotation applied). */
async function getPage(hash, n) {
  const doc = await openDoc(hash);
  const page = await doc.getPage(Math.min(n, doc.numPages));
  const vp = page.getViewport({ scale: 1 });
  return { page, pw: vp.width, ph: vp.height };
}

// A canvas off the page keeps its pixels until garbage collection; with GPU compositing on an integrated GPU (system
// RAM) that ran a laptop out of memory. Emptying it gives them back at once.
const free = (c) => c && (c.width = c.height = 0);

/**
 * Draw the visible part of a page into a new canvas. Resolves to { canvas, L, rect } (null if the page is off screen),
 * or rejects with RenderingCancelledException when `signal` aborts.
 */
async function render(hash, n, view, crop, W, H, dpr, signal) {
  const { page, pw, ph } = await getPage(hash, n);
  const L = layout(W, H, pw, ph, crop, view);
  const rect = visible(L, W, H);
  const canvas = document.createElement('canvas');
  canvas.width = Math.max(1, Math.round(rect.w * dpr));
  canvas.height = Math.max(1, Math.round(rect.h * dpr));
  if (rect.w && rect.h) {
    const viewport = page.getViewport({ scale: L.s * dpr, offsetX: (L.ox - rect.x) * dpr, offsetY: (L.oy - rect.y) * dpr });
    const task = page.render({ canvas, viewport, annotationMode: 1 }); // 1 = draw annotations' appearance, no form widgets
    const stop = () => task.cancel();
    signal?.addEventListener('abort', stop);
    try {
      await task.promise;
    } catch (e) {
      free(canvas);
      throw e;
    } finally {
      signal?.removeEventListener('abort', stop);
    }
  }
  return { canvas, L, rect };
}

// The projector draws the next page ahead of time, so Next is instant. Keyed by everything the drawing depends on.
const ready = new Map();
const key = (hash, n, v, crop, W, H, dpr) => JSON.stringify([hash, n, v.fit, v.zoom, v.cx, v.cy, v.trim, v.trim ? crop : 0, W, H, dpr]);
export async function prerender(hash, n, view, crop, W, H) {
  const dpr = devicePixelRatio || 1;
  const k = key(hash, n, view, crop, W, H, dpr);
  if (ready.has(k)) return;
  try {
    const r = await render(hash, n, view, crop, W, H, dpr);
    ready.set(k, r);
    while (ready.size > 2) {
      const [old, drawn] = ready.entries().next().value;
      ready.delete(old);
      free(drawn?.canvas); // never shown: only `set` takes a drawing out of `ready`
    }
  } catch {}
}

/**
 * One page drawn into `el` (an absolutely positioned box filling the screen). Call `set` whenever anything changes:
 * the page answers at once with a CSS transform of what is already drawn, then redraws sharp at the new framing.
 */
export class PageView {
  constructor(el, report = false) {
    this.el = el;
    this.report = report;
    this.shown = null; // { canvas, L, rect } on screen
    this.want = null;
    this.abort = null;
    this.timer = 0;
  }

  set(hash, n, view, crop, W, H) {
    if (!W || !H || !hash) return;
    const dpr = devicePixelRatio || 1;
    const want = { hash, n, view: { ...view }, crop, W, H, dpr };
    // The live state comes in whole on every change (a phone connecting too): skip when nothing here moved.
    if (this.want && JSON.stringify(want) === JSON.stringify(this.want)) return;
    const same = this.want && this.want.hash === hash && this.want.n === n;
    this.want = want;
    const k = key(hash, n, view, crop, W, H, dpr);
    const hit = ready.get(k);
    if (hit) {
      ready.delete(k); // a canvas can only be on screen once
      return this.show(hit, want);
    }
    if (same && this.shown) {
      this.morph(want);
      clearTimeout(this.timer);
      this.timer = setTimeout(() => this.draw(want), 90); // let a wheel or a drag settle first
    } else {
      this.draw(want);
    }
  }

  // Move and scale what is on screen to where the new framing puts it (no redraw: instant, a little soft until `draw`).
  morph(w) {
    const { canvas, L, rect } = this.shown;
    getPage(w.hash, w.n).then(({ pw, ph }) => {
      if (this.want !== w || this.shown?.canvas !== canvas) return;
      const L2 = layout(w.W, w.H, pw, ph, w.crop, w.view);
      const k = L2.s / L.s;
      const tx = L2.ox + (rect.x - L.ox) * k - rect.x;
      const ty = L2.oy + (rect.y - L.oy) * k - rect.y;
      canvas.style.transform = `translate(${tx}px, ${ty}px) scale(${k})`;
      if (this.report) pdfFrame.current = { L: L2, W: w.W, H: w.H };
    });
  }

  async draw(w) {
    this.abort?.abort();
    const ctl = (this.abort = new AbortController());
    try {
      const r = await render(w.hash, w.n, w.view, w.crop, w.W, w.H, w.dpr, ctl.signal);
      if (this.want === w) this.show(r, w);
      else free(r.canvas);
    } catch (e) {
      if (!(e instanceof RenderingCancelledException)) console.warn('pdf:', e?.message ?? e);
    }
  }

  show(r, w) {
    clearTimeout(this.timer);
    this.abort?.abort();
    const c = r.canvas;
    Object.assign(c.style, { position: 'absolute', left: `${r.rect.x}px`, top: `${r.rect.y}px`, width: `${r.rect.w}px`, height: `${r.rect.h}px`, transformOrigin: '0 0', transform: '' });
    if (this.shown?.canvas !== c) {
      this.el.replaceChildren(c);
      free(this.shown?.canvas);
    }
    this.shown = r;
    if (this.report) pdfFrame.current = { L: r.L, W: w.W, H: w.H };
  }

  destroy() {
    clearTimeout(this.timer);
    this.abort?.abort();
    this.want = null;
    free(this.shown?.canvas);
    this.shown = null;
  }
}

/**
 * Measure a new file: page count, the box with ink on each page (for "trim margins") and a thumbnail per page.
 * `onpage(n, jpeg, pages)` gets each thumbnail as it is ready. Runs page by page, so a long file never freezes the window.
 */
export async function analyze(bytes, onpage) {
  const task = getDocument({ ...OPTIONS, data: bytes });
  const doc = await task.promise;
  const crops = [];
  try {
    for (let n = 1; n <= doc.numPages; n++) {
      const page = await doc.getPage(n);
      const vp1 = page.getViewport({ scale: 1 });
      // 640 px wide so the text of a page stays readable in the page list (2–3× phone screens), never taller than 640.
      const scale = Math.min(640 / vp1.width, 640 / vp1.height);
      const viewport = page.getViewport({ scale });
      const canvas = document.createElement('canvas');
      canvas.width = Math.round(viewport.width);
      canvas.height = Math.round(viewport.height);
      await page.render({ canvas, viewport, annotationMode: 1 }).promise;
      crops.push(inkBox(canvas));
      const jpeg = await new Promise((ok) => canvas.toBlob(ok, 'image/jpeg', 0.82));
      free(canvas);
      await onpage(n, jpeg, doc.numPages);
      page.cleanup();
    }
    return { pages: doc.numPages, crops };
  } finally {
    task.destroy();
  }
}

/**
 * The box with ink on it, as fractions of the page [x0, y0, x1, y1], padded a little. The paper colour is taken from
 * the corners (white on most files, but a coloured page works too). Nothing to trim → the whole page.
 */
function inkBox(canvas) {
  const { width: w, height: h } = canvas;
  const px = canvas.getContext('2d', { willReadFrequently: true }).getImageData(0, 0, w, h).data;
  const at = (x, y) => (y * w + x) * 4;
  const corners = [at(0, 0), at(w - 1, 0), at(0, h - 1), at(w - 1, h - 1)];
  const paper = [0, 1, 2].map((c) => corners.map((i) => px[i + c]).sort((a, b) => a - b)[1]); // 2nd lowest: ignores one inked corner
  let x0 = w, y0 = h, x1 = -1, y1 = -1;
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const i = at(x, y);
      if (Math.abs(px[i] - paper[0]) + Math.abs(px[i + 1] - paper[1]) + Math.abs(px[i + 2] - paper[2]) > 60) {
        if (x < x0) x0 = x;
        if (x > x1) x1 = x;
        if (y < y0) y0 = y;
        if (y > y1) y1 = y;
      }
    }
  }
  if (x1 < 0) return [0, 0, 1, 1];
  const pad = 0.02;
  const box = [Math.max(0, x0 / w - pad), Math.max(0, y0 / h - pad), Math.min(1, (x1 + 1) / w + pad), Math.min(1, (y1 + 1) / h + pad)];
  // Less than 3% to gain on both axes: not worth a different framing.
  return box[2] - box[0] > 0.97 && box[3] - box[1] > 0.97 ? [0, 0, 1, 1] : box.map((v) => Math.round(v * 1000) / 1000);
}
