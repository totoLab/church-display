// One live state, owned by the Rust core. Every view is a WebSocket client of it.
// Served over http with a port (Vite dev, or phone hitting the core) → same host.
// Inside a packaged Tauri window (tauri://, http://tauri.localhost) → the local core.
const CORE = location.port ? location.host : '127.0.0.1:7777';
const base = location.port ? '' : 'http://' + CORE;

/** GET a core endpoint. Non-2xx responses resolve to `{ error }` instead of throwing. */
export const api = (path, params) => {
  const qs = params ? '?' + new URLSearchParams(params) : '';
  return fetch(`${base}${path}${qs}`).then((r) => r.json());
};

/** POST JSON (or a Blob, sent as-is) to a core endpoint. Non-2xx responses resolve to `{ error }`. */
export const post = (path, body) =>
  fetch(`${base}${path}`, {
    method: 'POST',
    headers: body instanceof Blob ? {} : { 'content-type': 'application/json' },
    body: body instanceof Blob ? body : JSON.stringify(body),
  }).then(async (r) => (r.ok ? r.json() : { error: (await r.json().catch(() => null))?.error ?? `errore ${r.status}` }));

/** URL of an uploaded image (themes store its SHA-256). */
export const assetUrl = (hash) => (hash ? `${base}/api/assets/${hash}` : '');

export const live = $state({
  kind: '', title: '', subtitle: '', slides: [], index: 0, blank: false, logo: false, phones: 0, connected: false,
  theme: null, song_id: '', library: 0,
});

// The core counts phones by the role they announce.
const role = location.hash === '#/remote' ? 'remote' : 'view';

let ws;
function connect() {
  ws = new WebSocket(`ws://${CORE}/ws?role=${role}`);
  ws.onopen = () => (live.connected = true);
  ws.onmessage = (e) => Object.assign(live, JSON.parse(e.data));
  ws.onclose = () => {
    live.connected = false;
    setTimeout(connect, 1000);
  };
}
connect();

export const send = (msg) => ws?.readyState === 1 && ws.send(JSON.stringify(msg));
