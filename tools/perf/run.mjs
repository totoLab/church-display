// Performance run on this PC, synthetic data only: `node tools/perf/run.mjs` (see kb/perf-handoff.md). Linux only.
// Never touches the real library: a throwaway core on :7790 with its own data folder.
import { spawn, spawnSync, execSync } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import { createHash } from 'node:crypto';
import path from 'node:path';

const ROOT = path.resolve(import.meta.dirname, '../..');
const CACHE = path.join(os.homedir(), '.cache/churchdisplay-perf'); // generated media, reused by the next run
const WORK = fs.mkdtempSync(path.join(CACHE.replace(/[^/]+$/, ''), 'cd-perf-run-'));
const CORE = 'http://127.0.0.1:7790', SINKPORT = 7791;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const until = async (f) => { for (let i = 0; i < 600 && !f(); i++) await sleep(100); };
const report = [];
const say = (s) => (console.log(s), report.push(s));
// The limits of CLAUDE.md (Requirements → Performance). Every `check` is one PASS/FAIL line; any FAIL = exit code 1.
const LIMITS = {
  click: ['<=', 150, 'ms'], search: ['<=', 300, 'ms'], fadeFrames: ['>=', 12, 'frames'], fadeGap: ['<=', 100, 'ms'],
  pdfFirst: ['<=', 3000, 'ms'], pdfNext: ['<=', 1000, 'ms'], videoStart: ['<=', 1000, 'ms'], videoClock: ['>=', 9.5, 's of 10'],
  memory: ['<=', 2560, 'MiB'], start: ['<=', 10000, 'ms'], finished: ['>=', 1, ''],
};
const verdicts = [];
const check = (key, value, name) => {
  const [op, limit, unit] = LIMITS[key], v = +value;
  const ok = op === '<=' ? v <= limit : v >= limit; // NaN (a timed out sample) fails both
  const line = `${ok ? 'PASS' : 'FAIL'} ${name}: ${Number.isNaN(v) ? 'no answer' : +v.toFixed(1)} (limit ${op} ${limit} ${unit})`;
  verdicts.push(line);
  say(line);
};
// Resident memory of a process without its shared pages (PSS), MiB.
const pss = (pid) => { try { return +fs.readFileSync(`/proc/${pid}/smaps_rollup`, 'utf8').match(/^Pss:\s+(\d+)/m)[1] / 1024; } catch { return NaN; } };
const kids = [];
const start = (cmd, args, env = {}, log = 'log') => {
  const fd = fs.openSync(path.join(WORK, log), 'a');
  const p = spawn(cmd, args, { cwd: ROOT, env: { ...process.env, ...env }, stdio: ['ignore', fd, fd], detached: true });
  kids.push(p);
  return p;
};
const stop = (p) => { try { process.kill(-p.pid); } catch {} };
process.on('exit', () => kids.forEach(stop));
process.on('SIGINT', () => process.exit(1));

for (const c of ['cargo', 'ffmpeg', 'magick', 'qpdf', 'sqlite3', 'python3', 'systemd-run'])
  if (spawnSync('which', [c]).status) throw new Error(`missing command: ${c}`);
for (const port of [7790, 7791])
  if (execSync('ss -ltn').toString().match(new RegExp(`:${port}\\b`))) throw new Error(`port ${port} is in use`);

// ---- media ----
fs.mkdirSync(CACHE, { recursive: true });
const make = (name, fn) => {
  const f = path.join(CACHE, name);
  if (!fs.existsSync(f)) { console.log(`generating ${name}…`); const tmp = path.join(CACHE, `tmp-${name}`); fn(tmp); fs.renameSync(tmp, f); }
  return f;
};
const sh = (cmd) => execSync(cmd, { stdio: ['ignore', 'ignore', 'inherit'], cwd: CACHE });
const bg = make('bg.jpg', (f) => sh(`magick -size 3840x2160 plasma:fractal -blur 0x2 ${f}`));
const pdf = make('heavy.pdf', (f) => {
  const pages = [];
  for (let i = 1; i <= 40; i++) {
    sh(`magick -size 3000x2000 plasma:fractal -fill white -stroke black -strokewidth 4 -pointsize 220 -gravity center -annotate 0 "Pagina ${i}" -quality 92 jpg:pg.jpg && magick pg.jpg pg${i}.pdf`);
    pages.push(`pg${i}.pdf`);
  }
  sh(`qpdf --empty --pages ${pages.join(' ')} -- ${f} && rm pg.jpg ${pages.join(' ')}`);
});
const video = (name, size, rate, extra = '') => make(name, (f) => sh(`ffmpeg -y -loglevel error -f lavfi -i "testsrc2=size=${size}:rate=30${extra}" -f lavfi -i sine=frequency=440 -t 30 -c:v libx264 -preset veryfast -b:v ${rate} -pix_fmt yuv420p -c:a aac ${f}`));
const videos = { video720p: video('v720.mp4', '1280x720', '4M'), video1080p: video('v1080.mp4', '1920x1080', '10M'), video4K: video('v4k.mp4', '3840x2160', '40M', ',noise=alls=40:allf=t') };

