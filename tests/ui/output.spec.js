// The projector page: reference strip per theme (position, alignment), transitions per theme (only the projector animates).
import { test, expect } from '@playwright/test';
import { send, setSettings, songId } from './core.js';

const theme = (change) => setSettings((s) => ({ themes: s.themes.map((t) => (t.id === s.default_theme ? { ...t, ...change } : t)) }));

test.afterAll(() => theme({ ref_position: 'bottom', ref_align: 'center', transition: 'fade', transition_ms: 400 }));

test('the reference sits at the edge the theme says, with its alignment', async ({ page }) => {
  await theme({ ref_show: true, ref_position: 'top', ref_align: 'left' });
  await send({ cmd: 'show_song', id: await songId('Primo canto') });
  await page.goto('/#/output');
  const ref = page.locator('.ref');
  await expect(ref).toContainText('Primo canto');
  await expect(ref).toHaveClass(/\btop\b/);
  await expect(ref).toHaveCSS('text-align', 'left');
  const box = await ref.boundingBox();
  expect(box.y).toBeLessThan(page.viewportSize().height / 4);
  // It stays put when the slide changes.
  await send({ cmd: 'next' });
  await expect(page.locator('.fit')).toHaveCount(1);
  expect((await ref.boundingBox()).y).toBe(box.y);
});

// During a transition the old and new slide are both in the page; with none, the new one replaces the old at once.
async function layersAfterNext(page, where = '.fit') {
  await send({ cmd: 'goto', index: 0 });
  await page.waitForTimeout(1200);
  await send({ cmd: 'next' });
  await page.waitForTimeout(100);
  return page.locator(where).count();
}

test('fade: the projector animates; none: it cuts', async ({ page }) => {
  await theme({ transition: 'fade', transition_ms: 1000 });
  await send({ cmd: 'show_song', id: await songId('Primo canto') });
  await page.goto('/#/output');
  await expect(page.locator('.fit')).toHaveCount(1);
  expect(await layersAfterNext(page)).toBe(2);
  await theme({ transition: 'none' });
  await page.waitForTimeout(500);
  expect(await layersAfterNext(page)).toBe(1);
});

test('previews never animate', async ({ page }) => {
  await theme({ transition: 'fade', transition_ms: 1000 });
  await send({ cmd: 'show_song', id: await songId('Primo canto') });
  await page.goto('/#/operator');
  await expect(page.locator('.right .preview .fit')).toHaveCount(1);
  expect(await layersAfterNext(page, '.right .preview .fit')).toBe(1);
});

// Regression (kb/debugging.md, "A fade that ignores…"): switch to "none" mid-fade, bring the fading slide back, then
// change slide. That slide's fade-out must follow the new theme (it took the old 1 s before riseOut became a function).
test('a transition change mid-fade applies to the next slide change', async ({ page }) => {
  await theme({ transition: 'fade', transition_ms: 1000 });
  await send({ cmd: 'show_song', id: await songId('Primo canto') });
  await page.goto('/#/output');
  await page.waitForTimeout(800);
  await send({ cmd: 'goto', index: 0 });
  await page.waitForTimeout(1200);
  await send({ cmd: 'next' });
  await page.waitForTimeout(100);
  await theme({ transition: 'none' });
  await page.waitForTimeout(500);
  await send({ cmd: 'goto', index: 0 }); // back to the slide still fading out
  await page.waitForTimeout(1500);
  const t0 = Date.now();
  await send({ cmd: 'next' });
  while ((await page.locator('.fit').count()) > 1 && Date.now() - t0 < 3000) await page.waitForTimeout(25);
  expect(Date.now() - t0).toBeLessThan(400);
});
