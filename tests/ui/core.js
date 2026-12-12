// Talk to the throwaway core straight (not through the page): seed data, read the live state, reset settings.
import { CORE_PORT } from '../../playwright.config.js';

export const CORE = `http://127.0.0.1:${CORE_PORT}`;

export async function api(path, body) {
  const raw = body instanceof Uint8Array; // a file (image upload): sent as it is
  const r = await fetch(CORE + path, body === undefined ? {} : { method: 'POST', headers: raw ? {} : { 'content-type': 'application/json' }, body: raw || typeof body === 'string' ? body : JSON.stringify(body) });
  return r.json();
}

/** The live state as the core has it right now. */
export const state = () => new Promise((res, rej) => {
  const w = new WebSocket(`ws://127.0.0.1:${CORE_PORT}/ws?role=view`);
  w.onmessage = (e) => (w.close(), res(JSON.parse(e.data)));
  w.onerror = rej;
});

/** Send a live command, as the operator or a phone would. */
export const send = (cmd) => new Promise((res) => {
  const w = new WebSocket(`ws://127.0.0.1:${CORE_PORT}/ws?role=view`);
  let n = 0;
  w.onmessage = () => ++n === 2 && (w.close(), res()); // the first message is the state before the command
  w.onopen = () => w.send(JSON.stringify(cmd));
  setTimeout(() => (w.close(), res()), 1000);
});

/** Change settings the way Settings does (with the base it started from). */
export async function setSettings(change) {
  const { settings } = await api('/api/settings');
  return api('/api/settings', { settings: { ...settings, ...change(settings) }, base: settings });
}

export const songId = async (title) => (await api(`/api/songs?q=${encodeURIComponent(title)}`)).find((s) => s.title === title)?.id;

/** Expand the test songbook in the song list (under `root`). */
export async function openBook(page, root = '.left') {
  const head = page.locator(`${root} button.head`, { hasText: 'Raccolta UI' });
  if ((await head.getAttribute('aria-expanded')) !== 'true') await head.click();
}
