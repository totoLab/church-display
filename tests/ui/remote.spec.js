// Phone remote layout: sideways the tab rail and the live controls can each go left or right (default: tabs left,
// controls right); a tablet upright can keep the controls below (default) or put them in a side column. Per device.
import { test, expect } from '@playwright/test';
import { send, songId } from './core.js';

const device = (width, height) => ({ viewport: { width, height }, hasTouch: true, isMobile: true });

test.beforeEach(async () => send({ cmd: 'show_song', id: await songId('Primo canto') }));

test.describe('phone held sideways', () => {
  test.use(device(844, 390));
  test('defaults: tabs left, controls right; each side is picked from the layout menu and remembered', async ({ page }) => {
    await page.goto('/#/remote');
    const app = page.locator('.app');
    await expect(app).toHaveClass(/colctl/);
    await expect(app).not.toHaveClass(/rail-right|ctl-left/);
    await page.getByLabel('Disposizione').tap();
    const menu = page.locator('.layout .menu');
    await menu.locator('span:text-is("Schede") + button').tap(); // Sinistra
    await menu.getByRole('button', { name: 'Destra' }).first().tap(); // Schede → Destra
    await expect(app).toHaveClass(/rail-right/);
    await menu.getByRole('button', { name: 'Sinistra' }).last().tap(); // Comandi → Sinistra
    await expect(app).toHaveClass(/ctl-left/);
    await page.reload();
    await expect(page.locator('.app')).toHaveClass(/rail-right/);
    await expect(page.locator('.app')).toHaveClass(/ctl-left/);
  });
});

test.describe('phone held upright', () => {
  test.use(device(390, 844));
  test('no layout menu; controls below; the list follows the slide on air', async ({ page }) => {
    await page.goto('/#/remote');
    await expect(page.getByLabel('Disposizione')).toHaveCount(0);
    await expect(page.locator('.app')).not.toHaveClass(/colctl/);
    await expect(page.locator('.scroll button.card.cur')).toContainText('prima strofa uno');
    await page.getByRole('button', { name: 'Diapositiva successiva' }).tap();
    await expect(page.locator('.scroll button.card.cur')).toContainText('seconda strofa uno');
  });
});

test.describe('tablet upright', () => {
  test.use(device(820, 1180));
  test('controls below by default, or a side column picked from the menu', async ({ page }) => {
    await page.goto('/#/remote');
    await expect(page.locator('.app')).not.toHaveClass(/colctl/);
    await page.getByLabel('Disposizione').tap();
    await page.locator('.layout .menu').getByRole('button', { name: 'Sinistra' }).tap();
    await expect(page.locator('.app')).toHaveClass(/colctl/);
    await expect(page.locator('.app')).toHaveClass(/ctl-left/);
  });
});
