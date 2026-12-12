// Usage: node tools/check-requirements.mjs   (builds src-tauri first, so it never tests a stale binary)
// End-to-end checks of the requirements the core can prove headless: starts two THROWAWAY cores (own data dirs,
// ports 7791/7792, one shared sync folder in a temp dir), fills them with synthetic data, prints PASS/FAIL per
// requirement and exits 1 on any failure. UI-only requirements (autosave, preview clicks, remote layout menu…) are
// not covered here: see kb/ux-audit-2026-12.md.
import { spawn, execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

execFileSync('cargo', ['build', '--quiet'], { cwd: 'src-tauri', stdio: 'inherit' });
const BIN = path.resolve('src-tauri/target/debug/churchdisplay');
const root = fs.mkdtempSync(path.join(os.tmpdir(), 'cd-req-'));
const folder = path.join(root, 'shared');
fs.mkdirSync(folder);
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
// Poll until `ok()` holds (or time runs out): no fixed sleeps that a slow machine can outrun.
const until = async (ok, ms = 5000) => { for (const end = Date.now() + ms; Date.now() < end; await wait(50)) if (await ok()) return true; return !!(await ok()); };
let failures = 0;
const check = (name, ok, detail = '') => {
  if (!ok) failures++;
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${detail && !ok ? `  (${detail})` : ''}`);
};

// ---- cores ----
const cores = {};
async function start(name, port) {
  const data = path.join(root, name);
  const p = spawn(BIN, [], { env: { ...process.env, XDG_DATA_HOME: data, CHURCHDISPLAY_PORT: String(port), CHURCHDISPLAY_HEADLESS: '1' }, stdio: ['ignore', 'ignore', 'pipe'] });
  p.stderr.on('data', () => {});
  const base = `http://127.0.0.1:${port}`;
  for (let i = 0; i < 100; i++) {
    try { if ((await fetch(`${base}/api/songbooks`)).ok) break; } catch {}
    await wait(100);
  }
  cores[name] = { p, base, data, port };
  return base;
}
async function stop(name) {
  const c = cores[name];
  c.p.kill();
  await new Promise((r) => c.p.once('exit', r));
}
const dbFile = (name) => execFileSync('find', [cores[name].data, '-name', 'library.sqlite', '-not', '-path', '*/backups/*'], { encoding: 'utf8' }).trim().split('\n')[0];
const api = async (base, p, body, raw) => {
  const r = await fetch(base + p, body === undefined ? {} : { method: 'POST', headers: raw ? {} : { 'content-type': 'application/json' }, body: raw ? body : JSON.stringify(body) });
  const text = await r.text();
  let json; try { json = JSON.parse(text); } catch { json = text; }
  return { status: r.status, json };
};
const live = (base) => new Promise((res) => {
  const w = new WebSocket(base.replace('http', 'ws') + '/ws?role=view');
  w.state = null;
  w.seen = 0;
  w.onmessage = (e) => { w.state = JSON.parse(e.data); w.seen++; };
  w.onopen = async () => { await wait(200); res(w); };
});
// Send a command and wait for the state it causes.
const send = async (w, cmd) => { const n = w.seen; w.send(JSON.stringify(cmd)); await until(() => w.seen > n, 2000); return w.state; };

// ---- synthetic data (never samples/) ----
const words = ['pace', 'luce', 'cammino', 'grazia', 'vita', 'fede', 'gioia', 'parola'];
const gbBible = (translation, tag) => ({
  translation,
  books: [[1, 'Genesi'], [19, 'Salmi'], [43, 'Giovanni'], [62, '1 Giovanni']].map(([nr, name]) => ({
    nr, name,
    chapters: [1, 2, 3].map((chapter) => ({
      chapter,
      verses: Array.from({ length: 36 }, (_, i) => ({ verse: i + 1, text: `${tag} ${name} ${chapter}:${i + 1} ${words[i % 8]} ${i === 15 && nr === 43 && chapter === 3 ? 'misericordia' : 'amore'}` })),
    })),
  })),
});
const PNG = Buffer.from('89504e470d0a1a0a0000000d4948445200000001000000010806000000' + '1f15c4890000000d49444154789c6300010000050001' + '0d0a2db40000000049454e44ae426082', 'hex');

try {
  let A = await start('a', 7791);
  const B0 = await start('b', 7792);

  // Startup screen default: blank.
  let wa = await live(A);
  check('startup: projector starts blank by default', wa.state?.blank === true && !wa.state?.logo, JSON.stringify({ blank: wa.state?.blank, logo: wa.state?.logo }));
  const st = (await api(A, '/api/settings')).json.settings;
  check('settings defaults: startup blank, preview off, no logo', st.startup_screen === 'blank' && st.preview === false && st.active_logo === '');

  // Songs: order by number inside a songbook.
  for (const [n, t] of [[12, 'Zeta dodici'], [2, 'Beta due'], [7, 'Alfa sette']]) {
    await api(A, '/api/songs', { id: '', title: t, book: 'Raccolta prova', number: n, sections: [{ label: 'S1', text: `Testo ${t}\nriga` }, { label: 'S2', text: 'seconda strofa' }] });
  }
  const inBook = (await api(A, `/api/songs?book=${encodeURIComponent('Raccolta prova')}`)).json.map((s) => s.number);
  check('songs: ordered by number inside a songbook', JSON.stringify(inBook) === '[2,7,12]', JSON.stringify(inBook));

  // Bibles: two side by side, the first is active, switching, active can't be deleted.
  const r1 = await api(A, '/api/bibles', JSON.stringify(gbBible('Prova Uno', 'uno')), true);
  const r2 = await api(A, '/api/bibles', JSON.stringify(gbBible('Prova Due', 'due')), true);
  let list = (await api(A, '/api/bibles')).json;
  check('bible: importing a second one adds it, never replaces', r1.status === 200 && r2.status === 200 && list.length === 2, JSON.stringify(list));
  check('bible: the first imported is the active one', list.find((b) => b.active)?.translation === 'Prova Uno');
  check('bible: active one cannot be deleted', (await api(A, '/api/bibles/delete', { translation: 'Prova Uno' })).status === 409);
  await api(A, '/api/bibles/use', { translation: 'Prova Due' });
  list = (await api(A, '/api/bibles')).json;
  check('bible: switching the active translation', list.find((b) => b.active)?.translation === 'Prova Due');

  // Bible entry.
  const look = async (q) => (await api(A, `/api/bible/lookup?q=${encodeURIComponent(q)}`));
  let l = await look('gv 3 16');
  check('bible: `gv 3 16` → Giovanni 3:16', l.status === 200 && l.json.book === 43 && l.json.chapter === 3 && l.json.verse === 16, JSON.stringify(l.json));
  l = await look('Giovani 3 16');
  check('bible: book name forgives a typo (Giovani)', l.status === 200 && l.json.book === 43, JSON.stringify(l.json));
  l = await look('1 gv 2');
  check('bible: `1 gv 2` → 1 Giovanni 2', l.status === 200 && l.json.book === 62 && l.json.chapter === 2, JSON.stringify(l.json));
  l = await look('sal 3:4-6');
  check('bible: range `sal 3:4-6`', l.status === 200 && l.json.book === 19 && l.json.verse === 4 && l.json.to === 6, JSON.stringify(l.json));
  l = await look('amore');
  check('bible: word search lists at most 20 verses', l.status === 422 && l.json.verses?.length === 20, `${l.json.verses?.length}`);
  check('bible: word search uses the active translation', l.json.verses?.every((v) => v.text.startsWith('due ')));
  l = await look('MISERICÒRDIA');
  check('bible: word search ignores case and accents', l.json.verses?.length === 1 && l.json.verses[0].verse === 16, JSON.stringify(l.json.verses?.map((v) => v.verse)));
  l = await look('misericrodia');
  check('bible: word search forgives a typo', l.json.verses?.some((v) => v.book === 43 && v.chapter === 3 && v.verse === 16), JSON.stringify(l.json.verses?.length));
  l = await look('cordia');
  check('bible: word search does not match inside words', l.json.verses?.length === 0, `${l.json.verses?.length}`);

  // Live: show, preview leaves the air alone, next, blank, logo.
  const song = (await api(A, '/api/songs?q=beta')).json[0];
  let s = await send(wa, { cmd: 'show_song', id: song.id });
  check('live: show a song (uncovers the blank startup screen)', s.kind === 'song' && s.song_id === song.id && !s.blank && s.index === 0, JSON.stringify({ kind: s.kind, blank: s.blank }));
  check('live: on-screen reference carries the song number, title and songbook', s.slides?.[0]?.reference === '2. Beta due (Raccolta prova)', s.slides?.[0]?.reference);
  const seen = wa.seen;
  const pv = await api(A, `/api/preview?book=43&chapter=3&verse=16`);
  await wait(300);
  check('preview: a Bible chapter laid out without touching the air', pv.status === 200 && pv.json.slides?.length === 36 && pv.json.slides[pv.json.index]?.label === '3:16' && wa.seen === seen && wa.state.song_id === song.id, `${pv.status} ${pv.json.slides?.length} ${wa.seen - seen}`);
  s = await send(wa, { cmd: 'next' });
  check('live: next slide', s.index === 1);
  s = await send(wa, { cmd: 'show_verse', book: 43, chapter: 3, verse: 16 });
  check('live: show a verse with its translation', s.kind === 'bible' && s.slides?.[s.index]?.reference?.endsWith('3:16 (Prova Due)'), s.slides?.[s.index]?.reference);
  s = await send(wa, { cmd: 'next' });
  check('live: next verse', s.slides?.[s.index]?.label === '3:17', s.slides?.[s.index]?.label);
  s = await send(wa, { cmd: 'blank' });
  check('live: blank', s.blank === true);
  s = await send(wa, { cmd: 'blank' });
  s = await send(wa, { cmd: 'logo' });
  check('live: logo', s.logo === true);
  await send(wa, { cmd: 'logo' });

  // Logos: library list, active per PC.
  const img = (await api(A, '/api/assets', PNG, true)).json.hash;
  const before = (await api(A, '/api/settings')).json.settings;
  const after = { ...before, logos: [{ id: 'logo-prova', name: 'Prova', image: img, full: false, plain: true }], startup_screen: 'logo' };
  const saved = await api(A, '/api/settings', { settings: after, base: before });
  check('logos: saving the library does not change the active logo', saved.status === 200 && saved.json.logos.length === 1 && saved.json.active_logo === '', JSON.stringify(saved.json).slice(0, 200));
  const act = await api(A, '/api/logo', { active: 'logo-prova' });
  check('logos: picking the active logo', act.status === 200 && act.json.active_logo === 'logo-prova');

  // Backups.
  const bk = (await api(A, '/api/backups')).json;
  check('backups: automatic backup at first start, keep 10', bk.keep === 10 && bk.list.some((b) => JSON.stringify(b).includes('auto')), JSON.stringify(bk).slice(0, 200));
  const man = await api(A, '/api/backups', {});
  check('backups: manual backup', man.status === 200 && man.json.list.length === bk.list.length + 1, `${man.status}`);
  check('updates: automatic check on by default', wa.state.update?.auto === true, JSON.stringify(wa.state.update));
  await api(A, '/api/update/auto', { on: false });
  await wait(200);
  check('updates: automatic check can be switched off', wa.state.update?.auto === false);

  // Restart both with the shared sync folder (the folder picker is a native dialog, so it is set in the db).
  wa.close();
  await stop('a');
  await stop('b');
  for (const n of ['a', 'b']) execFileSync('sqlite3', [dbFile(n), `INSERT OR REPLACE INTO meta (key, value) VALUES ('sync_folder', '${folder}')`]);
  A = await start('a', 7791);
  const B = await start('b', 7792);
  wa = await live(A);
  check('startup: projector starts on the logo when chosen', wa.state?.logo === true && !wa.state?.blank, JSON.stringify({ blank: wa.state?.blank, logo: wa.state?.logo }));
  const name = (await api(A, '/api/backups')).json.list[0];
  const rr = await api(A, `/api/backups/${encodeURIComponent(name?.name ?? name)}/restore`, {});
  check('backups: restore refused while sync is on', rr.status === 409, `${rr.status}`);

  // Sync A → B.
  const wb = await live(B);
  await until(async () => {
    await api(A, '/api/sync/now', {});
    await api(B, '/api/sync/now', {});
    await wait(500);
    const b = (await api(B, '/api/bibles')).json;
    return (await api(B, `/api/songs?book=${encodeURIComponent('Raccolta prova')}`)).json.length === 3 && b.length === 2 && b.some((x) => x.active && x.translation === 'Prova Due') && (await api(B, '/api/settings')).json.settings.logos.length === 1;
  }, 20000);
  const bSongs = (await api(B, `/api/songs?book=${encodeURIComponent('Raccolta prova')}`)).json;
  check('sync: songs reach the other PC', bSongs.length === 3, JSON.stringify(bSongs.length));
  const bBibles = (await api(B, '/api/bibles')).json;
  check('sync: every Bible and the active one reach the other PC', bBibles.length === 2 && bBibles.find((b) => b.active)?.translation === 'Prova Due', JSON.stringify(bBibles));
  const bSet = (await api(B, '/api/settings')).json.settings;
  check('sync: the logo list reaches the other PC', bSet.logos.length === 1 && bSet.logos[0].id === 'logo-prova');
  check('sync: the active logo and startup screen stay per PC', bSet.active_logo === '' && bSet.startup_screen === 'blank', JSON.stringify({ a: bSet.active_logo, s: bSet.startup_screen }));
  check('sync: the update switch stays per PC', wb.state.update?.auto === true);

  // Phones: a phone counts, and can do what the operator does.
  const phone = await new Promise((res) => { const w = new WebSocket(A.replace('http', 'ws') + '/ws?role=remote'); w.onopen = () => res(w); });
  await until(() => wa.state.phones === 1);
  check('remote: phone connects with no PIN', wa.state.phones === 1, `${wa.state.phones}`);
  phone.send(JSON.stringify({ cmd: 'show_verse', book: 19, chapter: 1, verse: 1 }));
  await until(() => wa.state.kind === 'bible' && wa.state.slides?.[wa.state.index]?.label === '1:1');
  check('remote: phone puts Salmi 1:1 on air', wa.state.kind === 'bible' && !wa.state.logo && wa.state.slides?.[wa.state.index]?.reference?.startsWith('Salmi 1:1'), wa.state.slides?.[wa.state.index]?.reference);
  phone.close();
  wa.close(); wb.close();

  // A failed backup stops sync. A third PC joins the folder, but its backups folder can't be written (a file in its
  // place): the daily backup fails, so its first round must not run.
  await start('c', 7793);
  await stop('c');
  const cDir = path.dirname(dbFile('c'));
  execFileSync('sqlite3', [dbFile('c'), `INSERT OR REPLACE INTO meta (key, value) VALUES ('sync_folder', '${folder}')`]);
  fs.rmSync(path.join(cDir, 'backups'), { recursive: true, force: true });
  fs.writeFileSync(path.join(cDir, 'backups'), 'not a folder');
  const C = await start('c', 7793);
  const wc = await live(C);
  await until(() => wc.state?.sync?.backup_error);
  await api(C, '/api/sync/now', {});
  await wait(1500);
  check('backups: a failed backup is shown', wc.state.sync?.state === 'error' && wc.state.sync.backup_error.startsWith('Backup non riuscito'), JSON.stringify(wc.state.sync));
  const cLog = (await api(C, '/api/sync/log')).json;
  const cSongs = (await api(C, `/api/songs?book=${encodeURIComponent('Raccolta prova')}`)).json;
  // The log notes the failed backup as a round with its error; nothing may be pushed or brought in.
  check('backups: no sync round runs after a failed backup', cLog.every((r) => r.error.startsWith('Backup non riuscito') && !r.pushed && !r.applied.length) && cSongs.length === 0, JSON.stringify(cLog).slice(0, 200));
  wc.close();
} catch (e) {
  failures++;
  console.log('FAIL  script error:', e);
} finally {
  for (const n of Object.keys(cores)) { try { cores[n].p.kill(); } catch {} }
  await wait(300);
  fs.rmSync(root, { recursive: true, force: true });
}
console.log(failures ? `\n${failures} failed` : '\nall passed');
process.exit(failures ? 1 : 0);
