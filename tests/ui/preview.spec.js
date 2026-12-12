// Preview (Settings → Generale, per PC, default off): a pick opens off air; a slide click or Enter puts it on air;
// a double click goes straight on air; Esc goes back to what is on air. Phones follow the PC's setting.
import { test, expect } from '@playwright/test';
import { state, send, setSettings, songId, openBook } from './core.js';

test.beforeAll(() => setSettings(() => ({ preview: true })));
test.afterAll(() => setSettings(() => ({ preview: false })));
test.beforeEach(() => send({ cmd: 'show_verse', book: 19, chapter: 1, verse: 1 }));

test('a click opens the song in preview, off air; a click on a slide puts that slide on air', async ({ page }) => {
  await page.goto('/#/operator');
  await openBook(page);
  await page.locator('.left button.song', { hasText: 'Primo canto' }).click();
  await expect(page.locator('.mid h1')).toContainText('Primo canto');
  await expect(page.locator('.mid .back')).toContainText('Versetto in onda');
  expect((await state()).kind).toBe('bible');
  await page.locator('.mid button.card').nth(1).click();
  await expect.poll(async () => (await state()).song_id).toBe(await songId('Primo canto'));
  expect((await state()).index).toBe(1);
});

test('Enter puts the preview on air; Esc goes back to what is on air', async ({ page }) => {
  await page.goto('/#/operator');
  await openBook(page);
  await page.locator('.left button.song', { hasText: 'Secondo canto' }).click();
  await expect(page.locator('.mid h1')).toContainText('Secondo canto');
  await page.keyboard.press('Escape');
  await expect(page.locator('.mid h1')).toHaveText(/Salmi/);
  expect((await state()).kind).toBe('bible');
  await page.locator('.left button.song', { hasText: 'Secondo canto' }).click();
  await expect(page.locator('.mid h1')).toContainText('Secondo canto');
  await page.keyboard.press('Enter');
  await expect.poll(async () => (await state()).song_id).toBe(await songId('Secondo canto'));
});

test('a double click sends the song straight on air', async ({ page }) => {
  await page.goto('/#/operator');
  await openBook(page);
  await page.locator('.left button.song', { hasText: 'Terzo canto' }).dblclick();
  await expect.poll(async () => (await state()).song_id).toBe(await songId('Terzo canto'));
  await expect(page.locator('.mid .badge')).toHaveCount(0);
  await expect(page.locator('.mid .back')).toContainText('Slide in onda');
});

test('phone: a pick opens in the In onda tab off air; a tap on a slide puts it on air', async ({ browser }) => {
  const phone = await browser.newPage({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  await phone.goto('/#/remote');
  await phone.locator('nav button', { hasText: 'Canti' }).tap();
  await openBook(phone, 'body');
  await phone.locator('button.song', { hasText: 'Primo canto' }).tap();
  await expect(phone.locator('header .badge')).toBeVisible();
  expect((await state()).kind).toBe('bible');
  await phone.locator('.scroll button.card').nth(2).tap();
  await expect.poll(async () => [(await state()).song_id, (await state()).index]).toEqual([await songId('Primo canto'), 2]);
  await phone.close();
});
