// Preferences of this PC only (localStorage), never synced: each operator machine keeps its own.
const KEY = 'churchdisplay-prefs';
const DEFAULTS = {
  settingsAutosave: true, // Settings save each change at once; off = they wait for Salva (Ctrl S)
  songAutosave: false, // the song editor saves by itself a moment after typing stops
  railSide: 'left', // phone/tablet held sideways: where the tab rail goes (left | right)
  controlsSide: 'right', // …and the live controls column
  uprightControls: 'bottom', // tablet held upright: live controls below (bottom) or in a side column (left | right)
  preview: false, // a click on a song or verse only previews it in the middle column; a second step puts it on air
};

let stored = {};
try { stored = JSON.parse(localStorage.getItem(KEY)) ?? {}; } catch {}

export const prefs = $state({ ...DEFAULTS, ...stored });

export function setPref(k, v) {
  prefs[k] = v;
  try { localStorage.setItem(KEY, JSON.stringify(prefs)); } catch {}
}
