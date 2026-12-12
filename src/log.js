// This PC's windows (operator, projector) send their own errors to the core's log file: a release build has no
// devtools, so a PDF that won't draw or a script error would otherwise leave no trace. Phones don't (the log is PC only).
import { post } from './live.svelte.js';

const seen = new Set();
const MAX = 100; // ponytail: per page load; an error in a render loop would otherwise fill the 1 MB log in minutes

/** Send one line to the log; the same message (first line: stacks vary) is sent once per page load. */
export function report(view, level, msg) {
  const key = level + msg.split('\n')[0];
  if (seen.has(key) || seen.size >= MAX) return;
  seen.add(key);
  // Never through console or a rejected promise: that would report the report.
  post('/api/log/client', { view, level, msg }).catch(() => {});
}

// Chromium's stack starts with «Name: message», WebKit's is only the frames.
const errText = (x) => (x.stack?.includes(x.message) ? x.stack : `${x.name}: ${x.message}${x.stack ? `\n${x.stack}` : ''}`);
const text = (x) => (x instanceof Error ? errText(x) : typeof x === 'string' ? x : JSON.stringify(x) ?? String(x));

// `console.warn('%cbold', 'font-weight: bold')`: drop the %c markers and the CSS they take (Svelte's own warnings do this).
const plain = ([first, ...rest]) => {
  if (typeof first !== 'string' || !first.includes('%c')) return [first, ...rest];
  return [first.replaceAll('%c', ''), ...rest.slice(first.split('%c').length - 1)];
};

/** Catch uncaught errors, failed promises and console.error/warn of this window. */
export function forwardErrors(view) {
  addEventListener('error', (e) => report(view, 'error', e.error ? text(e.error) : `${e.message} (${e.filename}:${e.lineno})`));
  addEventListener('unhandledrejection', (e) => report(view, 'error', text(e.reason)));
  for (const [name, level] of [['error', 'error'], ['warn', 'warn']]) {
    const orig = console[name].bind(console);
    console[name] = (...args) => (orig(...args), report(view, level, plain(args).map(text).join(' ')));
  }
}
