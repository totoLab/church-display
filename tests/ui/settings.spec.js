// Settings: the version in the corner, «Controlla ora», Tema per contenuto, Loghi, Importa (VideoPsalm songs, the
// getBible list from a recorded copy: no network in the checks).
import { test, expect } from '@playwright/test';
import fs from 'node:fs';
import { CORE, api, send, setSettings, songId, state } from './core.js';
import { png } from './fixtures.js';

const version = JSON.parse(fs.readFileSync('package.json', 'utf8')).version;
let before;
test.beforeAll(async () => (before = (await api('/api/settings')).settings));
test.afterAll(async () => {
  await setSettings(() => ({ book_themes: before.book_themes, book_colors: before.book_colors, logos: before.logos }));
  await api('/api/logo', { active: before.active_logo });
});

async function open(page, tab) {
  await page.goto('/#/operator');
  await page.keyboard.press('Alt+,');
  await page.locator('nav button', { hasText: tab }).click();
}

test('the app version sits in the bottom-left corner, under the tabs', async ({ page }) => {
  await open(page, 'Generale');
  const v = page.locator('.app-version');
  await expect(v).toHaveText(`ChurchDisplay ${version}`);
  const b = await v.boundingBox(), { height: H } = page.viewportSize();
  expect(b.x).toBeLessThan(40);
  expect(b.y).toBeGreaterThan(H * 0.8);
  const tabs = await page.locator('nav button').last().boundingBox();
  expect(b.y).toBeGreaterThan(tabs.y);
});

test('Generale: one column of groups, icon + plain title, settings hanging from a line, no boxes, per-PC scope as a tag', async ({ page }) => {
  await page.setViewportSize({ width: 1366, height: 768 });
  await open(page, 'Generale');
  const groups = page.locator('.page section.group');
  await expect(groups).toHaveCount(6);
  const xs = new Set();
  for (const g of await groups.all()) {
    await expect(g.locator('h3')).toHaveCount(1);
    await expect(g).toHaveCSS('border-top-width', '0px');
    await expect(g).toHaveCSS('background-color', 'rgba(0, 0, 0, 0)');
    await expect(g.locator('h3')).toHaveCSS('border-left-width', '0px');
    await expect(g.locator('h3')).toHaveCSS('background-color', 'rgba(0, 0, 0, 0)');
    await expect(g.locator('h3 > svg.icon:first-child')).toHaveCount(1);
    await expect(g.locator('> .items')).toHaveCSS('border-left-width', '2px');
    xs.add(Math.round((await g.boundingBox()).x));
  }
  expect(xs.size).toBe(1);
  await expect(page.locator('h3').getByRole('img', { name: 'Solo questo PC' })).toHaveCount(5);
});

test('every Settings tab says who its settings apply to, with a scope tag', async ({ page }) => {
  const scopes = {
    Temi: ['Tutti i PC sincronizzati'],
    'Tema per contenuto': ['Tutti i PC sincronizzati'],
    Loghi: ['Tutti i PC sincronizzati'],
    Schermo: ['Solo questo PC', 'Solo questo PC'],
    Sincronizza: ['Solo questo PC'],
    Importa: ['Tutti i PC sincronizzati', 'Tutti i PC sincronizzati', 'Tutti i PC sincronizzati'],
    Backup: ['Solo questo PC'],
  };
  await open(page, 'Generale');
  for (const [tab, want] of Object.entries(scopes)) {
    await page.locator('nav button', { hasText: tab }).click();
    // Icons only: the words are the tooltip and the accessible name.
    const tags = page.locator('.content .scope:visible');
    await expect(tags, tab).toHaveCount(want.length);
    for (const [i, label] of want.entries()) {
      await expect(tags.nth(i), tab).toHaveAccessibleName(label);
      await expect(tags.nth(i), tab).toHaveAttribute('title', label);
      await expect(tags.nth(i), tab).toHaveText('');
      await expect(tags.nth(i).locator('svg.icon'), tab).toHaveCount(1);
    }
    // Beside a heading (not a Generale group, a flex row with its own gap) the tag always sits 10px off.
    for (const tag of await page.locator('.content :not(.group) > h3 .scope:visible').all())
      await expect(tag, tab).toHaveCSS('margin-left', '10px');
  }
});

