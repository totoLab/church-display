// Settings: the version in the corner, «Controlla ora», Tema per contenuto, Loghi, Importa (VideoPsalm songs, the
// getBible list from a recorded copy: no network in the checks).
import { test, expect } from '@playwright/test';
import fs from 'node:fs';
import { api, setSettings, songId } from './core.js';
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
  await page.keyboard.press('Control+,');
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
  await expect(page.locator('.file', { hasText: 'di-nuovo.json' })).toContainText('2 già presenti');
  await expect(go).toBeDisabled();
});

// A recorded slice of getBible's translations.json (the fields the page reads).
const CATALOG = {
  ita1: { abbreviation: 'ita1', translation: 'Riveduta Prova', lang: 'it', language: 'Italian', distribution_license: 'Public Domain' },
  ita2: { abbreviation: 'ita2', translation: 'Diodati Prova', lang: 'it', language: 'Italian', distribution_license: 'Public Domain' },
  kjv: { abbreviation: 'kjv', translation: 'King James Prova', lang: 'en', language: 'English', distribution_license: 'Public Domain' },
};
test('Importa: the getBible list is filtered by language, Italian first', async ({ page }) => {
  await page.route('https://api.getbible.net/v2/translations.json', (r) => r.fulfill({ json: CATALOG }));
  await open(page, 'Importa');
  const names = page.locator('label.lang ~ .bibles .bible .name b'); // the download list, not the saved Bibles
  await expect(names).toHaveText(['Diodati Prova', 'Riveduta Prova']);
  await page.locator('label.lang select').selectOption('en');
  await expect(names).toHaveText(['King James Prova']);
});
