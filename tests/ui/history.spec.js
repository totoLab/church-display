// Settings → Cronologia: what changed lately, on this PC or another one, and «Riporta com'era».
import { test, expect } from '@playwright/test';
import { api, setSettings, songId } from './core.js';

// New names for every test: the page also lists what earlier tests (or the other browser) did to theirs.
let BOOK, SONG, before;
test.beforeEach(() => ([BOOK, SONG] = ['Raccolta', 'Canto'].map((x) => `${x} cronologia ${Date.now()}`)));
test.beforeAll(async () => (before = (await api('/api/settings')).settings));
test.afterEach(async () => {
  for (const s of await api(`/api/songs?book=${encodeURIComponent(BOOK)}`)) await api(`/api/songs/${s.id}/delete`, {});
});
test.afterAll(() => setSettings(() => ({ book_colors: before.book_colors, logos: before.logos })));

async function open(page) {
  await page.goto('/#/operator');
  await page.keyboard.press('Alt+,');
  await page.keyboard.press('Alt+9');
  await expect(page.locator('nav button.cur')).toContainText('Cronologia');
}
const row = (page, text) => page.locator('.changes li', { hasText: text });
const undo = (r) => r.getByRole('button', { name: 'Riporta com’era' });
const color = async () => (await api('/api/settings')).settings.book_colors[BOOK];

test('a songbook colour: goes back, «Annulla» brings the change back, filters narrow the list', async ({ page }) => {
  await setSettings((s) => ({ book_colors: { ...s.book_colors, [BOOK]: '#112233' } }));
  await open(page);
  await expect(row(page, BOOK)).toContainText('questo PC');
  await page.getByRole('button', { name: 'Loghi', exact: true }).click();
  await expect(row(page, BOOK)).toHaveCount(0);
  await page.getByRole('button', { name: 'Colori', exact: true }).click();
  await undo(row(page, BOOK)).click();
  await expect.poll(color).toBeUndefined();
  await expect(row(page, BOOK)).toHaveCount(0);
  await page.locator('.toast').getByRole('button', { name: 'Annulla' }).click();
  await expect.poll(color).toBe('#112233');
  await expect(page.locator('.toast')).toHaveCount(0);
  await expect(row(page, BOOK)).toHaveCount(1);
});

test('a new song: going back deletes it, so it asks first', async ({ page }) => {
  await api('/api/songs', { id: '', title: SONG, book: BOOK, number: 1, sections: [{ label: 'S1', text: 'testo' }] });
  await open(page);
  const r = row(page, SONG);
  await expect(r).toContainText('Canto nuovo');
  await undo(r).click();
  await expect(r).toContainText(`Eliminare «1. ${SONG}`);
  await r.getByRole('button', { name: 'No', exact: true }).click();
  expect(await songId(SONG)).toBeTruthy();
  await undo(r).click();
  await r.getByRole('button', { name: 'Sì, elimina' }).click();
  await expect.poll(() => songId(SONG)).toBeFalsy();
  await expect(r).toContainText('Canto eliminato');
});