test('switching the remote off hides the QR in the operator window, and back on shows it', async ({ page }) => {
  await open(page, 'Generale');
  const sw = page.getByLabel('I telefoni possono fare da telecomando');
  await expect(sw).toBeChecked();
  try {
    await sw.uncheck();
    await expect.poll(async () => (await state()).remote_off).toBe(true);
    await page.keyboard.press('Escape');
    await expect(page.getByRole('img', { name: 'Codice QR del telecomando' })).toHaveCount(0);
    await expect(page.locator('.status.remote-off')).toHaveText('Telecomando disattivato');
  } finally {
    await setSettings(() => ({ remote: true }));
  }
  await expect(page.getByRole('img', { name: 'Codice QR del telecomando' })).toBeVisible();
  await expect(page.locator('.status.remote-off')).toHaveCount(0);
});

test('with autosave off, the remote and update-check switches wait for «Salva»', async ({ page }) => {
  await open(page, 'Generale');
  const saved = async () => (await api('/api/settings')).settings;
  try {
    await page.getByLabel('Impostazioni: salva ogni modifica subito').uncheck();
    await page.getByLabel('I telefoni possono fare da telecomando').uncheck();
    await page.getByLabel('Controlla aggiornamenti').uncheck();
    await page.waitForTimeout(600); // past the autosave debounce: nothing may have been sent
    expect((await saved()).remote).toBe(true);
    expect((await saved()).update_auto).toBe(true);
    expect((await state()).remote_off).toBe(false);
    await page.keyboard.press('Alt+s');
    await expect.poll(async () => (await state()).remote_off).toBe(true);
    expect((await saved()).update_auto).toBe(false);
  } finally {
    await setSettings(() => ({ remote: true, update_auto: true }));
  }
});

test('«Controlla ora» asks the core and says what it found', async ({ page }) => {
  let asked = 0;
  await page.route('**/api/update/check', (r) => (asked++, r.fulfill({ json: { found: false } })));
  await open(page, 'Generale');
  await page.getByRole('button', { name: 'Controlla ora' }).click();
  await expect(page.getByText('Hai già l’ultima versione.')).toBeVisible();
  expect(asked).toBe(1);
});

test('Registro: «Copia il registro» copies this PC\'s log, «Apri la cartella» asks the core', async ({ page }) => {
  // The clipboard is recorded on the page (WebKit can't grant clipboard access); the folder is never really opened.
  await page.addInitScript(() => (navigator.clipboard.writeText = async (t) => void (window.copied = t)));
  let opened = 0;
  await page.route('**/api/log/open', (r) => (opened++, r.fulfill({ json: {} })));
  await open(page, 'Generale');
  await page.getByRole('button', { name: 'Copia il registro' }).click();
  await expect(page.getByText('Registro copiato: incollalo in un messaggio.')).toBeVisible();
  expect(await page.evaluate(() => window.copied)).toMatch(/library .* songs/);
  await page.getByRole('button', { name: 'Apri la cartella' }).click();
  await expect.poll(() => opened).toBe(1);
});

test('Backup: «Fai un backup ora» from this PC goes through (PC-only routes accept the PC\'s own pages)', async ({ page }) => {
  // A real POST to a PC-only route through Vite's proxy, nothing intercepted: the dev window works this way.
  const count = async () => (await api('/api/backups')).list.length;
  const n = await count();
  await open(page, 'Backup');
  await page.getByRole('button', { name: 'Fai un backup ora' }).click();
  await expect.poll(count).toBe(n + 1);
  await expect(page.getByText('Si può fare solo dal PC')).toHaveCount(0);
});