// ---- core and synthetic library ----
// As the church PC runs it: an optimised core serving the production UI from the binary (no Vite, no proxy). The UI is
// built with VITE_PERF=1 (exposes the live state to page.js) into its own folder, so the project's dist/ is untouched.
// Profile `perf` = release with debug_assertions, which CHURCHDISPLAY_HEADLESS needs.
console.log('building…');
const DIST = path.join(CACHE, 'dist-perf');
execSync(`npx vite build --outDir ${DIST} --emptyOutDir`, { cwd: ROOT, stdio: 'inherit', env: { ...process.env, VITE_PERF: '1' } });
execSync('cargo build --profile perf --features tauri/custom-protocol', { cwd: path.join(ROOT, 'src-tauri'), stdio: 'inherit', env: { ...process.env, TAURI_CONFIG: JSON.stringify({ build: { frontendDist: DIST } }) } });
// Builds with debug assertions (profile perf has them) keep their data apart, in the `-dev` folder (main.rs).
const DATA = path.join(WORK, 'data'), APP = path.join(DATA, 'org.churchdisplay.app-dev'), DB = path.join(APP, 'library.sqlite');
const BIN = path.join(ROOT, 'src-tauri/target/perf/churchdisplay');
const core = () => start(BIN, [], { XDG_DATA_HOME: DATA, CHURCHDISPLAY_PORT: '7790', CHURCHDISPLAY_HEADLESS: '1' }, 'core.log');
const up = async (url) => { for (let i = 0; i < 600; i++) { try { return await fetch(url); } catch { await sleep(100); } } throw new Error(`no answer from ${url}`); };
const api = async (p, body, raw) => {
  const r = await fetch(CORE + p, body && { method: 'POST', headers: raw ? {} : { 'content-type': 'application/json' }, body: raw ? body : JSON.stringify(body) });
  if (!r.ok) throw new Error(`${p}: ${r.status} ${await r.text()}`);
  return r.json();
};

// Which code ran: the commit, plus a hash of uncommitted changes (tracked diff and untracked files) when there are any.
const git = (a) => execSync(`git ${a}`, { cwd: ROOT, maxBuffer: 1 << 28 });
const dirty = git('status --porcelain').length
  ? ' + uncommitted ' + createHash('sha256').update(git('diff HEAD --binary')).update(git('ls-files -o --exclude-standard -z').toString().split('\0').filter(Boolean).map((f) => f + fs.readFileSync(path.join(ROOT, f))).join('')).digest('hex').slice(0, 10)
  : '';
const cmd = (c) => { try { return execSync(c, { stdio: ['ignore', 'pipe', 'ignore'] }).toString().trim(); } catch { return '?'; } };
const ac = cmd('cat /sys/class/power_supply/*/online 2>/dev/null | head -1');
say(`host: ${os.cpus()[0].model}, ${os.cpus().length} threads, ${(os.totalmem() / 2 ** 30).toFixed(0)} GB, ${new Date().toISOString().slice(0, 10)}, commit ${git('rev-parse --short HEAD').toString().trim()}${dirty}`);
say(`system: kernel ${os.release()}, WebKitGTK ${cmd('pkg-config --modversion webkit2gtk-4.1')}, power ${cmd('powerprofilesctl get')}${ac === '?' || ac === '' ? '' : ac === '1' ? ', on AC' : ', ON BATTERY'}, core: release (profile perf), UI: production build served by the core`);

