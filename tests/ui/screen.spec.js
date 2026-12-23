// The projector page draws what the theme says: text effects, image background, reference size, the logo screen,
// the "rise" transition. These look at the page as drawn (computed styles, boxes, loaded images), not at the state.
import { test, expect } from '@playwright/test';
import { api, send, setSettings, songId, state } from './core.js';
import { png, uploadPng } from './fixtures.js';

// The pictures are drawn at the screen's real pixels, and these checks count them: one per CSS pixel (CI's WebKit has 2).
test.use({ deviceScaleFactor: 1 });
let saved; // the default theme and logos as they were, put back at the end
const theme = (change) => setSettings((s) => ({ themes: s.themes.map((t) => (t.id === s.default_theme ? { ...t, ...change } : t)) }));
test.beforeAll(async () => {
  const { settings: s } = await api('/api/settings');
  saved = { theme: s.themes.find((t) => t.id === s.default_theme), logos: s.logos, active: s.active_logo };
});
test.afterAll(async () => {
  await setSettings((s) => ({ themes: s.themes.map((t) => (t.id === s.default_theme ? saved.theme : t)), logos: saved.logos }));
  await api('/api/logo', { active: saved.active });
  const st = await state();
  if (st.logo) await send({ cmd: 'logo' });
  if (st.blank) await send({ cmd: 'blank' });
});

async function onAir(page) {
  await send({ cmd: 'show_song', id: await songId('Primo canto') });
  await page.goto('/#/output');
  await expect(page.locator('.fit')).toHaveCount(1);
}

test('text effects: weight, italic, caps, outline, shadow, band, alignment, position, spacing', async ({ page }) => {
  await theme({ transition: 'none', weight: 'light', italic: true, uppercase: true, outline: 5, outline_color: '#ff0000', shadow: true, shadow_color: '#00ff00', shadow_opacity: 100, band: true, band_color: '#0000ff', band_opacity: 50, align: 'left', valign: 'top', line_height: 150, letter_spacing: 10 });
  await onAir(page);
  const fit = page.locator('.fit'), text = fit.locator('.text');
  await expect(fit).toHaveCSS('font-style', 'italic');
  await expect(text).toHaveCSS('font-weight', '300');
  await expect(text).toHaveCSS('text-transform', 'uppercase');
  await expect(text).toHaveCSS('text-align', 'left');
  await expect(text).toHaveCSS('background-color', 'rgba(0, 0, 255, 0.5)');
  const px = await text.evaluate((el) => { const s = getComputedStyle(el); return { fs: parseFloat(s.fontSize), lh: parseFloat(s.lineHeight), ls: parseFloat(s.letterSpacing) }; });
  expect(px.lh / px.fs).toBeCloseTo(1.95, 1); // 1.3 × 150%
  expect(px.ls / px.fs).toBeCloseTo(0.1, 2);
  // Outline: a back copy carries the stroke and the shadow, the letters on top have neither.
  const [back, front] = [text.locator('.layer').first(), text.locator('.layer').last()];
  await expect(text.locator('.layer')).toHaveCount(2);
  await expect(back).toHaveCSS('-webkit-text-stroke-color', 'rgb(255, 0, 0)');
  expect(await back.evaluate((el) => getComputedStyle(el).textShadow)).toContain('rgb(0, 255, 0)');
  await expect(front).toHaveCSS('text-shadow', 'none');
  // Top left of the screen, really.
  const box = await text.boundingBox(), { width: W, height: H } = page.viewportSize();
  expect(box.x).toBeLessThan(W / 4);
  expect(box.y).toBeLessThan(H / 4);

  await theme({ weight: 'bold', italic: false, uppercase: false, outline: 0, shadow: false, band: false, align: 'right', valign: 'bottom', line_height: 100, letter_spacing: 0 });
  await expect(text.locator('.layer')).toHaveCount(1);
  await expect(text).toHaveCSS('font-weight', '650');
  await expect(text).toHaveCSS('text-transform', 'none');
  await expect(text).toHaveCSS('background-color', 'rgba(0, 0, 0, 0)');
  await expect(text.locator('.layer')).toHaveCSS('text-shadow', 'none');
  const low = await text.boundingBox();
  expect(low.x + low.width).toBeGreaterThan(W * 0.75);
  expect(low.y + low.height).toBeGreaterThan(H * 0.6);
});