test('Tema per contenuto: a songbook gets its own theme and colour', async ({ page }) => {
  await open(page, 'Tema per contenuto');
  const row = page.locator('.bookrow').filter({ has: page.locator('xpath=preceding-sibling::span[1][normalize-space()="Raccolta UI"]') });
  await row.locator('select').selectOption(before.default_theme);
  await expect.poll(async () => (await api('/api/settings')).settings.book_themes['Raccolta UI']).toBe(before.default_theme);
  await row.getByLabel('Colore della raccolta').fill('#00aa55');
  await expect.poll(async () => (await api('/api/settings')).settings.book_colors['Raccolta UI']).toBe('#00aa55');
});

test('Loghi: adding a logo lists it, with name, full screen and background; the active logo is untouched', async ({ page }) => {
  await api('/api/logo', { active: '' });
  await open(page, 'Loghi');
  await page.locator('.lcard.add input[type=file]').setInputFiles({ name: 'stemma.png', mimeType: 'image/png', buffer: png(60, 30, [250, 200, 0]) });
  const logos = async () => (await api('/api/settings')).settings.logos;
  await expect.poll(async () => (await logos()).length).toBe(before.logos.length + 1);
  const name = page.locator('.ledit .lname input');
  await name.fill('Stemma prova');
  await name.press('Tab');
  await page.getByLabel('A schermo intero').check();
  await page.getByLabel('Sfondo del tema predefinito (invece del nero)').check();
  await expect.poll(async () => (await logos()).find((l) => l.name === 'Stemma prova')).toMatchObject({ full: true, plain: false });
  expect((await api('/api/settings')).settings.active_logo).toBe(''); // the list never picks the logo in use
});

test('Loghi: «Cambia immagine» replaces the picture of the same logo, keeping its name', async ({ page }) => {
  await open(page, 'Loghi');
  await page.locator('.lcard.add input[type=file]').setInputFiles({ name: 'vecchio.png', mimeType: 'image/png', buffer: png(40, 40, [0, 0, 250]) });
  const logos = async () => (await api('/api/settings')).settings.logos;
  await expect.poll(async () => (await logos()).some((l) => l.name === 'vecchio')).toBe(true);
  const old = (await logos()).find((l) => l.name === 'vecchio');
  const n = (await logos()).length;
  const name = page.locator('.ledit .lname input');
  await name.fill('Mio stemma');
  await name.press('Tab');
  await expect.poll(async () => (await logos()).find((l) => l.id === old.id)?.name).toBe('Mio stemma');
  await page.locator('.ledit input[type=file]').setInputFiles({ name: 'nuovo.png', mimeType: 'image/png', buffer: png(40, 40, [0, 250, 0]) });
  await expect.poll(async () => (await logos()).find((l) => l.id === old.id)?.image).not.toBe(old.image);
  expect((await logos()).length).toBe(n);
  expect((await logos()).find((l) => l.id === old.id).name).toBe('Mio stemma'); // the name stays
  await expect(name).toHaveValue('Mio stemma');
  await expect(page.locator('.lcard.cur b')).toHaveText('Mio stemma');
});

test('Importa: VideoPsalm songs the library lacks are added', async ({ page }) => {
  const vp = '{Text:"Raccolta import UI",Guid:"bk-ui",Songs:[{Guid:"ui-imp-1",ID:1,Text:"Importato UI uno",Verses:[{ID:1,Text:"riga uno"}]},{Guid:"ui-imp-2",ID:2,Text:"Importato UI due",Verses:[{ID:1,Text:"riga due"}]}]}';
  await page.route('https://api.getbible.net/**', (r) => r.fulfill({ json: {} }));
  await open(page, 'Importa');
  await page.locator('input[type=file][multiple]').setInputFiles({ name: 'raccolta.json', mimeType: 'application/json', buffer: Buffer.from(vp) });
  const go = page.getByRole('button', { name: /Importa \d+ cant/ });
  if (!(await songId('Importato UI uno'))) {
    await expect(go).toHaveText(/Importa 2 canti/);
    await go.click();
    await expect(page.getByText('2 canti aggiunti')).toBeVisible();
    expect(await songId('Importato UI due')).toBeTruthy();
  }
  // Again: nothing new to add.
  await page.locator('input[type=file][multiple]').setInputFiles({ name: 'di-nuovo.json', mimeType: 'application/json', buffer: Buffer.from(vp) });
  await expect(page.locator('.file', { hasText: 'Raccolta import UI' })).toContainText('2 già presenti');
  await expect(go).toBeDisabled();
});

