import { t, tError, locale } from './i18n.js';
import { FITS, ZOOM_STEP, resetView, zoomed, panned } from './pdfmath.js';

// One live state, owned by the Rust core. Every view is a WebSocket client of it.
// Served over http with a port (Vite dev, or phone hitting the core) → same host.
// Inside a packaged Tauri window (tauri://, http://tauri.localhost) → the local core.
const CORE = location.port ? location.host : '127.0.0.1:7777';
const base = location.port ? '' : 'http://' + CORE;

/** GET a core endpoint. Non-2xx responses resolve to `{ error }` instead of throwing. */
export const api = (path, params) => {
  const qs = params ? '?' + new URLSearchParams(params) : '';
  return fetch(`${base}${path}${qs}`).then((r) => r.json()).then(tr);
};

/** POST JSON (or a Blob or string, sent as-is) to a core endpoint. Non-2xx responses resolve to `{ error }`. */
export const post = (path, body) =>
  fetch(`${base}${path}`, {
    method: 'POST',
    headers: body instanceof Blob || typeof body === 'string' ? {} : { 'content-type': 'application/json' },
    body: body instanceof Blob || typeof body === 'string' ? body : JSON.stringify(body),
  }).then(async (r) => (r.ok ? r.json() : { error: (await r.json().catch(() => null))?.error ?? t('errore {n}', { n: r.status }) })).then(tr);

// Errors come from the core in Italian; show them in the UI language.
const tr = (j) => (j?.error ? { ...j, error: tError(j.error) } : j);

/** URL of an uploaded image (themes store its SHA-256). */
export const assetUrl = (hash) => (hash ? `${base}/api/assets/${hash}` : '');
/** A document's file on this PC (only the projector and the operator load it) and its thumbnails (1-based: PDF pages, a video's poster; phones too). */
export const docFileUrl = (hash) => `${base}/api/docs/${hash}/file`;
export const thumbUrl = (hash, page) => `${base}/api/docs/${hash}/thumb/${page}`;

export const live = $state({
  kind: '', title: '', subtitle: '', slides: [], index: 0, blank: false, logo: false, phones: 0, ip: '', remote_off: false, connected: false,
  theme: null, logos: [], active_logo: '', logo_bg: null, song_id: '', library: 0, docs: 0, pdf: null, video: null, videoAt: 0, preview: false, sync: { folder: '', state: 'off', message: '', last: 0, progress: null, busy: '', backup_error: '', away: [], away_count: 0 },
  update: { auto: true, version: '', notes: '', progress: null },
});

/** The "offline for a long time" question, put off with «Decidi dopo» (until the header status is clicked). */
export const awayPrompt = $state({ later: false });

/**
 * Sync progress as shown, so the status doesn't flicker: only a round longer than a second appears, and then it stays
 * for at least a second. `live.sync` is the real state.
 */
export const syncShown = $state({ progress: null });
const SHOW_AFTER = 1000, SHOW_FOR = 1000;
let latest, shownAt = 0, syncTimer;
function showSync(p) {
  latest = p ?? latest;
  if (p != null && shownAt) {
    clearTimeout(syncTimer); // a new round while the last one is still up
    syncTimer = 0;
    syncShown.progress = p;
  } else if (p != null) {
    syncTimer ||= setTimeout(() => {
      syncTimer = 0;
      shownAt = performance.now();
      syncShown.progress = latest;
    }, SHOW_AFTER);
  } else if (shownAt) {
    syncTimer ||= setTimeout(() => {
      syncTimer = shownAt = 0;
      syncShown.progress = null;
    }, shownAt + SHOW_FOR - performance.now());
  } else {
    clearTimeout(syncTimer); // over before it showed
    syncTimer = 0;
  }
}

/** «Sincronizza ora»: the click shows at once, then the round's own progress takes over. */
export function syncNow() {
  clearTimeout(syncTimer);
  syncTimer = 0;
  shownAt = performance.now();
  latest = syncShown.progress = 0;
  showSync(null); // hidden again after SHOW_FOR unless a round reports progress
  return post('/api/sync/now', {});
}

