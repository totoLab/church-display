// Settings → Cronologia: what changed lately, on this PC or another one, and «Riporta com'era».
import { test, expect } from '@playwright/test';
import { api, setSettings, songId } from './core.js';

const BOOK = 'Raccolta cronologia';
let before;
test.beforeAll(async () => (before = (await api('/api/settings')).settings));
test.afterAll(async () => {
  await setSettings(() => ({ book_colors: before.book_colors, logos: before.logos }));
  for (const s of await api(`/api/songs?book=${encodeURIComponent(BOOK)}`)) await api(`/api/songs/${s.id}/delete`, {});
});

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
  await api('/api/songs', { id: '', title: 'Canto cronologia', book: BOOK, number: 1, sections: [{ label: 'S1', text: 'testo' }] });
  await open(page);
  const r = row(page, 'Canto cronologia');
  await expect(r).toContainText('Canto nuovo');
  await undo(r).click();
  await expect(r).toContainText('Eliminare «1. Canto cronologia');
  await r.getByRole('button', { name: 'No', exact: true }).click();
  expect(await songId('Canto cronologia')).toBeTruthy();
  await undo(r).click();
  await r.getByRole('button', { name: 'Sì, elimina' }).click();
  await expect.poll(() => songId('Canto cronologia')).toBeFalsy();
  await expect(r).toContainText('Canto eliminato');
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
  await expect(row(page, '1300 canti nuovi')).toHaveCount(1);
  await expect(undo(row(page, '1300 canti nuovi'))).toHaveCount(0);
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
