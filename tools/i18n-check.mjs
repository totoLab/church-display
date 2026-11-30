// Usage: node tools/i18n-check.mjs [--list]
// Every Italian key passed to t()/plural() in src/ must have an English entry in src/en.js, and en.js must hold no
// stale keys. Keys are the string literals inside t(…)/plural(…) calls, plus the values on lines marked `// i18n-keys`.
import fs from 'node:fs';
import { EN } from '../src/en.js';

const LIT = /'((?:[^'\\]|\\.)*)'|"((?:[^"\\]|\\.)*)"/g;
const unescape = (s) => s.replace(/\\(.)/g, (_, c) => ({ n: '\n' })[c] ?? c);
const keys = new Set();
for (const f of fs.readdirSync('src').filter((f) => /\.(svelte|js)$/.test(f) && f !== 'en.js')) {
  const src = fs.readFileSync(`src/${f}`, 'utf8');
  // Arguments of each call, with balanced parentheses; the `{ n: … }` vars object holds no literals we use.
  for (const m of src.matchAll(/\b(?:t|plural)\(/g)) {
    let depth = 1, i = m.index + m[0].length, inStr = null;
    const start = i;
    for (; i < src.length && depth; i++) {
      const c = src[i];
      if (inStr) { if (c === '\\') i++; else if (c === inStr) inStr = null; }
      else if (c === "'" || c === '"') inStr = c;
      else if (c === '(') depth++;
      else if (c === ')') depth--;
    }
    const args = src.slice(start, i - 1).replace(/\{\s*\w+:[^}]*\}/g, ''); // drop the vars object
    for (const l of args.matchAll(LIT)) keys.add(unescape(l[1] ?? l[2]));
  }
  for (const line of src.split('\n').filter((l) => l.includes('// i18n-keys'))) {
    for (const l of line.split('//')[0].replace(/('[^']*'|\w+):/g, '').matchAll(LIT)) keys.add(unescape(l[1] ?? l[2]));
  }
}
if (process.argv.includes('--list')) for (const k of keys) console.log(JSON.stringify(k));
const missing = [...keys].filter((k) => !(k in EN));
const stale = Object.keys(EN).filter((k) => !keys.has(k));
for (const k of missing) console.log('missing:', JSON.stringify(k));
for (const k of stale) console.log('stale:  ', JSON.stringify(k));
console.log(`${keys.size} keys, ${missing.length} missing, ${stale.length} stale`);
process.exit(missing.length || stale.length ? 1 : 0);
