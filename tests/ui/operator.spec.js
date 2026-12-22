// Operator window: picking a song, progress bar, shortcuts (and none while typing), help sheet, column widths.
import { test, expect } from '@playwright/test';
import { state, send, songId, openBook } from './core.js';

test.beforeEach(async ({ page }) => {
  await send({ cmd: 'show_verse', book: 19, chapter: 1, verse: 1 }); // something else on air, not blank or logo
  await page.goto('/#/operator');
  await openBook(page);
});

test('a click on a song puts it on air; the progress bar follows the slide', async ({ page }) => {
  await page.locator('.left button.song', { hasText: 'Primo canto' }).click();
  await expect.poll(async () => (await state()).song_id).toBe(await songId('Primo canto'));
  const bar = page.locator('.mid [role=progressbar]');
  await expect(bar).toHaveAttribute('aria-valuenow', '33');
  await page.keyboard.press('ArrowRight');
  await expect(bar).toHaveAttribute('aria-valuenow', '67');
  await page.keyboard.press('End');
  await expect(bar).toHaveAttribute('aria-valuenow', '100');
});

test('B and L toggle blank and logo; digits pick a verse', async ({ page }) => {
  await page.locator('.left button.song', { hasText: 'Primo canto' }).click();
  await expect(page.locator('.mid [role=progressbar]')).toHaveAttribute('aria-valuenow', '33'); // the page has the song too
  await page.keyboard.press('3');
  await expect.poll(async () => (await state()).index).toBe(2);
  await page.keyboard.press('b');
  await expect.poll(async () => (await state()).blank).toBe(true);
  await expect(page.getByRole('button', { name: /Schermo vuoto/ })).toHaveClass(/\bon\b/);
  await page.keyboard.press('b');
  await expect.poll(async () => (await state()).blank).toBe(false);
  await page.keyboard.press('l');
  await expect.poll(async () => (await state()).logo).toBe(true);
  await page.keyboard.press('l');
  await expect.poll(async () => (await state()).logo).toBe(false);
});

test('under Schermo vuoto the slide that will come back stays framed as Next moves it', async ({ page }) => {
  await page.locator('.left button.song', { hasText: 'Primo canto' }).click();
  await page.keyboard.press('b');
  await expect.poll(async () => (await state()).blank).toBe(true);
  await page.keyboard.press('ArrowRight');
  const cur = page.locator('.mid button.card.cur');
  await expect(cur).toHaveClass(/\bheld\b/);
  await expect(cur).toContainText('seconda strofa uno');
  await expect(cur).not.toContainText('IN ONDA');
  await expect(cur).toContainText('NASCOSTA');
  await page.keyboard.press('b');
  await expect(cur).not.toHaveClass(/\bheld\b/);
});

test('no bare-letter shortcut fires while typing in the search box', async ({ page }) => {
  await page.keyboard.press('Alt+k');
  const box = page.locator('#song-q');
  await expect(box).toBeFocused();
  await page.keyboard.type('bl');
  await expect(box).toHaveValue('bl');
  const s = await state();
  expect([s.blank, s.logo]).toEqual([false, false]);
});

test('Alt 1-3 switch tabs; ? opens the help sheet with the shortcuts, Esc closes it', async ({ page }) => {
  await page.keyboard.press('Control+2'); // Ctrl is left to text editing and the webview
  await expect(page.locator('header .tabs button.primary')).toHaveText(/Canti/);
  await page.keyboard.press('Alt+2');
  await expect(page.locator('header .tabs button.primary')).toHaveText(/Bibbia/);
  await page.keyboard.press('Alt+1');
  await expect(page.locator('header .tabs button.primary')).toHaveText(/Canti/);
  await page.locator('.mid').click({ position: { x: 5, y: 5 } }); // focus off the song button
  await page.keyboard.press('?');
  const sheet = page.getByRole('dialog', { name: 'Tasti rapidi' });
  await expect(sheet).toBeVisible();
  for (const k of ['Alt K', 'Alt E', 'Alt ,', 'Esc']) await expect(sheet).toContainText(k);
  await page.keyboard.press('Escape');
  await expect(sheet).toBeHidden();
});

test('Alt E opens the song on air in the editor', async ({ page }) => {
  await page.locator('.left button.song', { hasText: 'Secondo canto' }).click();
  await expect(page.locator('.mid h1')).toContainText('Secondo canto'); // the page has it on air too
  await page.keyboard.press('Alt+e');
  await expect(page.getByPlaceholder('Titolo del canto')).toHaveValue('Secondo canto');
});

test('the columns are resizable and remembered', async ({ page }) => {
  const cols = page.locator('.cols');
  const left = async () => +(await cols.evaluate((el) => el.style.gridTemplateColumns)).match(/(\d+)px\) 6px/)[1];
  const before = await left();
  await page.getByRole('separator', { name: 'Ridimensiona la colonna sinistra' }).focus();
  await page.keyboard.press('ArrowLeft');
  await page.keyboard.press('ArrowLeft');
  expect(await left()).toBe(before - 32);
  // Dragging works too.
  const sep = await page.getByRole('separator', { name: 'Ridimensiona la colonna sinistra' }).boundingBox();
  await page.mouse.move(sep.x + 3, sep.y + 100);
  await page.mouse.down();
  await page.mouse.move(sep.x + 23, sep.y + 100, { steps: 4 });
  await page.mouse.up();
  expect(await left()).toBe(before - 12);
  await page.reload();
  expect(await left()).toBe(before - 12);
  await page.evaluate(() => localStorage.removeItem('churchdisplay-widths'));
});