// ---- sync: 8000 songs from "another PC" arrive while commands are sent ----
const folder = path.join(WORK, 'folder/changes');
fs.mkdirSync(folder, { recursive: true });
const words = ['amore', 'gloria', 'signore', 'luce', 'cielo', 'pace', 'grazia', 'fede', 'vita', 'canto', 'popolo', 'terra'];
// Written only once the test is connected (see below): an optimised core merges them in about a second.
let hlc = Date.now() + 5000;
const changes = () => { for (let f = 0; f < 200; f++) {
  const lines = [];
  for (let i = f * 40; i < (f + 1) * 40; i++) {
    const sections = [0, 1, 2, 3, 4].map((k) => ({ label: `S${k}`, text: Array.from({ length: 30 }, (_, w) => words[(i * 7 + w * 3 + k) % 12]).join(' ') }));
    lines.push(JSON.stringify({ hlc: `${hlc++}.00000.otherpc`, machine: 'otherpc', kind: 'song', id: `x${i}`, data: { id: `x${i}`, book: `Libro ${i % 8}`, number: (i >> 3) + 1, title: `Canto ${i}`, sections } }));
  }
  fs.writeFileSync(`${folder}/otherpc-${JSON.parse(lines.at(-1)).hlc}-${lines.length}.jsonl`, lines.join('\n') + '\n');
} fs.writeFileSync(`${folder}/otherpc.alive`, `${Date.now()} x`); };
let c = core(); await up(`${CORE}/api/songbooks`);
const song = (await api('/api/songs', { id: '', title: 'Prova', book: 'Test', number: 1, sections: [1, 2, 3, 4, 5, 6].map((k) => ({ label: `S${k}`, text: `riga di prova numero ${k}` })) })).id;
stop(c); await sleep(1000);
execSync(`sqlite3 "${DB}" "INSERT OR REPLACE INTO meta(key,value) VALUES('sync_folder','${path.dirname(folder)}'),('sync_ok','${Date.now()}')"`);
c = core(); await up(`${CORE}/api/songbooks`);
{
  const ws = new WebSocket(`${CORE.replace('http', 'ws')}/ws`);
  let state = {}, wake = () => {};
  ws.onmessage = (e) => ((state = JSON.parse(e.data)), wake());
  await new Promise((r) => (ws.onopen = r)); await sleep(100);
  const rtt = (cmd, ok) => new Promise((done) => { const t = performance.now(); const end = (v) => ((wake = () => {}), done(v)); wake = () => ok() && end(performance.now() - t); ws.send(JSON.stringify(cmd)); setTimeout(() => end(NaN), 15000); });
  await rtt({ cmd: 'show_song', id: song }, () => state.song_id === song);
  await until(() => !state.sync?.busy); // the round run at startup (empty folder) is over
  changes(); await api('/api/sync/now', {});
  const next = [], pick = [];
  let seen = false;
  for (let k = 1, t = performance.now(); performance.now() - t < 60000; k++) {
    if (state.sync?.progress != null) seen = true;
    else if (seen && state.sync?.busy === '') break;
    next.push(await rtt({ cmd: 'goto', index: k % 6 }, () => state.index === k % 6));
    if (k % 2 === 0) pick.push(await rtt({ cmd: 'show_song', id: song, index: 1 }, () => state.index === 1));
    await sleep(30);
  }
  // Most answers take well under 1 ms: list only the slow ones.
  const worst = (a) => { const ok = a.filter((x) => !isNaN(x)), slow = a.filter((x) => isNaN(x) || x >= 5); return ok.length ? `n=${a.length}, median ${[...ok].sort((x, y) => x - y)[ok.length >> 1].toFixed(1)} ms, worst ${Math.max(...ok).toFixed(0)} ms${seen ? '' : ' (SYNC NOT SEEN: not measured during a sync)'} | 5 ms or more: ${slow.map((x) => (isNaN(x) ? 'x' : x.toFixed(0))).join(' ') || 'none'}` : 'no samples'; };
  say(`during an 8000-song sync: next slide ${worst(next)}`);
  say(`during an 8000-song sync: pick a song ${worst(pick)}`);
  // NaN unless a sync was really running while these were sent.
  const max = (a) => (seen && a.length ? Math.max(...a) : NaN);
  check('click', max(next), 'next slide during a sync, worst');
  check('click', max(pick), 'pick a song during a sync, worst');
  ws.close();
}
stop(c); await sleep(1000);
execSync(`sqlite3 "${DB}" "DELETE FROM meta WHERE key='sync_folder'"`);

