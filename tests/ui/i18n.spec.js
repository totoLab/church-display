// UI language follows the system by default, per device; projected content is never translated.
import { test, expect } from '@playwright/test';
import { send, songId } from './core.js';

test.describe('English system', () => {
  test.use({ locale: 'en-GB' });
  test('the operator window is in English, the lyrics stay as written', async ({ page }) => {
    await send({ cmd: 'show_song', id: await songId('Primo canto') });
    await page.goto('/#/operator');
    await expect(page.locator('header .tabs')).toContainText('Songs');
    await expect(page.getByRole('button', { name: /Settings/ })).toBeVisible();
    await expect(page.locator('.mid')).toContainText('prima strofa uno');
  });
  test('the phone is in English', async ({ page }) => {
    await page.goto('/#/remote');
    await expect(page.locator('nav')).toContainText('Songs');
  });
});

test.describe('Italian system', () => {
  test('the operator window is in Italian', async ({ page }) => {
    await page.goto('/#/operator');
    await expect(page.locator('header .tabs')).toContainText('Canti');
  });
});