test('an image background is drawn, filling the screen', async ({ page }) => {
  const hash = await uploadPng(32, 18, [200, 30, 30]);
  await theme({ transition: 'none', bg_image: hash });
  await onAir(page);
  const img = page.locator('img.bg');
  await expect(img).toHaveCount(1);
  // Drawn once at the screen's size: WebKitGTK rescales a picture of another size on every frame of a fade.
  await expect.poll(() => img.evaluate((el) => el.complete && [el.naturalWidth, el.naturalHeight])).toEqual([page.viewportSize().width, page.viewportSize().height]);
  await expect(img).toHaveCSS('object-fit', 'cover');
  const b = await img.boundingBox(), { width: W, height: H } = page.viewportSize();
  expect(b.width).toBeGreaterThanOrEqual(W - 1);
  expect(b.height).toBeGreaterThanOrEqual(H - 1);
  await theme({ bg_image: '' });
  await expect(img).toHaveCount(0);
});

// A live CSS blur is redrawn on every frame of a fade, and stutters on a CPU-composited projector (kb/performance.md).
test('a blurred, darkened background is drawn once into a picture, not filtered live', async ({ page }) => {
  const hash = await uploadPng(320, 180, [200, 30, 30]);
  await theme({ transition: 'none', bg_image: hash, blur: 40, brightness: 50 });
  await onAir(page);
  const img = page.locator('img.bg');
  await expect.poll(() => img.getAttribute('src')).toMatch(/^blob:/);
  await expect(img).toHaveCSS('filter', 'none');
  // Nothing left to scale while fading: the zoom that hides the blur's soft edges is in the picture too.
  await expect(img).toHaveCSS('transform', 'none');
  expect(await img.evaluate((el) => el.naturalWidth)).toBe(page.viewportSize().width);
  // The darkening is in the picture: the middle is about half the red.
  const red = await img.evaluate(async (el) => { await el.decode(); const c = document.createElement('canvas'); c.width = el.naturalWidth; c.height = el.naturalHeight; const x = c.getContext('2d'); x.drawImage(el, 0, 0); return x.getImageData(c.width >> 1, c.height >> 1, 1, 1).data[0]; });
  expect(red).toBeGreaterThan(80);
  expect(red).toBeLessThan(120);
  await theme({ bg_image: '', blur: 0, brightness: 100 });
});

// In the installed app the core is another origin: a picture the <img> already cached without CORS headers (immutable)
// can't be read back, so the drawing ahead asks under its own address (kb/performance.md).
test('the drawing ahead fetches the background under its own address', async ({ page }) => {
  const hash = await uploadPng(48, 27, [30, 200, 30]);
  await theme({ transition: 'none', bg_image: hash });
  const asked = page.waitForRequest((r) => r.url().endsWith(`/api/assets/${hash}?bake`), { timeout: 5000 });
  await onAir(page);
  await asked;
  await theme({ bg_image: '' });
});

test('an animated background is left as it is, so it keeps moving', async ({ page }) => {
  const hash = (await api('/api/assets', png(64, 36, [30, 30, 200], true))).hash;
  await theme({ transition: 'none', bg_image: hash, brightness: 50 });
  await onAir(page);
  await page.waitForTimeout(1000); // long enough to have been drawn
  await expect(page.locator('img.bg')).toHaveAttribute('src', new RegExp(`/api/assets/${hash}$`));
  await theme({ bg_image: '', brightness: 100 });
});

