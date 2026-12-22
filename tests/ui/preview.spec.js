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

// A second Bible shaped like the seed's (Salmi and Giovanni 1–3), with other text.
async function withSecondBible(run) {
  const books = [[19, 'Salmi'], [43, 'Giovanni']].map(([nr, name]) => ({
    nr, name, chapters: [1, 2, 3].map((chapter) => ({ chapter, verses: [1, 2, 3].map((verse) => ({ verse, text: `altra ${name} ${chapter}:${verse}` })) })),
  }));
  const was = await activeBible();
  await api('/api/bibles', JSON.stringify({ translation: 'Seconda UI', books }));
  try {
    await run(was);
  } finally {
    await api('/api/bibles/use', { translation: was });
    await api('/api/bibles/delete', { translation: 'Seconda UI' });
  }
}
const activeBible = async () => (await api('/api/bibles')).find((b) => b.active).translation;

test('phone: going back from a Bible switch in preview undoes it', async ({ browser }) => {
  await withSecondBible(async (was) => {
    const phone = await browser.newPage({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
    await phone.goto('/#/remote');
    await phone.locator('nav button', { hasText: 'Bibbia' }).tap();
    await phone.locator('#bible-which').selectOption('Seconda UI');
    await expect(phone.locator('header small')).toHaveText('Seconda UI');
    await phone.locator('nav button', { hasText: 'In onda' }).tap();
    await expect.poll(activeBible).toBe(was);
    expect((await state()).subtitle).toBe(was);
    await phone.close();
  });
});

test('a Bible switch is undone however the preview is left, even after opening a song', async ({ page }) => {
  await withSecondBible(async (was) => {
    await page.goto('/#/operator');
    await page.locator('button[title="Ctrl 2"]').click();
    await page.locator('#bible-which').selectOption('Seconda UI');
    await expect(page.locator('.mid .titles span')).toHaveText('Seconda UI');
    await page.locator('button[title="Ctrl 1"]').click();
    await openBook(page);
    await page.locator('.left button.song', { hasText: 'Primo canto' }).click();
    await expect(page.locator('.mid h1')).toContainText('Primo canto');
    await page.keyboard.press('Escape');
    await expect.poll(activeBible).toBe(was);
    await page.locator('button[title="Ctrl 2"]').click();
    await expect(page.locator('#bible-which')).toHaveValue(was);
  });
});

test('a Bible switch from elsewhere (sync, another device) is never undone by going back', async ({ page }) => {
  await withSecondBible(async (was) => {
    await api('/api/bibles/use', { translation: 'Seconda UI', keep_air: true }); // as sync leaves it: the old one stays on air
    await page.goto('/#/operator');
    await page.locator('button[title="Ctrl 2"]').click();
    await page.locator('.books button[title="Giovanni"]').click();
    await page.locator('.grid.chap button', { hasText: /^2$/ }).click();
    await page.locator('.grid.vers button', { hasText: /^1$/ }).click();
    await expect(page.locator('.mid .titles span')).toHaveText('Seconda UI');
    await page.keyboard.press('Escape');
    await expect(page.locator('.mid h1')).toHaveText(/Salmi/);
    await page.waitForTimeout(300);
    expect(await activeBible()).toBe('Seconda UI');
    expect((await state()).subtitle).toBe(was);
  });
});

test('a chapter in preview follows a Bible switch made elsewhere, so what goes on air is what was shown', async ({ page }) => {
  await withSecondBible(async () => {
    await page.goto('/#/operator');
    await page.locator('button[title="Ctrl 2"]').click();
    await page.locator('.books button[title="Giovanni"]').click();
    await page.locator('.grid.chap button', { hasText: /^2$/ }).click();
    await page.locator('.grid.vers button', { hasText: /^1$/ }).click();
    await expect(page.locator('.mid h1')).toHaveText('Giovanni 2');
    await api('/api/bibles/use', { translation: 'Seconda UI' }); // the phone switches
    await expect(page.locator('.mid .titles span')).toHaveText('Seconda UI');
    await page.locator('.mid button.card').nth(2).click();
    await expect.poll(async () => [(await state()).title, (await state()).subtitle, (await state()).index]).toEqual(['Giovanni 2', 'Seconda UI', 2]);
  });
});

test('typed words are searched again in the Bible made active elsewhere, so Enter shows a verse that has them', async ({ page }) => {
  await withSecondBible(async () => {
    await page.goto('/#/operator');
    await page.locator('button[title="Ctrl 2"]').click();
    await page.locator('#bible-ref').fill('altra');
    await expect(page.locator('.say .err')).toBeVisible(); // not in this translation
    await api('/api/bibles/use', { translation: 'Seconda UI' }); // the phone switches
    await expect(page.locator('.hits button').first()).toContainText('altra');
  });
});

test('going back from a chapter in preview puts the pickers back on the verse on air', async ({ page }) => {
  await page.goto('/#/operator');
  await page.locator('button[title="Ctrl 2"]').click();
  await page.locator('.books button[title="Giovanni"]').click();
  await page.locator('.grid.chap button', { hasText: /^2$/ }).click();
  await page.locator('.grid.vers button', { hasText: /^3$/ }).click();
  await expect(page.locator('.mid h1')).toHaveText('Giovanni 2');
  await page.keyboard.press('Escape');
  await expect(page.locator('.books button.primary')).toHaveText('Salmi');
  await expect(page.locator('.grid.chap button.primary')).toHaveText('1');
  await expect(page.locator('.grid.vers button.on')).toHaveText('1');
});

test('a song in preview follows edits made elsewhere, and closes when the song is deleted', async ({ page }) => {
  const song = await api('/api/songs', { id: '', title: 'Canto mutevole', book: 'Raccolta UI', number: 90, sections: [{ label: 'S1', text: 'prima' }, { label: 'S2', text: 'versione vecchia' }] });
  try {
    await page.goto('/#/operator');
    await openBook(page);
    await page.locator('.left button.song', { hasText: 'Canto mutevole' }).click();
    await expect(page.locator('.mid button.card').nth(1)).toContainText('versione vecchia');
    await api('/api/songs', { ...song, sections: [song.sections[0], { label: 'S2', text: 'versione nuova' }] }); // sync, a restore…
    await expect(page.locator('.mid button.card').nth(1)).toContainText('versione nuova');
    await api(`/api/songs/${song.id}/delete`, {});
    await expect(page.locator('.mid h1')).toHaveText(/Salmi/); // nothing left to put on air: back to what is on air
  } finally {
    await api(`/api/songs/${song.id}/delete`, {});
  }
});
