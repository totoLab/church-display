// Inter ships with the app (OFL-1.1) so every PC, phone and the projector use the same face, offline too.
import '@fontsource-variable/inter/wght.css';
import './theme.css';
import { mount } from 'svelte';
import Operator from './Operator.svelte';
import Output from './Output.svelte';
import Remote from './Remote.svelte';
import { forwardErrors } from './log.js';

// An explicit hash wins. Without one, the Tauri window is the operator, and a browser on a
// touch device is a phone: QR scanners and hand-typed addresses often lose the `#/remote` part.
const views = { '#/output': Output, '#/remote': Remote, '#/operator': Operator };
const inTauri = '__TAURI_INTERNALS__' in window;
const touch = matchMedia('(pointer: coarse)').matches;
const view = views[location.hash] ?? (!inTauri && touch ? Remote : Operator);
// The PC's own windows send their errors to the core's log; a phone's stay on the phone (the log is PC only).
if (view !== Remote) forwardErrors(view === Output ? 'output' : 'operator');
mount(view, { target: document.getElementById('app') });

// Changing the hash by hand only re-renders on reload; do it for the user.
addEventListener('hashchange', () => location.reload());

// Real scrollbar width for `.scrolls.flush` (theme.css): 0 with overlay scrollbars, ~10px with thin classic ones.
const probe = document.body.appendChild(document.createElement('div'));
probe.style.cssText = 'position:absolute;visibility:hidden;width:100px;height:100px;overflow:scroll';
document.documentElement.style.setProperty('--sbw', `${probe.offsetWidth - probe.clientWidth}px`);
probe.remove();