test('Importa: files from other software give one row per songbook, and say which were not recognised', async ({ page }) => {
  await page.route('https://api.getbible.net/**', (r) => r.fulfill({ json: {} }));
  await open(page, 'Importa');
  // OpenSong song files have no extension.
  const song = (title) => ({ name: title, mimeType: 'application/octet-stream', buffer: Buffer.from(`<song><title>${title}</title><lyrics>[V1]\n riga di ${title}</lyrics></song>`) });
  const picker = page.locator('input[type=file][multiple]');
  await picker.setInputFiles([song('Aperto UI uno'), song('Aperto UI due'), { name: 'foto.png', mimeType: 'image/png', buffer: Buffer.from([137, 80, 0, 0]) }]);
  await expect(page.locator('.file.bad', { hasText: 'foto.png' })).toContainText('formato non riconosciuto');
  const row = page.locator('.file:not(.bad)');
  await expect(row).toHaveCount(1);
  await expect(row).toContainText('2 canti');
  if (!(await songId('Aperto UI uno'))) {
    await row.locator('.book input').fill('Raccolta aperta UI');
    await row.locator('.book input').press('Tab');
    await expect(row).toContainText('2 nuovi');
    await page.getByRole('button', { name: /Importa 2 canti/ }).click();
    await expect(page.getByText('2 canti aggiunti')).toBeVisible();
    expect(await songId('Aperto UI due')).toBeTruthy();
  }
});

// A recorded slice of getBible's translations.json (the fields the page reads).
const CATALOG = {
  ita1: { abbreviation: 'ita1', translation: 'Riveduta Prova', lang: 'it', language: 'Italian', distribution_license: 'Public Domain' },
  ita2: { abbreviation: 'ita2', translation: 'Diodati Prova', lang: 'it', language: 'Italian', distribution_license: 'Public Domain' },
  kjv: { abbreviation: 'kjv', translation: 'King James Prova', lang: 'en', language: 'English', distribution_license: 'Public Domain' },
};
test('Importa: the counts follow songs added elsewhere while the file is chosen', async ({ page }) => {
  const vp = (songs) => `{Text:"Raccolta conta UI",Guid:"bk-conta",Songs:[${songs.join(',')}]}`;
  const run = Date.now(); // deleted songs still count as present: new ids each run
  const a = `{Guid:"ui-conta-1-${run}",ID:1,Text:"Conta UI uno",Verses:[{ID:1,Text:"riga"}]}`;
  const b = `{Guid:"ui-conta-2-${run}",ID:2,Text:"Conta UI due",Verses:[{ID:1,Text:"riga"}]}`;
  await page.route('https://api.getbible.net/**', (r) => r.fulfill({ json: {} }));
  await open(page, 'Importa');
  await page.locator('input[type=file][multiple]').setInputFiles({ name: 'conta.json', mimeType: 'application/json', buffer: Buffer.from(vp([a, b])) });
  const go = page.getByRole('button', { name: /Importa \d+ cant/ });
  await expect(go).toHaveText(/Importa 2 canti/);
  await api('/api/import/songs', { files: [{ name: 'uno.json', data: Buffer.from(vp([a])).toString('base64') }], apply: true }); // another PC (or window) adds one
  await expect(page.locator('.file', { hasText: 'Raccolta conta UI' })).toContainText('1 già presente');
  await expect(go).toHaveText(/Importa 1 canto/);
  for (const t of ['Conta UI uno', 'Conta UI due']) if (await songId(t)) await api(`/api/songs/${await songId(t)}/delete`, {});
});