test('a darkened, unblurred background keeps the screen’s detail above 1080p', async ({ page }) => {
  await page.setViewportSize({ width: 2560, height: 1440 });
  const hash = (await api('/api/assets', png(2560, 1440, (x) => (x % 2 ? [200, 200, 200] : [0, 0, 0])))).hash;
  await theme({ transition: 'none', bg_image: hash, brightness: 50 });
  await onAir(page);
  const img = page.locator('img.bg');
  await expect.poll(() => img.getAttribute('src')).toMatch(/^blob:/);
  // One-pixel stripes: after a trip through 1080 lines they would be an even grey.
  const contrast = await img.evaluate(async (el) => { await el.decode(); const c = document.createElement('canvas'); c.width = el.naturalWidth; c.height = el.naturalHeight; const x = c.getContext('2d'); x.drawImage(el, 0, 0); const d = x.getImageData(0, 700, 200, 1).data; let sum = 0; for (let i = 0; i < 199; i++) sum += Math.abs(d[i * 4] - d[i * 4 + 4]); return sum / 199; });
  expect(contrast).toBeGreaterThan(70);
  await theme({ bg_image: '', brightness: 100 });
});

test('reference size follows the theme', async ({ page }) => {
  await theme({ transition: 'none', ref_show: true, ref_size: 100 });
  await onAir(page);
  const size = () => page.locator('.ref').evaluate((el) => parseFloat(getComputedStyle(el).fontSize));
  const normal = await size();
  await theme({ ref_size: 200 });
  await expect.poll(size).toBeCloseTo(normal * 2, 0);
  await theme({ ref_show: false });
  await expect(page.locator('.ref')).toHaveCount(0);
  await theme({ ref_show: true, ref_size: 100 });
});

test('rise: the new slide comes up from below while it fades in', async ({ page }) => {
  await theme({ transition: 'rise', transition_ms: 1500 });
  await onAir(page);
  await page.waitForTimeout(1700);
  await send({ cmd: 'next' });
  await page.waitForTimeout(150);
  await expect(page.locator('.fit')).toHaveCount(2);
  const moving = await page.locator('.fit').evaluateAll((els) => els.map((el) => getComputedStyle(el).transform));
  expect(moving.some((t) => /matrix\(1, 0, 0, 1, 0, [1-9]/.test(t))).toBe(true); // translateY(+…): below its place
  await theme({ transition: 'fade', transition_ms: 400 });
});

test('logo screen: inside a margin or full screen, never cropped; black or theme background; «Nessun logo»', async ({ page }) => {
  const img = await uploadPng(200, 100, [20, 60, 220]);
  await theme({ transition: 'none', bg_color: '#123456', bg_image: '' });
  await setSettings(() => ({ logos: [
    { id: 'ui-margin', name: 'Margine', image: img, full: false, plain: true },
    { id: 'ui-full', name: 'Pieno', image: img, full: true, plain: false },
  ] }));
  await onAir(page);
  if (!(await state()).logo) await send({ cmd: 'logo' });
  const { width: W, height: H } = page.viewportSize();
  const logo = page.locator('img.logo');
  const ground = () => page.locator('.screen > .layer-full').first().evaluate((el) => getComputedStyle(el).backgroundColor);

  await api('/api/logo', { active: 'ui-margin' });
  await expect.poll(() => logo.evaluate((el) => el.complete && el.naturalWidth)).toBe(200);
  await expect(logo).toHaveCSS('object-fit', 'contain'); // whole image, never cropped
  let b = await logo.boundingBox();
  expect(b.x).toBeGreaterThan(W * 0.1);
  expect(b.width).toBeLessThan(W * 0.75);
  expect(await ground()).toBe('rgb(0, 0, 0)'); // plain black

  await api('/api/logo', { active: 'ui-full' });
  await expect(logo).toHaveClass(/full/);
  await expect(logo).toHaveCSS('object-fit', 'contain');
  b = await logo.boundingBox();
  expect([b.x, b.y, b.width, b.height]).toEqual([0, 0, W, H]);
  await expect.poll(ground).toBe('rgb(18, 52, 86)'); // the default theme's background

  await api('/api/logo', { active: '' }); // «Nessun logo»: only the black
  await expect(logo).toHaveCount(0);
  await expect.poll(ground).toBe('rgb(0, 0, 0)');
  await expect(page.locator('.fit')).toHaveCount(0);
  await send({ cmd: 'logo' });
});
