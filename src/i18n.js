// UI language. The Italian text in the code is the key; EN maps it to English, and anything missing stays Italian.
// Per device (localStorage): the PC picks in Settings → Generale, a phone follows its browser. '' = follow the system.
// Projected content (lyrics, verses, book names) is never translated: it is in the language of the song or Bible.
import { EN, SERVER, EN_ERRORS } from './en.js';

const KEY = 'churchdisplay-lang';
const stored = () => {
  try { return localStorage.getItem(KEY) ?? ''; } catch { return ''; }
};
/** '' (system), 'it' or 'en': what Settings shows. */
export const choice = stored();
export const lang = choice || (navigator.language?.toLowerCase().startsWith('it') ? 'it' : 'en');
/** For toLocaleString and friends. */
export const locale = lang === 'en' ? 'en-GB' : 'it-IT';
document.documentElement.lang = lang; // screen readers and hyphenation follow the UI language

/** Translate `it`, filling `{name}` placeholders from `vars`. */
export function t(it, vars) {
  const s = (lang === 'en' && EN[it]) || it;
  return vars ? s.replace(/\{(\w+)\}/g, (m, k) => (k in vars ? vars[k] : m)) : s;
}
/** "1 canto" / "3 canti": `one` and `many` are keys with an `{n}` placeholder. */
export const plural = (n, one, many) => t(n === 1 ? one : many, { n: n.toLocaleString(locale) });

/** An error message from the core (always Italian): exact entries first, then the patterns with values in them. */
export function tError(msg) {
  if (lang !== 'en' || !msg) return msg;
  return msg.split('; ').map(tOne).join('; '); // sync joins several problems with '; '
}

function tOne(msg) {
  if (SERVER[msg]) return SERVER[msg];
  for (const [re, en] of EN_ERRORS) if (re.test(msg)) return msg.replace(re, en);
  return msg;
}

/** Save the choice and reload: every string is read once at render, so a reload is the whole switch. */
export function setLang(v) {
  try { v ? localStorage.setItem(KEY, v) : localStorage.removeItem(KEY); } catch {}
  location.reload();
}