test('Importa: the getBible list is filtered by language, Italian first', async ({ page }) => {
  await page.route('https://api.getbible.net/v2/translations.json', (r) => r.fulfill({ json: CATALOG }));
  await open(page, 'Importa');
  const names = page.locator('label.lang ~ .bibles .bible .name b'); // the download list, not the saved Bibles
  await expect(names).toHaveText(['Diodati Prova', 'Riveduta Prova']);
  await page.locator('label.lang select').selectOption('en');
  await expect(names).toHaveText(['King James Prova']);
});

test('Generale: the language picker switches the menus (and back), the preview switch is saved', async ({ page }) => {
  await open(page, 'Generale');
  await page.locator('#ui-lang').selectOption('en');
  await expect(page.locator('nav button', { hasText: 'General' })).toBeVisible(); // reopened on the same tab, in English
  await page.locator('#ui-lang').selectOption('');
  await expect(page.locator('nav button', { hasText: 'Generale' })).toBeVisible(); // the system's: Italian here

  const preview = page.getByLabel('Un clic su un canto, un versetto o un documento lo apre in anteprima, non in onda');
  const saved = async () => (await api('/api/settings')).settings.preview;
  await preview.check();
  await expect.poll(saved).toBe(true);
  await preview.uncheck();
  await expect.poll(saved).toBe(false);
});

test('Schermo: what the projector shows at startup is picked on the page', async ({ page }) => {
  await open(page, 'Schermo');
  const saved = async () => (await api('/api/settings')).settings.startup_screen;
  for (const [label, v] of [['Logo', 'logo'], ['Sfondo del tema', 'theme'], ['Schermo vuoto', 'blank']]) {
    await page.locator('label.mon', { hasText: label }).locator('input[name=start]').check();
    await expect.poll(saved).toBe(v);
  }
});

test('Temi: an effect changed in the editor reaches the projector', async ({ page, context }) => {
  const { settings: s } = await api('/api/settings');
  const was = s.themes.find((t) => t.id === s.default_theme);
  await setSettings((x) => ({ themes: x.themes.map((t) => (t.id === x.default_theme ? { ...t, italic: false, transition: 'none' } : t)), book_themes: { ...x.book_themes, 'Raccolta UI': x.default_theme } }));
  await send({ cmd: 'show_song', id: await songId('Primo canto') });
  const out = await context.newPage();
  await out.goto('/#/output');
  await expect(out.locator('.fit')).toHaveCSS('font-style', 'normal');
  try {
    await open(page, 'Temi'); // opens on the default theme
    await page.getByLabel('Corsivo').check();
    await expect(out.locator('.fit')).toHaveCSS('font-style', 'italic');
  } finally {
    await setSettings((x) => ({ themes: x.themes.map((t) => (t.id === x.default_theme ? was : t)) }));
  }
});

test('Importa: a Bible from a file is added next to the others, the one in use stays', async ({ page }) => {
  const bibles = async () => api('/api/bibles');
  const active = (await bibles()).find((b) => b.active).translation;
  const books = [{ nr: 43, name: 'Giovanni', chapters: [{ chapter: 1, verses: [{ verse: 1, text: 'file uno' }, { verse: 2, text: 'file due' }] }] }];
  await page.route('https://api.getbible.net/**', (r) => r.fulfill({ json: {} }));
  await open(page, 'Importa');
  await page.locator('label', { hasText: 'Aggiungi da file…' }).locator('input').setInputFiles({ name: 'bibbia.json', mimeType: 'application/json', buffer: Buffer.from(JSON.stringify({ translation: 'Da file UI', books })) });
  await expect(page.getByText('«Da file UI» salvata (2 versetti)')).toBeVisible();
  await expect(page.locator('.bible .name b', { hasText: 'Da file UI' })).toBeVisible();
  const list = await bibles();
  expect(list.find((b) => b.translation === 'Da file UI')).toMatchObject({ active: false });
  expect(list.find((b) => b.active).translation).toBe(active);
  await api('/api/bibles/delete', { translation: 'Da file UI' });
});

