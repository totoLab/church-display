// Inter ships with the app (OFL-1.1) so every PC, phone and the projector use the same face, offline too.
import '@fontsource-variable/inter/wght.css';
import './theme.css';
import { mount } from 'svelte';
import Operator from './Operator.svelte';
import Output from './Output.svelte';
import Remote from './Remote.svelte';

// An explicit hash wins. Without one, the Tauri window is the operator, and a browser on a
// touch device is a phone: QR scanners and hand-typed addresses often lose the `#/remote` part.
const views = { '#/output': Output, '#/remote': Remote, '#/operator': Operator };
const inTauri = '__TAURI_INTERNALS__' in window;
const touch = matchMedia('(pointer: coarse)').matches;
const view = views[location.hash] ?? (!inTauri && touch ? Remote : Operator);
mount(view, { target: document.getElementById('app') });

// Changing the hash by hand only re-renders on reload; do it for the user.
addEventListener('hashchange', () => location.reload());
