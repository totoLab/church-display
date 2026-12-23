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

// Change per-PC settings on core A the way the Settings screen does.
const setPc = async (A, change) => {
  const { settings } = (await api(A, '/api/settings')).json;
  return api(A, '/api/settings', { settings: { ...settings, ...change }, base: settings });
};

// ---- cores ----
const cores = {};
async function start(name, port, env = {}) {
  const data = path.join(root, name);
  const p = spawn(BIN, [], { env: { ...process.env, XDG_DATA_HOME: data, CHURCHDISPLAY_PORT: String(port), CHURCHDISPLAY_HEADLESS: '1', ...env }, stdio: ['ignore', 'pipe', 'pipe'] });
  let log = '';
  for (const s of [p.stdout, p.stderr]) s.on('data', (d) => { log = (log + d).slice(-4000); });
  const base = `http://127.0.0.1:${port}`;
  // A core that never answers stops the run with what it printed, instead of hanging a later step.
  const up = await until(async () => { try { return (await fetch(`${base}/api/songbooks`)).ok; } catch { return false; } }, 30000);
  if (!up) {
    p.kill();
    console.error(`core ${name} did not start on :${port}${p.exitCode !== null ? ` (exited ${p.exitCode})` : ''}\n${log}`);
    process.exit(1);
  }
  cores[name] = { p, base, data, port };
  return base;
}
async function stop(name) {
  const c = cores[name];
  c.p.kill();
  await new Promise((r) => c.p.once('exit', r));
}
// This PC's log file (app log dir), '' while there is none.
const logOf = (name) => {
  const f = execFileSync('find', [cores[name].data, '-name', 'churchdisplay.log'], { encoding: 'utf8' }).trim().split('\n')[0];
  return f ? fs.readFileSync(f, 'utf8') : '';
};
const dbFile = (name) => execFileSync('find', [cores[name].data, '-name', 'library.sqlite', '-not', '-path', '*/backups/*'], { encoding: 'utf8' }).trim().split('\n')[0];
const b64 = (name, text) => ({ name, data: Buffer.from(text).toString('base64') });
// OpenLP files are SQLite databases, sent as binary: built here with the sqlite3 CLI.
const sqliteFile = (name, sql) => { const f = path.join(root, name); execFileSync('sqlite3', [f, sql]); return fs.readFileSync(f); };
const api = async (base, p, body, raw) => {
  const r = await fetch(base + p, body === undefined ? {} : { method: 'POST', headers: raw ? {} : { 'content-type': 'application/json' }, body: raw ? body : JSON.stringify(body) });
  const text = await r.text();
  let json; try { json = JSON.parse(text); } catch { json = text; }
  return { status: r.status, json };
};
const live = (base, role = 'view') => new Promise((res, rej) => {
  const w = new WebSocket(base.replace('http', 'ws') + `/ws?role=${role}`);
  w.state = null;
  w.seen = 0;
  w.onmessage = (e) => { w.state = JSON.parse(e.data); w.seen++; };
  w.onopen = async () => { await wait(200); res(w); };
  w.onerror = () => rej(new Error(`WebSocket to ${base} failed`));
});
// Send a command and wait for the state it causes.
const enc = encodeURIComponent;
const detail = async (base, id) => (await api(base, `/api/songs/${id}`)).json;
const titles = async (base, q) => (await api(base, `/api/songs?q=${enc(q)}`)).json.map((x) => x.title);
const inBookOf = async (base, book) => (await api(base, `/api/songs?book=${enc(book)}`)).json;
const firstText = (song) => song?.sections?.[0]?.text;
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
  check('log: each PC writes a log file (a Windows release build has no console)', await until(() => /library .* songs, machine/.test(logOf('a'))), logOf('a').slice(0, 200));
  const got = await api(A, '/api/log');
  check('log: Settings reads this PC\'s log', got.status === 200 && /library .* songs/.test(got.json?.text ?? ''), `${got.status}`);
  // The PC's windows send their own errors (POST /api/log/client); a runaway message is cut short.
  const sentErr = await api(A, '/api/log/client', { view: 'output', level: 'error', msg: 'prova finestra ' + 'x'.repeat(5000) });
  const winLine = logOf('a').split('\n').find((l) => l.includes('output: prova finestra')) ?? '';
  check('log: a window\'s error lands in the log, cut to a sane length', sentErr.status === 200 && /ERROR\]/.test(winLine) && winLine.length < 2200, `${sentErr.status} ${winLine.length}`);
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
  // Errors the operator sees on screen also land in the log, with the request that caused them.
  check('log: a refused request is logged with its route and reason', await until(() => /POST \/api\/bibles\/delete → 409/.test(logOf('a'))), logOf('a').slice(-300));
  const bad = await api(A, '/api/bibles', 'non è una Bibbia', true);
  check('log: a failed import is logged with its route and error', bad.status >= 400 && await until(() => logOf('a').includes(`POST /api/bibles → ${bad.status}: ${bad.json.error}`)), `${bad.status} ${logOf('a').slice(-300)}`);
  const zef = '<XMLBIBLE biblename="Prova Zefania">' + [43, 67].map((n) => `<BIBLEBOOK bnumber="${n}" bname="Libro ${n}"><CHAPTER cnumber="1"><VERS vnumber="1">riga</VERS></CHAPTER></BIBLEBOOK>`).join('') + '</XMLBIBLE>';
  const z = await api(A, '/api/bibles', zef, true);
  check('bible: a Zefania file is added, without books past 66', z.json.translation === 'Prova Zefania' && z.json.verses === 1, JSON.stringify(z.json));
  check('log: a skipped deuterocanonical book is named', await until(() => logOf('a').includes('book 67 (Libro 67) skipped')));
  await api(A, '/api/bibles/delete', { translation: 'Prova Zefania' });
  const olb = await api(A, '/api/bibles', sqliteFile('bibbia.sqlite', `CREATE TABLE metadata(key TEXT, value TEXT); CREATE TABLE book(id INTEGER PRIMARY KEY, book_reference_id INTEGER, name TEXT);
    CREATE TABLE verse(book_id INTEGER, chapter INTEGER, verse INTEGER, text TEXT); INSERT INTO metadata VALUES('name', 'Prova OpenLP');
    INSERT INTO book VALUES(1, 43, 'Libro 43'), (2, 67, 'Libro 67'); INSERT INTO verse VALUES(1, 1, 1, 'riga'), (2, 1, 1, 'riga');`), true);
  check('bible: an OpenLP database is added, without books past 66', olb.json.translation === 'Prova OpenLP' && olb.json.verses === 1, JSON.stringify(olb.json));
  await api(A, '/api/bibles/delete', { translation: 'Prova OpenLP' });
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
  // What is on air must not change. Not "no message at all": an unrelated broadcast (sync, backup status) may come.
  const onAir = () => JSON.stringify([wa.state.kind, wa.state.song_id, wa.state.index, wa.state.blank, wa.state.slides?.length]);
  const airBefore = onAir();
  const pv = await api(A, `/api/preview?book=43&chapter=3&verse=16`);
  await wait(300);
  check('preview: a Bible chapter laid out without touching the air', pv.status === 200 && pv.json.slides?.length === 36 && pv.json.slides[pv.json.index]?.label === '3:16' && onAir() === airBefore, `${pv.status} ${pv.json.slides?.length} ${airBefore} → ${onAir()}`);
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
  await setPc(A, { update_auto: false });
  await wait(200);
  check('updates: automatic check can be switched off', wa.state.update?.auto === false);

  // Song search over HTTP (in its own songbook, so the sync counts below stay put).
  await api(A, '/api/songs', { id: '', title: 'Perché città', book: 'Altra raccolta', number: 20, sections: [{ label: 'S1', text: 'canto accentato' }] });
  check('songs: search by title', (await titles(A, 'zeta'))[0] === 'Zeta dodici');
  check('songs: search by lyrics', (await titles(A, 'canto accentato'))[0] === 'Perché città');
  check('songs: search by song number', (await titles(A, '7'))[0] === 'Alfa sette', JSON.stringify(await titles(A, '7')));
  check('songs: search ignores case and accents', (await titles(A, 'PERCHE CITTA'))[0] === 'Perché città');
  check('songs: search finds text inside words', (await titles(A, 'odic')).includes('Zeta dodici'));
  check('songs: search forgives a typo', (await titles(A, 'dodcii')).includes('Zeta dodici'), JSON.stringify(await titles(A, 'dodcii')));

  // VideoPsalm import: only songs the library lacks are added; an edited song is never overwritten.
  const vp = '{Text:"Raccolta import",Guid:"bk-imp",Songs:[{Guid:"imp-1",ID:1,Text:"Importato uno",Verses:[{ID:1,Text:"riga uno"}]},{Guid:"imp-2",ID:2,Text:"Importato due",Verses:[{ID:1,Text:"riga due"}]}]}';
  const im1 = await api(A, '/api/import/songs', { files: [b64('raccolta.json', vp)], apply: true });
  check('import: VideoPsalm songs are added', im1.json.added === 2, JSON.stringify(im1.json));
  const imp = (await inBookOf(A, 'Raccolta import')).find((x) => x.title === 'Importato uno');
  await api(A, '/api/songs', { ...(await detail(A, imp.id)).song, sections: [{ label: 'S1', text: 'riga modificata' }] });
  const im2 = await api(A, '/api/import/songs', { files: [b64('raccolta.json', vp)], apply: true });
  check('import: again adds nothing and keeps the edit', im2.json.added === 0 && im2.json.books[0].present === 2 && firstText((await detail(A, imp.id)).song) === 'riga modificata', JSON.stringify(im2.json));

  // Other software: the format is told from the content; the songbook comes from the file or gets the typed name.
  const ol = '<song xmlns="http://openlyrics.info/namespace/2009/song" version="0.9"><properties><titles><title>Da OpenLyrics</title></titles></properties><lyrics><verse name="v1"><lines>riga<br/>due</lines></verse></lyrics></song>';
  const files = [b64('a.xml', ol), b64('copia.xml', ol), b64('foto.png', '\u0089PNG\u0000')];
  const pre = (await api(A, '/api/import/songs', { files, apply: false })).json;
  check('import: an unknown file says so', pre.errors?.length === 1 && pre.errors[0].file === 'foto.png' && pre.errors[0].error === 'formato non riconosciuto', JSON.stringify(pre));
  check('import: one row per songbook, the same song counted once', pre.books?.length === 1 && pre.books[0].key === '' && pre.books[0].new === 1 && pre.books[0].total === 1, JSON.stringify(pre));
  const ol1 = (await api(A, '/api/import/songs', { files, apply: true, books: { '': { name: 'Da altri', use: true } } })).json;
  check('import: an OpenLyrics song goes in the songbook typed for it', ol1.added === 1 && (await inBookOf(A, 'Da altri'))[0]?.title === 'Da OpenLyrics', JSON.stringify(ol1));
  const ol2 = (await api(A, '/api/import/songs', { files, apply: true, books: { '': { name: 'Da altri', use: true } } })).json;
  check('import: the same OpenLyrics file again adds nothing', ol2.added === 0 && ol2.books[0].present === 1, JSON.stringify(ol2));
  const off = (await api(A, '/api/import/songs', { files: [b64('t.txt', 'Non voluto\n\nriga')], apply: true, books: { '': { use: false } } })).json;
  check('import: a songbook switched off is not added', off.added === 0 && off.books?.[0].new === 1, JSON.stringify(off));
  const olp = b64('songs.sqlite', sqliteFile('songs.sqlite', `CREATE TABLE songs(id INTEGER PRIMARY KEY, title TEXT, lyrics TEXT, verse_order TEXT); CREATE TABLE song_books(id INTEGER PRIMARY KEY, name TEXT);
    CREATE TABLE songs_songbooks(songbook_id INTEGER, song_id INTEGER, entry TEXT); INSERT INTO song_books VALUES(1, 'Da OpenLP');
    INSERT INTO songs VALUES(1, 'Dal database', '<song version="1.0"><lyrics><verse type="v" label="1"><![CDATA[riga]]></verse></lyrics></song>', ''); INSERT INTO songs_songbooks VALUES(1, 1, '3');`));
  const olp1 = (await api(A, '/api/import/songs', { files: [olp], apply: true })).json;
  const fromDb = (await inBookOf(A, 'Da OpenLP'))[0];
  check('import: an OpenLP database gives its songs, songbooks and numbers', olp1.added === 1 && fromDb?.title === 'Dal database' && fromDb.number === 3, JSON.stringify([olp1, fromDb]));
  const olp2 = (await api(A, '/api/import/songs', { files: [olp], apply: true })).json;
  check('import: the same OpenLP database again adds nothing', olp2.added === 0 && olp2.books[0].present === 1, JSON.stringify(olp2));

  // History: an edit keeps the old version; a deleted song comes back from it.
  const kept = (await api(A, '/api/songs', { id: '', title: 'Da ripristinare', book: 'Altra raccolta', number: 1, sections: [{ label: 'S1', text: 'testo originale' }] })).json;
  const gone = (await api(A, '/api/songs', { id: '', title: 'Da cancellare', book: 'Altra raccolta', number: 2, sections: [{ label: 'S1', text: 'presto via' }] })).json;
  await api(A, '/api/songs', { ...kept, sections: [{ label: 'S1', text: 'testo cambiato' }] });
  let d = await detail(A, kept.id);
  check('songs: an edit keeps the old version in history', d.history.length === 2 && d.history.some((h) => firstText(h.song) === 'testo originale'), JSON.stringify(d.history.map((h) => firstText(h.song))));
  await api(A, `/api/songs/${gone.id}/delete`, {});
  const back = (await detail(A, gone.id)).history.find((h) => h.song);
  await api(A, `/api/songs/${gone.id}/restore`, { hlc: back.hlc });
  check('songs: a deleted song comes back from history', firstText((await detail(A, gone.id)).song) === 'presto via');

  // Restore a backup: songs come back as new edits that stay in history, and a backup is taken first.
  await api(A, '/api/songs', { ...kept, sections: [{ label: 'S1', text: 'testo originale' }] });
  const names = async () => (await api(A, '/api/backups')).json.list.map((b) => b.name);
  const beforeBk = await names();
  await wait(1100); // backup names have one-second resolution
  await api(A, '/api/backups', {});
  const snap = (await names()).find((n) => !beforeBk.includes(n));
  await api(A, '/api/songs', { ...kept, sections: [{ label: 'S1', text: 'rovinato' }] });
  await api(A, `/api/songs/${gone.id}/delete`, {});
  const histBefore = (await detail(A, kept.id)).history.length;
  await wait(1100);
  const rs = await api(A, `/api/backups/${enc(snap)}/restore`, {});
  d = await detail(A, kept.id);
  check('backups: restore brings back edited and deleted songs', rs.status === 200 && firstText(d.song) === 'testo originale' && firstText((await detail(A, gone.id)).song) === 'presto via', `${rs.status} ${JSON.stringify(rs.json).slice(0, 120)}`);
  check('backups: restored songs are new edits in history', d.history.length === histBefore + 1 && d.history.some((h) => firstText(h.song) === 'rovinato'), `${histBefore} → ${d.history.length}`);
  check('backups: a backup is taken before restoring', (await api(A, '/api/backups')).json.list.some((b) => b.kind === 'restore'));

  // Rotation: only the newest N are kept, manual backups included.
  await api(A, '/api/backups/keep', { n: 2 });
  for (let i = 0; i < 2; i++) { await wait(1100); await api(A, '/api/backups', {}); }
  const rot = (await api(A, '/api/backups')).json;
  check('backups: only the newest N are kept', rot.keep === 2 && rot.list.length === 2, `${rot.keep} ${rot.list.length}`);
  await api(A, '/api/backups/keep', { n: 10 });

  // Themes, songbook colours and the defaults (synced, checked on B below).
  const s0 = (await api(A, '/api/settings')).json.settings;
  const s1 = { ...s0, themes: [...s0.themes, { ...s0.themes[0], id: 'tema-prova', name: 'Tema prova' }], book_colors: { 'Raccolta prova': '#123456' }, book_themes: { 'Raccolta prova': 'tema-prova' }, bible_theme: 'tema-prova', pdf_theme: 'tema-prova' };
  const sv = await api(A, '/api/settings', { settings: s1, base: s0 });
  check('themes: a theme, songbook colour and defaults are saved', sv.status === 200 && sv.json.book_colors?.['Raccolta prova'] === '#123456' && (await api(A, '/api/songbooks')).json.find((b) => b.name === 'Raccolta prova')?.color === '#123456', `${sv.status}`);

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
  // Sync rounds on both PCs until `ok()` holds.
  const syncUntil = (ok) => until(async () => {
    await api(A, '/api/sync/now', {});
    await api(B, '/api/sync/now', {});
    await wait(500);
    return ok();
  }, 20000);
  await syncUntil(async () => {
    const b = (await api(B, '/api/bibles')).json;
    const st = (await api(B, '/api/settings')).json.settings;
    return (await inBookOf(B, 'Raccolta prova')).length === 3 && b.length === 2 && b.some((x) => x.active && x.translation === 'Prova Due') && st.logos.length === 1 && st.themes.some((t) => t.id === 'tema-prova');
  });
  const bSongs = (await api(B, `/api/songs?book=${encodeURIComponent('Raccolta prova')}`)).json;
  check('sync: songs reach the other PC', bSongs.length === 3, JSON.stringify(bSongs.length));
  const bBibles = (await api(B, '/api/bibles')).json;
  check('sync: every Bible and the active one reach the other PC', bBibles.length === 2 && bBibles.find((b) => b.active)?.translation === 'Prova Due', JSON.stringify(bBibles));
  const bSet = (await api(B, '/api/settings')).json.settings;
  check('sync: the logo list reaches the other PC', bSet.logos.length === 1 && bSet.logos[0].id === 'logo-prova');
  check('sync: the active logo and startup screen stay per PC', bSet.active_logo === '' && bSet.startup_screen === 'blank', JSON.stringify({ a: bSet.active_logo, s: bSet.startup_screen }));
  check('sync: the update switch stays per PC', wb.state.update?.auto === true);
  check('sync: themes, songbook colours and defaults reach the other PC', bSet.themes.some((t) => t.id === 'tema-prova') && bSet.book_colors['Raccolta prova'] === '#123456' && bSet.book_themes['Raccolta prova'] === 'tema-prova' && bSet.bible_theme === 'tema-prova' && bSet.pdf_theme === 'tema-prova', JSON.stringify({ c: bSet.book_colors, t: bSet.book_themes, b: bSet.bible_theme }));

  // Two ways: an edit from B, the same song edited on both (the later edit wins, the other stays in history), a delete from A.
  const idOf = async (base, title) => (await inBookOf(base, 'Raccolta prova')).find((x) => x.title === title)?.id;
  const [zeta, alfa, beta] = [await idOf(B, 'Zeta dodici'), await idOf(B, 'Alfa sette'), await idOf(B, 'Beta due')];
  await api(B, '/api/songs', { ...(await detail(B, zeta)).song, sections: [{ label: 'S1', text: 'scritto su B' }, { label: 'S2', text: 'seconda strofa' }] });
  const alfaSong = (await detail(A, alfa)).song;
  await api(A, '/api/songs', { ...alfaSong, sections: [{ label: 'S1', text: 'prima A' }] });
  await wait(50);
  await api(B, '/api/songs', { ...alfaSong, sections: [{ label: 'S1', text: 'poi B' }] });
  await api(A, `/api/songs/${beta}/delete`, {});
  await syncUntil(async () => firstText((await detail(A, zeta)).song) === 'scritto su B' && firstText((await detail(A, alfa)).song) === 'poi B' && firstText((await detail(B, alfa)).song) === 'poi B' && !(await detail(B, beta)).song);
  check('sync: an edit on B reaches A', firstText((await detail(A, zeta)).song) === 'scritto su B');
  const [alfaA, alfaB] = [await detail(A, alfa), await detail(B, alfa)];
  check('sync: same song edited on both PCs, the last edit wins on both', firstText(alfaA.song) === 'poi B' && firstText(alfaB.song) === 'poi B', `${firstText(alfaA.song)} / ${firstText(alfaB.song)}`);
  check('sync: the losing edit stays in history', alfaA.history.some((h) => firstText(h.song) === 'prima A') && alfaB.history.some((h) => firstText(h.song) === 'prima A'));
  check('sync: a delete reaches the other PC', !(await detail(B, beta)).song);

  // Cronologia: B sees what A did, puts the deleted song back, and that reaches A as any edit would.
  const changeOf = async (base, id) => ((await api(base, '/api/changes')).json ?? []).find?.((c) => c.kind === 'song' && c.id === id);
  const seen = await changeOf(B, beta);
  check('history: a change from another PC is listed, with who made it', seen?.action === 'deleted' && seen.mine === false, JSON.stringify(seen));
  const sides = (await api(B, `/api/changes/diff?${new URLSearchParams({ kind: 'song', id: beta, hlc: seen?.hlc, to: seen?.to })}`)).json;
  check('history: a row gives the item before and after', sides?.before?.title === 'Beta due' && sides.after === null, JSON.stringify(sides));
  const putBack = await api(B, '/api/changes/revert', seen ?? {});
  check('history: it can be put back', putBack.status === 200 && !!(await detail(B, beta)).song, `${putBack.status}`);
  check('history: a stale row is refused', (await api(B, '/api/changes/revert', seen ?? {})).status === 409);
  await syncUntil(async () => !!(await detail(A, beta)).song);
  check('history: putting it back reaches the other PC', !!(await detail(A, beta)).song);

  // Back after over 30 days with no news from the others: B's new edits are held back; when A's arrive, B asks first.
  // "31 days" is B's last-heard time moved back in its database while it is stopped.
  const away = async (docs) => {
    await stop('b');
    execFileSync('sqlite3', [dbFile('b'), `INSERT OR REPLACE INTO meta (key, value) VALUES ('sync_ok', '${Date.now() - 31 * 86400e3}')`]);
    if (docs) fs.writeFileSync(path.join(path.dirname(dbFile('b')), 'docs', 'index.json'), JSON.stringify(docs));
    await start('b', 7792);
    return live(B);
  };
  const text = async (base, id) => firstText((await detail(base, id)).song);
  let wb2 = await away();
  await api(B, '/api/songs', { ...(await detail(B, zeta)).song, sections: [{ label: 'S1', text: 'B tornato' }, { label: 'S2', text: 'seconda strofa' }] });
  await api(A, '/api/songs', { ...(await detail(A, alfa)).song, sections: [{ label: 'S1', text: 'A nel frattempo' }] });
  await syncUntil(() => wb2.state?.sync?.state === 'away');
  check('sync: back after 30 days offline, the PC holds its edits and asks', wb2.state.sync.state === 'away' && wb2.state.sync.away.length > 0, JSON.stringify(wb2.state.sync).slice(0, 200));
  check('sync: while it asks, nothing goes out or comes in', (await text(A, zeta)) === 'scritto su B' && (await text(B, alfa)) === 'poi B', `${await text(A, zeta)} / ${await text(B, alfa)}`);
  const sent = await api(B, '/api/sync/away', { keep: true });
  await syncUntil(async () => (await text(A, zeta)) === 'B tornato' && (await text(B, alfa)) === 'A nel frattempo');
  check('sync: «send them»: the held edits go out and the others\' come in', sent.status === 200 && (await text(A, zeta)) === 'B tornato' && (await text(B, alfa)) === 'A nel frattempo', `${sent.status} ${await text(A, zeta)} / ${await text(B, alfa)}`);
  wb2.close();

  // «Discard»: B's held edits go, the library comes back from the folder; per-PC settings and documents stay.
  const bDir = path.dirname(dbFile('b'));
  const bPdf = path.join(root, 'b-foglio.pdf');
  fs.writeFileSync(bPdf, '%PDF-1.4\n%%EOF\n');
  fs.mkdirSync(path.join(bDir, 'docs'), { recursive: true });
  wb2 = await away([{ hash: 'c'.repeat(64), path: bPdf, name: 'foglio B', kind: 'pdf', duration: 0, pages: 1, crops: [], fit: 'fit', trim: false, used: 1 }]);
  const bs = (await api(B, '/api/settings')).json.settings;
  await api(B, '/api/settings', { settings: { ...bs, startup_screen: 'logo' }, base: bs });
  await api(B, '/api/logo', { active: 'logo-prova' });
  await api(B, '/api/songs', { ...(await detail(B, zeta)).song, sections: [{ label: 'S1', text: 'B da scartare' }, { label: 'S2', text: 'seconda strofa' }] });
  await api(A, '/api/songs', { ...(await detail(A, alfa)).song, sections: [{ label: 'S1', text: 'A di nuovo' }] });
  // Many held edits: clients get the first 30 and the real number (the dialog lists 30).
  for (let n = 1; n <= 31; n++) await api(B, '/api/songs', { id: '', title: `Da scartare ${n}`, book: 'Raccolta scarti', number: n, sections: [{ label: 'S1', text: 'x' }] });
  await syncUntil(() => wb2.state?.sync?.state === 'away');
  check('sync: a long list of held edits is sent as its first 30 and a count', wb2.state.sync.away.length === 30 && wb2.state.sync.away_count === 32, `${wb2.state.sync.away.length} listed, count ${wb2.state.sync.away_count}`);
  const dropped = await api(B, '/api/sync/away', { keep: false });
  await syncUntil(async () => (await text(B, zeta)) === 'B tornato' && (await text(B, alfa)) === 'A di nuovo');
  check('sync: «discard»: the held edits go and the library comes back from the folder', dropped.status === 200 && (await text(B, zeta)) === 'B tornato' && (await text(B, alfa)) === 'A di nuovo' && (await text(A, zeta)) === 'B tornato', `${dropped.status} ${await text(B, zeta)} / ${await text(B, alfa)}`);
  const bAfter = (await api(B, '/api/settings')).json.settings;
  check('sync: «discard» keeps the per-PC settings and documents', bAfter.startup_screen === 'logo' && bAfter.active_logo === 'logo-prova' && (await api(B, '/api/docs')).json.some((d) => d.name === 'foglio B'), JSON.stringify({ s: bAfter.startup_screen, l: bAfter.active_logo }));
  wb2.close();

  // Phones: a phone counts, and can do what the operator does.
  // Phones come from the LAN, not loopback: use this PC's LAN address when it has one.
  const lan = Object.values(os.networkInterfaces()).flat().find((i) => i.family === 'IPv4' && !i.internal)?.address;
  const P = lan ? `http://${lan}:7791` : A;
  const phone = await live(P, 'remote');
  await until(() => wa.state.phones === 1);
  check('remote: phone connects with no PIN', wa.state.phones === 1, `${wa.state.phones}`);
  const label = () => wa.state.slides?.[wa.state.index]?.label;
  let ps = await send(phone, { cmd: 'show_verse', book: 19, chapter: 1, verse: 1 });
  check('remote: phone puts Salmi 1:1 on air', ps.kind === 'bible' && !ps.logo && ps.slides?.[ps.index]?.reference?.startsWith('Salmi 1:1'), ps.slides?.[ps.index]?.reference);
  await send(phone, { cmd: 'next' });
  check('remote: phone next verse', label() === '1:2', label());
  await send(phone, { cmd: 'prev' });
  check('remote: phone previous verse', label() === '1:1', label());
  ps = await send(phone, { cmd: 'show_song', id: zeta });
  await send(phone, { cmd: 'next' });
  // An unrelated broadcast (a sync round's status) can be the message `send` waited for: wait for the state itself.
  await until(() => wa.state.song_id === zeta && wa.state.index === 1, 2000);
  check('remote: phone shows a song and moves to the next slide', wa.state.kind === 'song' && wa.state.song_id === zeta && wa.state.index === 1, JSON.stringify({ k: wa.state.kind, i: wa.state.index }));
  check('remote: phone blank', (await send(phone, { cmd: 'blank' })).blank === true);
  await send(phone, { cmd: 'blank' });
  check('remote: phone logo', (await send(phone, { cmd: 'logo' })).logo === true);
  await send(phone, { cmd: 'logo' });
  const pb = await api(P, '/api/bibles/use', { translation: 'Prova Uno' });
  check('remote: phone switches the active Bible', pb.status === 200 && (await api(A, '/api/bibles')).json.find((b) => b.active)?.translation === 'Prova Uno', `${pb.status}`);
  await api(A, '/api/bibles/use', { translation: 'Prova Due' });
  const pl = await api(P, '/api/logo', { active: '' });
  check('remote: phone picks the active logo', pl.status === 200 && pl.json.active_logo === '', `${pl.status}`);
  await api(A, '/api/logo', { active: 'logo-prova' });
  if (lan) check('remote: a phone cannot reach the PC-only routes (backups)', (await api(P, '/api/backups', {})).status === 403);
  if (lan) {
    const r = [await api(P, '/api/log'), await api(P, '/api/log/open', {}), await api(P, '/api/log/client', { view: 'remote', level: 'error', msg: 'x' })].map((x) => x.status);
    check('remote: a phone can neither read the log, open its folder nor write to it', r.every((x) => x === 403), JSON.stringify(r));
  }
  else console.log('SKIP  remote: PC-only routes from a phone (no LAN address)');
  if (lan) {
    const cur = (await api(A, '/api/settings')).json.settings;
    check('remote: a phone cannot change the settings (so not switch the remote off)', (await api(P, '/api/settings', { settings: { ...cur, remote: false }, base: cur })).status === 403);
    await setPc(A, { remote: false });
    await until(() => wa.state.phones === 0);
    const off = (await api(P, '/api/songbooks')).status;
    check('remote: switched off in Settings, phones are dropped and refused', wa.state.remote_off === true && wa.state.phones === 0 && off === 403, JSON.stringify({ off: wa.state.remote_off, phones: wa.state.phones, status: off }));
    check('remote: switched off, the PC itself still works', (await api(A, '/api/songbooks')).status === 200);
    await setPc(A, { remote: true });
    await until(() => !wa.state.remote_off);
    check('remote: back on, phones are served again', !wa.state.remote_off && (await api(P, '/api/songbooks')).status === 200);
  }
  phone.close();
  wa.close(); wb.close();

  // A failed backup stops sync. A third PC joins the folder, but its backups folder can't be written (a file in its
  // place): the daily backup fails, so its first round must not run.
  const C1 = await start('c', 7793);
  const cs = (await api(C1, '/api/settings')).json.settings;
  await api(C1, '/api/settings', { settings: { ...cs, startup_screen: 'theme' }, base: cs });
  await stop('c');
  const cDir = path.dirname(dbFile('c'));
  // A document is linked through the native dialog or a drop, so its list entry is written here, pointing at a file in place.
  const pdf = path.join(root, 'documenti', 'foglio.pdf');
  fs.mkdirSync(path.dirname(pdf));
  fs.writeFileSync(pdf, '%PDF-1.4\n%%EOF\n');
  // The core only sniffs a file's first bytes: a WebM header is enough to stand for a video.
  const video = path.join(root, 'documenti', 'clip.webm');
  fs.writeFileSync(video, Buffer.from([0x1a, 0x45, 0xdf, 0xa3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
  const docHash = 'a'.repeat(64), vidHash = 'b'.repeat(64);
  fs.mkdirSync(path.join(cDir, 'docs'), { recursive: true });
  fs.writeFileSync(path.join(cDir, 'docs', 'index.json'), JSON.stringify([
    { hash: docHash, path: pdf, name: 'foglio', kind: 'pdf', duration: 0, pages: 3, crops: [], fit: 'fit', trim: false, used: 2 },
    { hash: vidHash, path: video, name: 'clip', kind: 'video', duration: 30, pages: 1, crops: [], fit: 'fit', trim: false, used: 1 },
  ]));
  execFileSync('sqlite3', [dbFile('c'), `INSERT OR REPLACE INTO meta (key, value) VALUES ('sync_folder', '${folder}')`]);
  fs.rmSync(path.join(cDir, 'backups'), { recursive: true, force: true });
  fs.writeFileSync(path.join(cDir, 'backups'), 'not a folder');
  const C = await start('c', 7793);
  const wc = await live(C);
  check('startup: projector starts on the theme background when chosen', wc.state && !wc.state.blank && !wc.state.logo, JSON.stringify({ blank: wc.state?.blank, logo: wc.state?.logo }));
  const docs = async () => (await api(C, '/api/docs')).json;

  // PDF on air: pages, fit modes, zoom, trim; the layout is remembered per document.
  let cv = await send(wc, { cmd: 'show_doc', hash: docHash });
  check('pdf: on air from its first page', cv.kind === 'pdf' && cv.slides.length === 3 && cv.index === 0 && cv.pdf?.fit === 'fit', JSON.stringify({ k: cv.kind, n: cv.slides?.length }));
  cv = await send(wc, { cmd: 'next' });
  check('pdf: next page', cv.index === 1);
  cv = await send(wc, { cmd: 'pdf_view', fit: 'width' });
  check('pdf: fit width', cv.pdf.fit === 'width');
  cv = await send(wc, { cmd: 'pdf_view', zoom: 2, cx: 0.5, cy: 0.3 });
  check('pdf: zoom in and pan', cv.pdf.zoom === 2 && Math.abs(cv.pdf.cy - 0.3) < 0.01, JSON.stringify(cv.pdf));
  cv = await send(wc, { cmd: 'pdf_view', trim: true });
  check('pdf: trim white margins', cv.pdf.trim === true);
  const pdfEntry = (await docs()).find((x) => x.hash === docHash);
  check('pdf: fit and trim are remembered for that document', pdfEntry.fit === 'width' && pdfEntry.trim === true, JSON.stringify(pdfEntry));

  // Video: plays when put on air; Blank and Logo pause it; play shows it again.
  cv = await send(wc, { cmd: 'show_doc', hash: vidHash });
  check('video: starts playing when put on air', cv.kind === 'video' && cv.video?.playing === true, JSON.stringify(cv.video));
  cv = await send(wc, { cmd: 'blank' });
  check('video: Blank pauses it', cv.blank && cv.video.playing === false);
  cv = await send(wc, { cmd: 'video', play: true });
  check('video: play shows it again', !cv.blank && cv.video.playing === true);
  cv = await send(wc, { cmd: 'video', pos: 12 });
  check('video: seek', Math.abs(cv.video.pos - 12) < 1, `${cv.video.pos}`);
  cv = await send(wc, { cmd: 'logo' });
  check('video: Logo pauses it', cv.logo && cv.video.playing === false);
  await send(wc, { cmd: 'logo' });

  check('documents: a PDF is used where it is on the PC', (await docs()).length === 2 && !(await docs())[0].missing && !(await docs()).some((x) => x.missing) && !JSON.stringify(await docs()).includes('documenti'), JSON.stringify(await docs()));
  fs.renameSync(pdf, pdf + '.spostato');
  check('documents: a moved or deleted file shows as not found', (await docs()).find((x) => x.hash === docHash)?.missing === true);
  fs.renameSync(pdf + '.spostato', pdf);
  const closed = await api(C, `/api/docs/${docHash}/delete`, {});
  check('documents: Close takes it off the list and never touches the file', closed.status === 200 && !(await docs()).some((x) => x.hash === docHash) && fs.existsSync(pdf));
  await until(() => wc.state?.sync?.backup_error);
  await api(C, '/api/sync/now', {});
  await wait(1500);
  check('backups: a failed backup is shown', wc.state.sync?.state === 'error' && wc.state.sync.backup_error.startsWith('Backup non riuscito'), JSON.stringify(wc.state.sync));
  check('log: a failed backup leaves its reason in the log file', logOf('c').includes('Backup non riuscito'), logOf('c').slice(-300));
  const cLog = (await api(C, '/api/sync/log')).json;
  const cSongs = (await api(C, `/api/songs?book=${encodeURIComponent('Raccolta prova')}`)).json;
  // The log notes the failed backup as a round with its error; nothing may be pushed or brought in.
  check('backups: no sync round runs after a failed backup', cLog.every((r) => r.error.startsWith('Backup non riuscito') && !r.pushed && !r.applied.length) && cSongs.length === 0, JSON.stringify(cLog).slice(0, 200));
  wc.close();

  // Update: a backup comes before installing. A local latest.json offers a newer version whose download fails its
  // signature check: the backup must already be there, and the app keeps running (debug builds read CD_UPDATE_URL).
  const { createServer } = await import('node:http');
  const feed = createServer((req, res) => {
    if (req.url === '/new') return res.end('not an installer');
    const p = { signature: 'bm90IGEgc2lnbmF0dXJl', url: 'http://127.0.0.1:7795/new' };
    res.setHeader('content-type', 'application/json');
    res.end(JSON.stringify({ version: '99.0.0', notes: 'prova', platforms: Object.fromEntries(['linux-x86_64', 'linux-x86_64-appimage', 'windows-x86_64', 'windows-x86_64-nsis', 'darwin-x86_64', 'darwin-aarch64'].map((k) => [k, p])) }));
  }).listen(7795, '127.0.0.1');
  const D = await start('d', 7794, { CD_UPDATE_URL: 'http://127.0.0.1:7795/latest.json' });
  const updates = async () => (await api(D, '/api/backups')).json.list.filter((b) => (b.name ?? b).includes('-update'));
  const found = await api(D, '/api/update/check', {});
  const inst = await api(D, '/api/update/install', {});
  check('updates: a backup is taken before installing (a bad download changes nothing else)', found.json?.found === true && inst.status >= 400 && (await updates()).length === 1 && (await api(D, '/api/songbooks')).status === 200, JSON.stringify({ found: found.json, inst: inst.status, b: (await updates()).length }));
  feed.close();

  // Daily backup on a new day, with the app left running and sync off: the day's automatic backup is moved back to
  // yesterday (as if the PC had been on since then); the next round must take today's.
  const dBackups = path.join(path.dirname(dbFile('d')), 'backups');
  const autos = () => (api(D, '/api/backups')).then((r) => r.json.list.filter((b) => b.kind === 'auto'));
  const [today] = await autos();
  const yesterday = new Date(Date.parse(today.at.slice(0, 10)) - 86400e3).toISOString().slice(0, 10) + today.at.slice(10);
  fs.renameSync(path.join(dBackups, `library-${today.at}.sqlite`), path.join(dBackups, `library-${yesterday}.sqlite`));
  await api(D, '/api/sync/now', {});
  await until(async () => (await autos()).length === 2);
  const days = (await autos()).map((b) => b.at.slice(0, 10));
  check('backups: a PC left on overnight takes the new day\'s backup on its next round', days.length === 2 && days[0] === today.at.slice(0, 10) && days[1] === yesterday.slice(0, 10), JSON.stringify(days));
  // Rotation: an old backup that can't be deleted (here a folder with a backup's name) must leave a trace.
  const stuck = 'library-2000-01-01_000000.sqlite';
  fs.mkdirSync(path.join(dBackups, stuck));
  await api(D, '/api/backups/keep', { n: 1 });
  check('log: an old backup that cannot be deleted is logged', fs.existsSync(path.join(dBackups, stuck)) && await until(() => logOf('d').includes(stuck)), logOf('d').slice(-300));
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