// Backup names have one-second resolution: wait for the clock's next second so the next backup gets its own name.
const nextSecond = () => new Promise((r) => setTimeout(r, 1020 - (Date.now() % 1000)));

test('Backup: restoring a backup from the page brings the library back', async ({ page }) => {
  await api('/api/songs', { id: '', title: 'Canto backup UI', book: 'Raccolta UI', number: 90, sections: [{ label: 'S1', text: 'com\'era' }] });
  const id = await songId('Canto backup UI');
  await nextSecond();
  const snap = (await api('/api/backups', {})).list.find((b) => b.kind === 'manual').name;
  await api('/api/songs', { id, title: 'Canto backup UI', book: 'Raccolta UI', number: 90, sections: [{ label: 'S1', text: 'rovinato' }] });
  await nextSecond(); // the backup taken before restoring gets its own name

  await open(page, 'Backup');
  expect((await api('/api/backups')).list[0].name).toBe(snap); // newest first: the first row
  const row = page.locator('.round').first();
  await row.getByRole('button', { name: 'Ripristina' }).click();
  await row.locator('.actions').getByRole('button', { name: 'Ripristina' }).click();
  await expect(page.getByText(/Backup ripristinato: \d+ canti/)).toBeVisible();
  expect((await api(`/api/songs/${id}`)).song.sections[0].text).toBe('com\'era');
  expect((await api('/api/backups')).list.some((b) => b.kind === 'restore')).toBe(true);
  await api(`/api/songs/${id}/delete`, {});
});

test('Loghi: «In uso» follows a logo picked elsewhere; deleting a logo never changes the one in use', async ({ page }) => {
  const image = (await api('/api/assets', png(4, 4, [200, 0, 0]))).hash;
  const logo = (id, name) => ({ id, name, image, full: false, plain: true });
  await setSettings((s) => ({ logos: [...s.logos, logo('uso-a', 'Logo uso A'), logo('uso-b', 'Logo uso B')] }));
  await api('/api/logo', { active: 'uso-a' });
  const active = async () => (await api('/api/settings')).settings.active_logo;
  await open(page, 'Loghi');
  const card = (name) => page.locator('.lcard', { hasText: name });
  await expect(card('Logo uso A')).toContainText('In uso');
  await api('/api/logo', { active: 'uso-b' }); // the phone picks another one
  await expect(card('Logo uso B')).toContainText('In uso');
  await expect(card('Logo uso A')).not.toContainText('In uso');
  await card('Logo uso A').click();
  await page.getByRole('button', { name: 'Elimina', exact: true }).click();
  await expect.poll(async () => (await api('/api/settings')).settings.logos.some((l) => l.id === 'uso-a')).toBe(false);
  expect(await active()).toBe('uso-b'); // the phone's pick stays
  await card('Logo uso B').click();
  await page.getByRole('button', { name: 'Elimina', exact: true }).click();
  await expect.poll(async () => (await api('/api/settings')).settings.logos.some((l) => l.id === 'uso-b')).toBe(false);
  expect(await active()).toBe('uso-b'); // even the one in use: it shows as no logo until the list has it again
});

test('Temi eliminati follows the library: a theme brought back elsewhere leaves the list, so it can’t be restored over', async ({ page }) => {
  const gone = { ...before.themes[0], id: 'gone-ui', name: 'Tema sparito UI' };
  await setSettings((s) => ({ themes: [...s.themes, gone] }));
  await setSettings((s) => ({ themes: s.themes.filter((t) => t.id !== gone.id) }));
  await open(page, 'Temi');
  await page.getByRole('button', { name: 'Temi eliminati' }).click();
  await expect(page.locator('.card.gone', { hasText: gone.name })).toBeVisible();
  // Another PC restores it; its sync bumps the library (a song saved here does the same).
  const { hlc } = (await api('/api/themes/deleted')).find((d) => d.theme.id === gone.id);
  await api(`/api/themes/${gone.id}/restore`, { hlc });
  await api('/api/songs', { id: '', title: 'Canto temi UI', book: 'Raccolta UI', number: 91, sections: [{ label: 'S1', text: 'x' }] });
  await expect(page.locator('.card.gone', { hasText: gone.name })).toHaveCount(0);
  await api(`/api/songs/${await songId('Canto temi UI')}/delete`, {});
  await setSettings((s) => ({ themes: s.themes.filter((t) => t.id !== gone.id) }));
});