// ---- media on air ----
// Start to ready: the core with its 8000-song library answering (the page's own load is added by the latency test).
const t0 = performance.now();
c = core(); await up(`${CORE}/api/songbooks`);
const coreStart = performance.now() - t0;
await api('/api/bibles', { translation: 'Sintetica', verses: Array.from({ length: 176 }, (_, i) => [19, 'Salmi', 119, i + 1, Array.from({ length: 22 }, (_, w) => words[(i + w * 5) % 12]).join(' ')]) });
const long = (await api('/api/songs', { id: '', title: 'Lungo', book: 'Test', number: 2, sections: Array.from({ length: 12 }, (_, k) => ({ label: `S${k + 1}`, text: Array.from({ length: 4 }, (_, l) => Array.from({ length: 7 }, (_, w) => words[(k + l * 3 + w) % 12]).join(' ')).join('\n') })) })).id;
const cycles = +(process.env.PERF_CYCLES || 20);
const minutes = +(process.env.PERF_SERVICE_MIN || 0); // the service test runs this long instead of `cycles`
const H = { song, long, cycles, minutes, coreStart, bg: (await api('/api/assets', fs.readFileSync(bg), true)).hash, pdf: 'a'.repeat(64) };
const link = async (id, file, doc) => { fs.symlinkSync(file, path.join(APP, `docs/${id}${path.extname(file)}`)); await api('/api/docs', { hash: id, ...doc }); };
await link(H.pdf, pdf, { name: 'heavy', pages: 40 });
for (const [i, [name, file]] of Object.entries(videos).entries()) {
  const id = 'bcd'[i].repeat(64);
  await link(id, file, { name, duration: 30 });
  H[name] = id;
}

// What WebKit draws with on this PC (GPU or software GL): blur cost depends on it.
// The app turns the DMABUF renderer off on Linux (main.rs), and WebKitGTK then composites on the CPU ("Policy never").
// PERF_DMABUF=1 leaves it on, to compare against GPU compositing.
const WEBENV = { ...(process.env.PERF_DMABUF === '1' ? {} : { WEBKIT_DISABLE_DMABUF_RENDERER: '1' }), GDK_BACKEND: 'wayland' };
const gpu = spawnSync('python3', ['-I', 'tools/perf/webview.py', 'webkit://gpu'], { cwd: ROOT, env: { ...process.env, ...WEBENV }, timeout: 30000 }).stdout.toString();
fs.writeFileSync(path.join(WORK, 'gpu.txt'), gpu);
const lines = gpu.split('\n'), field = (name) => lines[lines.indexOf(name) + 1] ?? '?';
say(`webkit: DMABUF renderer ${WEBENV.WEBKIT_DISABLE_DMABUF_RENDERER ? 'off (as the app)' : 'ON (PERF_DMABUF=1)'}; acceleration policy ${field('Policy')}; buffers ${field('Buffer format').slice(0, 40)}; GL ${lines.includes('GL_RENDERER') ? field('GL_RENDERER').slice(0, 60) : 'none'}; refresh ${field('VBlank refresh rate')}; screen ${field('Screen geometry')}, scale ${field('Device scale')}`);

let done = () => {};
let mem = 0, perCycle = []; // the webview's memory now, and at each `cycle` line of the service test
http.createServer((q, r) => { let b = ''; q.on('data', (d) => (b += d)); q.on('end', () => { r.setHeader('access-control-allow-origin', '*'); r.end('ok'); b === 'DONE' ? done() : b.startsWith('cycle ') ? perCycle.push(mem) : b.startsWith('CHECK ') ? check(...b.match(/^CHECK (\S+) (\S+) (.*)$/).slice(1)) : say(b); }); }).listen(SINKPORT);

