// Phone remote, beyond the layout menu in remote.spec.js: the Bible tab's layouts (phone sideways, tablet), tapping
// «In onda» to get back to the slide on air, the progress line, the logo picker in the header.
import { test, expect } from '@playwright/test';
import { api, send, state, songId, setSettings } from './core.js';
import { uploadPng } from './fixtures.js';

const device = (width, height) => ({ viewport: { width, height }, hasTouch: true, isMobile: true });
const LONG = 'Canto lungo UI';
test.beforeAll(async () => {
  if (!(await songId(LONG)))
    await api('/api/songs', { id: '', title: LONG, book: 'Raccolta lunga', number: 1, sections: Array.from({ length: 14 }, (_, i) => ({ label: `S${i + 1}`, text: `strofa ${i + 1}\nseconda riga\nterza riga\nquarta riga` })) });
});

test.describe('phone held sideways', () => {
  test.use(device(844, 390));
  test('Bible tab: search and steps on the left, the picker on the right', async ({ page }) => {
    await page.goto('/#/remote');
    await page.getByRole('button', { name: 'Bibbia' }).tap();
    const box = await page.locator('#bible-ref').boundingBox();
    const steps = await page.locator('.steps').boundingBox();
    const pick = await page.locator('.pickers').boundingBox();
    expect(steps.x + steps.width).toBeLessThanOrEqual(pick.x);
    expect(box.x + box.width).toBeLessThanOrEqual(pick.x);
    expect(pick.y).toBeLessThan(box.y + box.height); // side by side, not below
  });
});

for (const [name, w, h] of [['tablet upright', 820, 1180], ['tablet sideways', 1180, 820]]) {
  test.describe(name, () => {
    test.use(device(w, h));
    test('Bible tab: book, chapter and verse side by side, no steps', async ({ page }) => {
      await page.goto('/#/remote');
      await page.getByRole('button', { name: 'Bibbia' }).tap();
      await expect(page.locator('.steps')).toHaveCount(0);
      await page.locator('.grid.books button', { hasText: 'Giovanni' }).tap();
      await page.locator('.grid.nums.chap button', { hasText: /^1$/ }).tap();
      const [books, chap, vers] = await Promise.all(['.grid.books', '.grid.nums.chap', '.grid.nums.vers'].map((s) => page.locator(s).boundingBox()));
      expect(books.x + books.width).toBeLessThanOrEqual(chap.x);
      expect(books.x + books.width).toBeLessThanOrEqual(vers.x);
      await page.locator('.grid.nums.vers button', { hasText: /^7$/ }).tap();
      await expect.poll(async () => { const s = await state(); return s.slides[s.index]?.label; }).toBe('1:7');
    });
  });
}

test.describe('phone held upright', () => {
  test.use(device(390, 844));

  test('tapping «In onda» brings the list back to the slide on air; the progress line follows it', async ({ page }) => {
    await send({ cmd: 'show_song', id: await songId(LONG), index: 11 });
    await page.goto('/#/remote');
    const cur = page.locator('.scroll button.card.cur');
    await expect(cur).toContainText('strofa 12');
    await expect(cur).toBeInViewport();
    const bar = page.locator('.list [role=progressbar]');
    await expect(bar).toHaveAttribute('aria-valuenow', String(Math.round((12 / 14) * 100)));
    await page.locator('.scroll').evaluate((el) => el.scrollTo(0, 0));
    await expect(cur).not.toBeInViewport();
    await page.getByRole('button', { name: 'Canti' }).tap();
    await page.getByRole('button', { name: 'In onda' }).tap();
    await expect(page.locator('.scroll button.card.cur')).toBeInViewport();
    await page.getByRole('button', { name: 'Diapositiva successiva' }).tap();
    await expect(bar).toHaveAttribute('aria-valuenow', String(Math.round((13 / 14) * 100)));
  });

  test('the header picks the active logo', async ({ page }) => {
    const img = await uploadPng(40, 20, [200, 0, 200]);
    const { settings: before } = await api('/api/settings');
    await setSettings(() => ({ logos: [{ id: 'ui-phone', name: 'Logo telefono', image: img, full: false, plain: true }] }));
    await api('/api/logo', { active: '' });
    await page.goto('/#/remote');
    await page.getByLabel('Logo', { exact: true }).selectOption('ui-phone');
    await expect.poll(async () => (await state()).active_logo).toBe('ui-phone');
    await expect(page.locator('.controls img.thumb')).toHaveAttribute('src', new RegExp(img)); // the Logo button shows it
    await page.getByLabel('Logo', { exact: true }).selectOption('');
    await expect.poll(async () => (await state()).active_logo).toBe('');
    await setSettings(() => ({ logos: before.logos }));
    await api('/api/logo', { active: before.active_logo });
  });

  test('the Bible tab switches the active Bible', async ({ page }) => {
    const books = [{ nr: 43, name: 'Giovanni', chapters: [{ chapter: 1, verses: [{ verse: 1, text: 'telefono uno' }] }] }];
    const active = async () => (await api('/api/bibles')).find((b) => b.active).translation;
    const was = await active();
    await api('/api/bibles', JSON.stringify({ translation: 'Telefono UI', books }));
    await page.goto('/#/remote');
    await page.getByRole('button', { name: 'Bibbia' }).tap();
    await page.locator('#bible-which').selectOption('Telefono UI');
    await expect.poll(active).toBe('Telefono UI');
    await page.locator('#bible-which').selectOption(was);
    await expect.poll(active).toBe(was);
    await api('/api/bibles/delete', { translation: 'Telefono UI' });
  });
});

test('the projector has no progress line', async ({ page }) => {
  await send({ cmd: 'show_song', id: await songId(LONG) });
  await page.goto('/#/output');
  await expect(page.locator('.fit')).toHaveCount(1);
  await expect(page.locator('[role=progressbar]')).toHaveCount(0);
});