test('every Settings tab starts with a title', async ({ page }) => {
  await open(page, 'Generale');
  for (const tab of ['Temi', 'Tema per contenuto', 'Loghi', 'Schermo', 'Sincronizza', 'Importa', 'Backup']) {
    await page.locator('nav button', { hasText: tab }).click();
    const first = tab === 'Schermo' ? 'Proiettore' : tab === 'Importa' ? 'Canti da un altro programma' : tab;
    await expect(page.locator('.content h3:visible').first(), tab).toContainText(first);
  }
});

test('Settings opens on the last tab used on this PC, Generale the first time', async ({ page }) => {
  await page.goto('/#/operator');
  await page.evaluate(() => localStorage.removeItem('churchdisplay-settings-tab'));
  await page.keyboard.press('Alt+,');
  await expect(page.locator('nav button.cur')).toContainText('Generale');
  await page.locator('nav button', { hasText: 'Loghi' }).click();
  await page.reload();
  await page.keyboard.press('Alt+,');
  await expect(page.locator('nav button.cur')).toContainText('Loghi');
});

// A 6000 px photo would cost memory on every screen and travel through the sync folder for nothing.
test('Loghi: a picture larger than 4K is scaled down on upload', async ({ page }) => {
  await open(page, 'Loghi');
  const before = (await api('/api/settings')).settings.logos;
  await page.locator('.lcard.add input[type=file]').setInputFiles({ name: 'enorme.png', mimeType: 'image/png', buffer: png(4000, 1000, [10, 20, 30]) });
  const added = async () => (await api('/api/settings')).settings.logos.find((l) => l.name === 'enorme');
  await expect.poll(added).toBeTruthy();
  const { image } = await added();
  const stored = Buffer.from(await (await fetch(`${CORE}/api/assets/${image}`)).arrayBuffer());
  const width = stored.readUInt32BE(16); // PNG header
  expect(width).toBe(3840);
  await setSettings(() => ({ logos: before }));
});

test('Loghi: a large animated picture is not scaled down, which would freeze it', async ({ page }) => {
  await open(page, 'Loghi');
  const before = (await api('/api/settings')).settings.logos;
  await page.locator('.lcard.add input[type=file]').setInputFiles({ name: 'mossa.png', mimeType: 'image/png', buffer: png(4000, 100, [1, 2, 3], true) });
  const added = async () => (await api('/api/settings')).settings.logos.find((l) => l.name === 'mossa');
  await expect.poll(added).toBeTruthy();
  const stored = Buffer.from(await (await fetch(`${CORE}/api/assets/${(await added()).image}`)).arrayBuffer());
  expect(stored.readUInt32BE(16)).toBe(4000);
  await setSettings(() => ({ logos: before }));
});

test('Temi: more themes with a background than are kept drawn all still show', async ({ page }) => {
  const before = (await api('/api/settings')).settings.themes;
  const many = await Promise.all(Array.from({ length: 16 }, async (_, i) => ({ ...before[0], id: `bg${i}`, name: `Sfondo ${i}`, blur: 10, bg_image: (await api('/api/assets', png(32, 18, [i * 15, 0, 0]))).hash })));
  await setSettings((s) => ({ themes: [...s.themes, ...many] }));
  await open(page, 'Temi');
  const imgs = page.locator('img.bg');
  await expect.poll(async () => (await imgs.count()) >= 16).toBe(true);
  await page.waitForTimeout(2000); // every one drawn
  expect(await imgs.evaluateAll((all) => all.filter((i) => !i.complete || !i.naturalWidth).length)).toBe(0);
  await setSettings(() => ({ themes: before }));
});
