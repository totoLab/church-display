// Autosave, per PC (Settings → Generale): Settings on by default (off = Salva / Ctrl S, asks before leaving);
// the song editor off by default (on = saves ~2 s after typing stops).
import { test, expect } from '@playwright/test';
import { api, send, setSettings, songId } from './core.js';

const prefs = (p) => ({ page }) => page.addInitScript((p) => localStorage.setItem('churchdisplay-prefs', JSON.stringify(p)), p);
const previewSetting = async () => (await api('/api/settings')).settings.preview;

async function openGeneral(page) {
  await page.goto('/#/operator');
  await page.getByRole('button', { name: /Impostazioni/ }).click();
  await page.locator('.overlay nav button', { hasText: 'Generale' }).click();
  return page.getByLabel(/Un clic su un canto, un versetto o un documento/);
}

test.afterEach(() => setSettings(() => ({ preview: false })));

test.describe('Settings, autosave on (default)', () => {
  test('a change is saved at once', async ({ page }) => {
    const box = await openGeneral(page);
    await box.check();
    await expect.poll(previewSetting).toBe(true);
    await expect(page.locator('.overlay header').getByText('Salvato', { exact: true })).toBeVisible();
  });
});

test.describe('Settings, autosave off', () => {
  test.beforeEach(prefs({ settingsAutosave: false }));

  test('a change waits for Ctrl S', async ({ page }) => {
    const box = await openGeneral(page);
    await box.check();
    await expect(page.locator('.overlay header').getByText('Modifiche non salvate.')).toBeVisible();
    await page.waitForTimeout(800);
    expect(await previewSetting()).toBe(false);
    await page.keyboard.press('Control+s');
    await expect.poll(previewSetting).toBe(true);
  });

  test('leaving with changes asks first: Resta stays, Esci senza salvare drops them', async ({ page }) => {
    const box = await openGeneral(page);
    await box.check();
    await page.getByRole('button', { name: 'Indietro' }).click();
    await expect(page.getByRole('button', { name: 'Salva ed esci' })).toBeVisible();
    await page.getByRole('button', { name: 'Resta' }).click();
    await expect(page.locator('.overlay')).toBeVisible();
    await page.getByRole('button', { name: 'Indietro' }).click();
    await page.getByRole('button', { name: 'Esci senza salvare' }).click();
    await expect(page.locator('.overlay')).toHaveCount(0);
    expect(await previewSetting()).toBe(false);
  });
});

async function editSong(page, title) {
  await send({ cmd: 'show_song', id: await songId(title) });
  await page.goto('/#/operator');
  await page.keyboard.press('Control+e');
  const area = page.getByLabel('Testo della diapositiva 1');
  await expect(area).toBeVisible();
  return area;
}
const firstText = async (title) => (await api(`/api/songs/${await songId(title)}`)).song.sections[0].text;

test.describe('Song editor, autosave off (default)', () => {
  test('typing is not saved until Salva', async ({ page }) => {
    const area = await editSong(page, 'Terzo canto');
    const before = await firstText('Terzo canto');
    await area.fill(before + ' modifica a mano');
    await page.waitForTimeout(3000);
    expect(await firstText('Terzo canto')).toBe(before);
    await page.keyboard.press('Control+s');
    await expect.poll(() => firstText('Terzo canto')).toBe(before + ' modifica a mano');
  });
});

test.describe('Song editor, autosave on', () => {
  test.beforeEach(prefs({ songAutosave: true }));

  test('typing is saved about 2 s after it stops', async ({ page }) => {
    const area = await editSong(page, 'Terzo canto');
    const before = await firstText('Terzo canto');
    await area.fill(before + ' salvata da sola');
    await expect.poll(() => firstText('Terzo canto'), { timeout: 6000 }).toBe(before + ' salvata da sola');
  });
});
