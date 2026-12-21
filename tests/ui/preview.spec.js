// Preview (Settings → Generale, per PC, default off): a pick opens off air; a slide click or Enter puts it on air;
// a double click goes straight on air; Esc goes back to what is on air. Phones follow the PC's setting.
import { test, expect } from '@playwright/test';
import { api, state, send, setSettings, songId, openBook } from './core.js';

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

test('switching the Bible works like picking a chapter: it opens in preview, the verse on air keeps its translation', async ({ page }) => {
  const books = [{ nr: 19, name: 'Salmi', chapters: [{ chapter: 1, verses: [1, 2, 3].map((verse) => ({ verse, text: `altra ${verse}` })) }] }];
  const was = (await api('/api/bibles')).find((b) => b.active).translation;
  await api('/api/bibles', JSON.stringify({ translation: 'Anteprima UI', books }));
  try {
    await page.goto('/#/operator');
    await page.locator('button[title="Ctrl 2"]').click();
    await page.locator('#bible-which').selectOption('Anteprima UI');
    await expect(page.locator('.mid .titles span')).toHaveText('Anteprima UI');
    await expect(page.locator('.mid .back')).toContainText('Versetto in onda');
    expect((await state()).subtitle).toBe(was);
    await page.locator('.mid button.card').nth(1).click();
    await expect.poll(async () => [(await state()).subtitle, (await state()).index]).toEqual(['Anteprima UI', 1]);
  } finally {
    await api('/api/bibles/use', { translation: was });
    await api('/api/bibles/delete', { translation: 'Anteprima UI' });
  }
});

test('going back from a Bible switch in preview puts the picker back on the translation on air', async ({ page }) => {
  const books = [{ nr: 19, name: 'Salmi', chapters: [{ chapter: 1, verses: [1, 2, 3].map((verse) => ({ verse, text: `altra ${verse}` })) }] }];
  const active = async () => (await api('/api/bibles')).find((b) => b.active).translation;
  const was = await active();
  await api('/api/bibles', JSON.stringify({ translation: 'Anteprima UI', books }));
  try {
    await page.goto('/#/operator');
    await page.locator('button[title="Ctrl 2"]').click();
    for (const back of [() => page.locator('.mid .back').click(), () => page.keyboard.press('Escape')]) {
      await page.locator('#bible-which').selectOption('Anteprima UI');
      await expect(page.locator('.mid .titles span')).toHaveText('Anteprima UI');
      await back();
      await expect(page.locator('#bible-which')).toHaveValue(was);
      await expect.poll(active).toBe(was);
      expect((await state()).subtitle).toBe(was);
    }
  } finally {
    await api('/api/bibles/use', { translation: was });
    await api('/api/bibles/delete', { translation: 'Anteprima UI' });
  }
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