const PAGE = { editor: '#/operator', search: '#/operator' };
const TESTS = process.env.PERF_TESTS?.split(',') ?? ['latency', 'search', 'fade', 'editor', 'pdf', ...Object.keys(videos), 'service'];
let operatorPeak = NaN;
for (const T of TESTS) {
  const js = path.join(WORK, `${T}.js`);
  fs.writeFileSync(js, `const T = ${JSON.stringify(T)}, SINK = 'http://127.0.0.1:${SINKPORT}/', H = ${JSON.stringify(H)};\n` + fs.readFileSync(path.join(ROOT, 'tools/perf/page.js'), 'utf8'));
  const unit = `cd-perf-${process.pid}-${T}`;
  const finished = new Promise((r) => (done = () => r(true)));
  // Hard memory cap: a heavy page gets killed, not the rest of the desktop.
  const limit = T === 'service' ? 120 + (minutes ? minutes * 60 : cycles * 40) : 240; // s
  const w = start('systemd-run', ['--user', '--scope', '--quiet', `--unit=${unit}`, '-p', 'MemoryMax=3G', '-p', 'MemorySwapMax=0', 'python3', '-I', 'tools/perf/webview.py', `${CORE}/${PAGE[T] ?? '#/output'}`, js], { ...WEBENV, PERF_WEBVIEW_S: String(limit) }, `webview-${T}.log`);
  let peak = 0; perCycle = [];
  // `anon` = the processes' own memory; the scope's total also counts the file cache (the PDF and videos read).
  let cg = '';
  const sample = setInterval(() => {
    const n = +spawnSync('systemctl', ['--user', 'show', `${unit}.scope`, '-p', 'MemoryCurrent', '--value']).stdout;
    if (n < 1e12 && n > peak) peak = n;
    cg ||= spawnSync('systemctl', ['--user', 'show', `${unit}.scope`, '-p', 'ControlGroup', '--value']).stdout.toString().trim();
    try { mem = +fs.readFileSync(`/sys/fs/cgroup${cg}/memory.stat`, 'utf8').match(/^anon (\d+)/m)[1]; } catch {}
  }, 1000);
  // true, or why the test did not finish.
  const ok = await Promise.race([finished, new Promise((r) => w.on('exit', (code, sig) => r(`webview exited, ${sig ?? `code ${code}`}`))), sleep(limit * 1000 + 10000).then(() => `timed out after ${limit} s`)]);
  clearInterval(sample);
  if (ok !== true) {
    // The scope says whether the memory cap killed it; a machine-wide OOM shows only in the kernel log.
    const result = cmd(`systemctl --user show ${unit}.scope -p Result --value`);
    const oom = cmd(`journalctl -k --since -3min -q --grep 'Out of memory|oom-kill' | tail -1`);
    say(`${T}: DID NOT FINISH (${ok}; scope result ${result || '?'}${oom && oom !== '?' ? `; kernel: ${oom.replace(/^.*kernel: /, '')}` : ''}; see ${WORK}/webview-${T}.log)`);
  }
  say(`${T}: peak memory ${(peak / 2 ** 20).toFixed(0)} MiB`);
  check('finished', ok === true ? 1 : 0, `${T} ran to the end (1 = yes)`);
  if (T === 'search') operatorPeak = peak / 2 ** 20;
  // Estimate of the whole app: the projector at its worst + the operator window (measured on its own) + the core.
  // ponytail: the two windows are never open together here (the second would hide the video); measure the real app for more.
  if (T === 'service') check('memory', peak / 2 ** 20 + operatorPeak + pss(c.pid), `whole app at its peak, estimated, ${minutes ? `${minutes} min` : `${cycles} cycles`}`);
  if (perCycle.length) say(`${T}: own memory (anon, no file cache) after each cycle (MiB): ${perCycle.map((n) => (n / 2 ** 20).toFixed(0)).join(' ')}`);
  spawnSync('systemctl', ['--user', 'stop', `${unit}.scope`]);
  stop(w);
}

console.log('backend bench (release build)…');
const bench = spawnSync('cargo', ['test', '--release', 'bench_library', '--', '--ignored', '--nocapture'], { cwd: path.join(ROOT, 'src-tauri') }).stdout.toString();
bench.split('\n').filter((l) => /: |KiB/.test(l) && !l.startsWith('test ')).forEach(say);

// In the project (gitignored), so a synced folder carries it. Never overwrites an earlier report.
const stem = path.join(ROOT, `tools/perf/report-${os.hostname()}${WEBENV.WEBKIT_DISABLE_DMABUF_RENDERER ? '' : '-dmabuf'}`);
let file = `${stem}.txt`;
for (let i = 2; fs.existsSync(file); i++) file = `${stem}-${i}.txt`;
fs.writeFileSync(file, report.join('\n') + '\n');
console.log(`\nreport saved to ${file}\nlogs in ${WORK}`);
const failed = verdicts.filter((l) => l.startsWith('FAIL'));
console.log(`\n${verdicts.length - failed.length} pass, ${failed.length} fail\n${failed.join('\n')}`);
process.exit(failed.length ? 1 : 0);