test('a click on a row shows what changed: lyrics line by line, theme settings, logo', async ({ page }) => {
  const change = { mine: false, machine: 'abcd1234', hlc: 'h', to: 'b', before: null, after: null, count: 1, at: Date.now(), action: 'edit' };
  await page.route('**/api/changes', (r) => r.fulfill({ json: [
    { ...change, kind: 'song', id: 's', label: '1. Uno (R)' }, { ...change, kind: 'theme', id: 't', label: 'Sera' },
    { ...change, kind: 'logo', id: 'l', label: 'Stemma', action: 'new' }, { ...change, kind: 'bible_theme', id: '', label: '' }] }));
  const lyr = (title, ...text) => ({ title, number: 1, book: 'R', sections: text.map((x, i) => ({ label: `S${i + 1}`, text: x })) });
  const sides = {
    song: [lyr('Uno', 'resta\nvecchia riga', 'seconda'), lyr('Uno bis', 'resta\nnuova riga', 'seconda')],
    theme: [{ ...before.themes[0], size: 100, italic: false }, { ...before.themes[0], size: 120, italic: true }],
    logo: [null, { id: 'l', name: 'Stemma', image: '', full: false, plain: true }],
  };
  await page.route('**/api/changes/diff?*', (r) => { const [b, a] = sides[new URL(r.request().url()).searchParams.get('kind')]; return r.fulfill({ json: { before: b, after: a } }); });
  await open(page);
  const song = row(page, '1. Uno (R)'), head = song.locator('button.open');
  const left = async (r) => (await r.locator('b').first().boundingBox()).x;
  expect(Math.abs((await left(song)) - (await left(row(page, 'Bibbia'))))).toBeLessThan(6); // names line up, clickable or not
  await head.click();
  await expect(head).toHaveAttribute('aria-expanded', 'true');
  await expect(song.locator('.fields')).toHaveText(/Titolo\s*Uno\s*→\s*Uno bis/);
  await expect(song.locator('del')).toHaveText(['vecchia riga']);
  await expect(song.locator('ins')).toHaveText(['nuova riga']);
  await expect(song.locator('.lines')).toContainText('resta');
  await row(page, 'Sera').locator('button.open').click();
  await expect(song.locator('.lines')).toHaveCount(0); // one open at a time
  await expect(row(page, 'Sera').locator('.fields')).toHaveText(/Grandezza\s*100%\s*→\s*120%\s*Corsivo\s*no\s*→\s*sì/);
  await expect(row(page, 'Sera').locator('.shot')).toHaveCount(2);
  await row(page, 'Stemma').locator('button.open').click();
  await expect(row(page, 'Stemma').locator('.shot')).toHaveCount(1);
  await row(page, 'Stemma').locator('button.open').click();
  await expect(page.locator('.shot')).toHaveCount(0);
  await expect(row(page, 'Bibbia').locator('button.open')).toHaveCount(0); // the row already says it all
});

test('changes from other PCs name the PC; an import is one row without a button; a refusal is shown', async ({ page }) => {
  const at = Date.now(), base = { mine: false, machine: 'abcd1234', hlc: 'h', to: '', before: null, after: null, count: 1, at, id: 'x' };
  await page.route('**/api/changes', (r) => r.fulfill({ json: [
    { ...base, kind: 'bible_theme', id: '', label: '', action: 'edit', after: before.default_theme },
    { ...base, kind: 'song', id: 'y', label: '1. Uno (R)', action: 'new', count: 1300, at: at - 1000 },
    { ...base, kind: 'logo', label: 'Stemma', action: 'deleted', at: at - 86400e3 }] }));
  await page.route('**/api/changes/revert', (r) => r.fulfill({ status: 409, json: { error: 'modificato nel frattempo: guarda di nuovo la cronologia' } }));
  await open(page);
  await expect(page.locator('.changes h4')).toHaveText(['Oggi', 'Ieri']);
  await expect(row(page, 'Bibbia')).toContainText('PC abcd');
  await expect(row(page, 'Bibbia')).toContainText('Come il predefinito');
  await expect(row(page, /1\.?300 canti nuovi/)).toHaveCount(1);
  await expect(undo(row(page, /1\.?300 canti nuovi/))).toHaveCount(0);
  await undo(row(page, 'Stemma')).click();
  await expect(page.locator('.page .error')).toContainText('modificato nel frattempo');
});

test('Sincronizza leads to Cronologia', async ({ page }) => {
  await page.goto('/#/operator');
  await page.keyboard.press('Alt+,');
  await page.keyboard.press('Alt+6');
  await page.getByRole('button', { name: 'Vedi e annulla in Cronologia' }).click();
  await expect(page.locator('nav button.cur')).toContainText('Cronologia');
});

test.describe('English system', () => {
  test.use({ locale: 'en-GB' });
  test('the message after going back offers «Undo», not «Cancel»', async ({ page }) => {
    await setSettings((s) => ({ book_colors: { ...s.book_colors, [BOOK]: '#445566' } }));
    await page.goto('/#/operator');
    await page.keyboard.press('Alt+,');
    await page.keyboard.press('Alt+9');
    await row(page, BOOK).filter({ hasText: 'Colour' }).getByRole('button', { name: 'Put back' }).click();
    await expect(page.locator('.toast button')).toHaveText('Undo');
  });
});
