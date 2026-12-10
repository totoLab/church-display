// Usage: node tools/ui-lint.mjs
// Cheap UI-coherence checks over src/*.svelte: hex colours outside theme.css, and icon-only buttons without aria-label.
// Exit 1 if anything is found. Projector files (Screen, Output) legitimately use fixed colours and are skipped for hex.
import fs from 'node:fs';

const FIXED_COLOUR_OK = new Set(['Screen.svelte', 'Output.svelte']);
let bad = 0;
const report = (f, line, msg) => { console.log(`${f}:${line}: ${msg}`); bad++; };

for (const f of fs.readdirSync('src').filter((f) => f.endsWith('.svelte'))) {
  const src = fs.readFileSync(`src/${f}`, 'utf8');
  const lineOf = (i) => src.slice(0, i).split('\n').length;
  if (!FIXED_COLOUR_OK.has(f))
    for (const m of src.matchAll(/#[0-9a-fA-F]{3,8}\b/g)) {
      const ln = src.split('\n')[lineOf(m.index) - 1];
      if (!/^#(fff|000|ffffff|000000)$/i.test(m[0]) && !/value=|placeholder|href|\/\/ ?lint-ok/.test(ln)) report(f, lineOf(m.index), `hex colour ${m[0]} (use a theme.css token)`);
    }
  for (const m of src.matchAll(/<button\b([^>]*)>([\s\S]*?)<\/button>/g)) {
    const text = m[2].replace(/<Icon\b[^>]*\/>/g, '').replace(/<[^>]+>/g, '').replace(/\{[^}]*\}/g, 'x').trim();
    if (/<Icon\b/.test(m[2]) && !text && !/aria-label/.test(m[1])) report(f, lineOf(m.index), 'icon-only button without aria-label');
  }
}
console.log(bad ? `${bad} finding(s)` : 'ui-lint: clean');
process.exit(bad ? 1 : 0);
