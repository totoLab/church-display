// Usage: BASE=http://localhost:1421 node tools/ui-matrix.mjs [outdir]   (default /tmp/ui-matrix)
// Shoots every main view at several sizes, light + dark, into outdir and writes index.html as a contact sheet.
// Point BASE at a throwaway instance (kb/debugging.md §2b), never the live one. The UI language follows the browser (headless Chromium = English).
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
const BASE = process.env.BASE || 'http://localhost:1421';
const out = process.argv[2] || '/tmp/ui-matrix';
fs.mkdirSync(out, { recursive: true });
const PC = [[960, 600], [1440, 900], [1920, 1080]];
const PHONE = [[390, 844], [844, 390]], TABLET = [[820, 1180], [1180, 820]];
const jobs = [];
for (const [w, h] of PC) {
  jobs.push(['op-canti', '#/operator', w, h, []], ['op-bibbia', '#/operator', w, h, ['click:Bibbia']],
    ['op-settings', '#/operator', w, h, ['click:Impostazioni']], ['op-help', '#/operator', w, h, ['type:?']]);
}
for (const [w, h] of [...PHONE, ...TABLET]) jobs.push(['remote', '#/remote', w, h, []]);
jobs.push(['projector', '#/output', 1920, 1080, []]);
const shots = [];
for (const [name, hash, w, h, steps] of jobs)
  for (const dark of [0, 1]) {
    const file = `${name}-${w}x${h}-${dark ? 'dark' : 'light'}.png`;
    try {
      execFileSync('node', ['tools/ui-shot.mjs', `${BASE}/${hash}`, w, h, `${out}/${file}`, ...steps],
        { env: { ...process.env, ...(dark ? { DARK: '1' } : {}), ...(name === 'remote' ? { TOUCH: '1' } : {}) }, stdio: 'ignore', timeout: 30000 });
      shots.push(file);
    } catch { console.log('FAILED', file); }
  }
fs.writeFileSync(`${out}/index.html`, `<body style="font:12px sans-serif;background:#888"><style>figure{display:inline-block;margin:6px}img{max-width:460px;display:block}</style>${shots.map((f) => `<figure><img src="${f}"><figcaption>${f}</figcaption></figure>`).join('')}`);
console.log(`${shots.length} shots → ${out}/index.html`);