/** One line for the sync status (header and Settings). */
export function syncText(s) {
  if (!s.folder) return t('Sincronizzazione spenta');
  if (syncShown.progress != null) return t('Sincronizzazione in corso… {n}%', { n: syncShown.progress });
  if (s.state === 'error') return t('Non sincronizzato: {why}', { why: tError(s.message) });
  if (s.state === 'away') return t('Sincronizzazione in pausa: questo PC ha modifiche mai inviate');
  if (!s.last) return t('Sincronizzazione in corso…');
  const done = t('Sincronizzato alle {time}', { time: new Date(s.last).toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit' }) });
  return s.message ? `${done} · ${tError(s.message)}` : done; // some files held back: see the sync log
}

// ---- preview (Settings → Generale, per PC; the phones follow the PC) ----
/**
 * A song ({ song }), Bible chapter ({ book, chapter, verse }) or document ({ doc }) laid out off air:
 * { kind, title, subtitle, slides, index, song_id, book, chapter, hash }; null if it is already on air or not found.
 */
export async function loadPreview(params) {
  const r = await api('/api/preview', params);
  if (r.error) return null;
  return isOnAir(r) ? null : r;
}
/**
 * Preview `p` laid out again after the library changed (a song edited or deleted, another Bible made active), on the
 * slide picked; null if it is gone or now on air. Documents are not in the library: `p` itself.
 */
export async function reloadPreview(p) {
  if (p.kind === 'pdf' || p.kind === 'video') return p;
  const r = await loadPreview(p.kind === 'song' ? { song: p.song_id } : { book: p.book, chapter: p.chapter, verse: p.index + 1 });
  return r && { ...r, index: Math.min(p.index, r.slides.length - 1) };
}
/** Whether the song, chapter or PDF of preview `p` is the one on air. */
export const isOnAir = (p) => live.kind === p.kind && (p.kind === 'song' ? live.song_id === p.song_id : p.kind === 'pdf' || p.kind === 'video' ? (live.pdf ?? live.video)?.hash === p.hash : live.title === p.title && live.subtitle === p.subtitle);
/** Label of the button that closes a preview, by what is on air. */
export const backText = () => (live.kind === 'bible' ? t('Versetto in onda') : live.kind === 'pdf' || live.kind === 'video' ? t('Documento in onda') : t('Canto in onda'));
/** Put preview `p` on air at slide `i` (default: the one picked). */
export function showPreview(p, i = p.index) {
  if (p.kind === 'song') send({ cmd: 'show_song', id: p.song_id, index: i });
  else if (p.kind === 'pdf' || p.kind === 'video') send({ cmd: 'show_doc', hash: p.hash, page: i });
  else send({ cmd: 'show_verse', book: p.book, chapter: p.chapter, verse: i + 1 });
}

// The core counts phones by the role they announce.
const role = location.hash === '#/remote' ? 'remote' : 'view';

let ws, lostAt = 0;
const seen = {};
function connect() {
  ws = new WebSocket(`ws://${CORE}/ws?role=${role}`);
  ws.onopen = () => {
    live.connected = true;
    // On the PC this goes to the log (src/log.js): a core that went away mid-service is worth knowing about.
    if (lostAt) console.warn(`connection to the core back after ${Math.round((performance.now() - lostAt) / 1000)} s`);
    lostAt = 0;
  };
  // Assign only the fields whose JSON changed: a new object per message would re-run everything that reads `slides` or
  // `pdf` (and restart the projector's PDF prerender timer) on every sync-progress broadcast.
  ws.onmessage = (e) => {
    const m = JSON.parse(e.data);
    for (const k in m) {
      const s = JSON.stringify(m[k]);
      if (seen[k] !== s) ((seen[k] = s), (live[k] = m[k]));
    }
    live.videoAt = performance.now();
    showSync(live.sync.progress);
  };
  ws.onclose = () => {
    live.connected = false;
    lostAt ||= performance.now(); // the first failure counts, not each retry
    setTimeout(connect, 1000);
  };
}
connect();

export const send = (msg) => {
  if (msg.cmd?.startsWith('show_')) switchedFrom = null; // something went on air: the switch stands
  return ws?.readyState === 1 && ws.send(JSON.stringify(msg));
};

// ---- a Bible switch made on this device with preview on: undone if the preview is left without going on air ----
// Only this device's own switches: one that came by sync or from another device is never undone (no ping-pong).
let switchedFrom = null; // translation on air when the first such switch was made
/** Switch the active Bible; `keep` (preview on): the verse on air keeps its translation until a slide goes on air. */
export function useBible(translation, keep) {
  if (keep && live.kind === 'bible') switchedFrom ??= live.subtitle;
  if (translation === switchedFrom) switchedFrom = null;
  return post('/api/bibles/use', { translation, keep_air: keep });
}
/** The preview was left without going on air (Esc, «… in onda», the In onda tab): undo this device's Bible switch. */
export function leftPreview() {
  const back = switchedFrom;
  switchedFrom = null;
  if (back && live.kind === 'bible' && live.subtitle === back) post('/api/bibles/use', { translation: back, keep_air: true });
}

// ---- PDF on air: zoom, pan, layout. The view lives in the core's state, so every screen follows. ----
// `frame` is what the live view on this device last drew ({ L, W, H }, see pdf.js); without one (a phone) zoom keeps the
// centre and pan isn't offered.
export const pdfFrame = $state({ current: null });
/** The page on air is bigger than the live frame here, so dragging it moves something. */
export const pdfPannable = () => {
  const f = pdfFrame.current;
  return !!f && (f.L.cw > f.W + 1 || f.L.ch > f.H + 1);
};
/** What Screen needs to draw the PDF page on air (null when something else is on air). */
export const livePdf = () => (live.kind === 'pdf' && live.pdf ? { ...live.pdf, page: live.index + 1 } : null);
const view = (v) => send({ cmd: 'pdf_view', ...v });
/** Zoom by `k` (> 1 in, < 1 out) about the screen point (X, Y) of the live frame, or its centre. */
export function pdfZoom(k, X, Y) {
  if (live.pdf) view(zoomed(live.pdf, k, pdfFrame.current, X, Y));
}
export const pdfZoomIn = () => pdfZoom(ZOOM_STEP);
export const pdfZoomOut = () => pdfZoom(1 / ZOOM_STEP);
/** Back to the whole page in the current layout. */
export const pdfReset = () => live.pdf && view(resetView(live.pdf.fit));
export const pdfFit = (fit) => view({ fit });
export const pdfNextFit = () => live.pdf && view({ fit: FITS[(FITS.indexOf(live.pdf.fit) + 1) % FITS.length] });
export const pdfTrim = () => live.pdf && view({ trim: !live.pdf.trim });
/** Move the page by (dx, dy) px of the live frame. */
export function pdfPan(dx, dy) {
  if (live.pdf && pdfFrame.current) view(panned(pdfFrame.current, dx, dy));
}

// ---- video on air: the core holds the position (as of when it sent it); every screen counts on from there ----
let now = $state(0);
setInterval(() => (now = performance.now()), 250);
/** Seconds into the video on air, ticking while it plays. */
export function videoPos() {
  const v = live.video;
  if (!v) return 0;
  return Math.min(v.duration, v.pos + (v.playing ? Math.max(0, now - live.videoAt) / 1000 : 0));
}
/** How far through what is on air, 0–1 (the progress line). */
export const progress = () => (live.video ? videoPos() / live.video.duration : (live.index + 1) / live.slides.length);
/** 75 → "1:15". */
export const clock = (s) => {
  const n = Math.floor(s);
  const mm = Math.floor(n / 60) % 60, ss = String(n % 60).padStart(2, '0');
  return n >= 3600 ? `${Math.floor(n / 3600)}:${String(mm).padStart(2, '0')}:${ss}` : `${mm}:${ss}`;
};
export const videoToggle = () => live.video && send({ cmd: 'video', play: !live.video.playing || videoPos() >= live.video.duration });
export const videoSeek = (pos) => send({ cmd: 'video', pos: Math.max(0, pos) });

// ---- keys that drive what is on air: the operator and the projector window share them ----
const CHORUS = /^(rit|coro|chorus|refrain)/i;
/** Next chorus after the slide on air, wrapping round; -1 if the song has none. */
function chorusAfter() {
  const n = live.slides.length;
  for (let k = 1; k <= n; k++) {
    const i = (live.index + k) % n;
    if (CHORUS.test(live.slides[i].label)) return i;
  }
  return -1;
}
/** App shortcuts are Alt+key, leaving Ctrl to text editing. Not AltGr, which Windows reports as Ctrl+Alt. */
export const isMod = (e) => e.altKey && !e.ctrlKey && !e.metaKey;

/**
 * Handle a live key (slides, blank, logo). Returns true if it was one, after sending the command.
 * → ↓ PgDn Space: next · ← ↑ PgUp: previous · Home/End: first/last · 1–9: verse S1–S9 · R: chorus · B or .: blank · L: logo.
 * PDF on air: + / -: zoom · 0: whole page · F: next layout · M: trim margins · Shift + arrows: move the page.
 * Video on air: Space: play/pause · ← / →: −/+ 5 s · Home: back to the start.
 * Keys with Ctrl/Alt/Cmd are left alone (Ctrl B must not blank the screen).
 */
export function liveKey(e) {
  if (e.ctrlKey || e.metaKey || e.altKey) return false;
  const k = e.key.length === 1 ? e.key.toLowerCase() : e.key;
  const last = live.slides.length - 1;
  let msg = null;
  if (live.kind === 'pdf' && live.pdf && pdfKey(e, k)) return e.preventDefault(), true;
  if (live.kind === 'video' && live.video && videoKey(k)) return e.preventDefault(), true;
  if (['ArrowDown', 'ArrowRight', 'PageDown', ' '].includes(k)) msg = { cmd: 'next' };
  else if (['ArrowUp', 'ArrowLeft', 'PageUp'].includes(k)) msg = { cmd: 'prev' };
  else if (k === 'Home' && last >= 0) msg = { cmd: 'goto', index: 0 };
  else if (k === 'End' && last >= 0) msg = { cmd: 'goto', index: last };
  else if (k === 'b' || k === '.') msg = { cmd: 'blank' };
  else if (k === 'l') msg = { cmd: 'logo' };
  else if (k === 'r' && live.kind === 'song') {
    const i = chorusAfter();
    if (i >= 0) msg = { cmd: 'goto', index: i };
  } else if (/^[1-9]$/.test(k) && live.kind === 'song') {
    const i = live.slides.findIndex((s) => s.label === 'S' + k);
    if (i >= 0) msg = { cmd: 'goto', index: i };
  }
  if (!msg) return false;
  e.preventDefault();
  send(msg);
  return true;
}

function videoKey(k) {
  if (k === ' ') return videoToggle(), true;
  if (k === 'ArrowLeft') return videoSeek(videoPos() - 5), true;
  if (k === 'ArrowRight') return videoSeek(videoPos() + 5), true;
  if (k === 'Home') return videoSeek(0), true;
  return false;
}

// Shift + arrow moves the page a fifth of the screen; Shift + Page Up/Down a whole screen (reading down a page).
function pdfKey(e, k) {
  const f = pdfFrame.current;
  const step = f ? f.H / 5 : 0;
  const pan = { ArrowUp: [0, step], ArrowDown: [0, -step], ArrowLeft: [step, 0], ArrowRight: [-step, 0], PageUp: [0, step * 4], PageDown: [0, -step * 4] }[k];
  if (e.shiftKey && pan) return f && pdfPan(...pan), true;
  if (k === '+' || k === '=') return pdfZoomIn(), true;
  if (k === '-' || k === '_') return pdfZoomOut(), true;
  if (k === '0') return pdfReset(), true;
  if (k === 'f') return pdfNextFit(), true;
  if (k === 'm') return pdfTrim(), true;
  return false;
}

// Perf runner (tools/perf): a build made with VITE_PERF=1 hands the live state to its test page. Compiled out otherwise.
if (import.meta.env.VITE_PERF) window.cdPerf = { live, send, api, post };
