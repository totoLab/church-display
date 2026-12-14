// PDF and video, as drawn and as driven: the projector really draws the page and plays the video; the operator's PDF
// and video keys; the phone's PDF and video controls. Files go in through «Apri file…» (see fixtures.js).
import { test, expect } from '@playwright/test';
import { send, state } from './core.js';
import { makePdf, VIDEO, openFiles, docHash } from './fixtures.js';

test.describe.configure({ mode: 'serial' });
let pdf, vid;

test('«Apri file…» measures a PDF and a video and lists them', async ({ page }) => {
  await page.goto('/#/operator');
  await openFiles(page, [makePdf(), VIDEO]);
  pdf = await docHash('fogli');
  vid = await docHash('clip');
  await page.keyboard.press('Alt+3');
  await expect(page.locator('.left').getByText('fogli').first()).toBeVisible();
  await expect(page.locator('.left').getByText('clip').first()).toBeVisible();
});

// The dark ink on screen, in viewport px: where the PDF's black block was really drawn.
const ink = (page) => page.locator('.page canvas').evaluate((c) => {
  const r = c.getBoundingClientRect(), px = c.getContext('2d').getImageData(0, 0, c.width, c.height).data;
  let x0 = Infinity, y0 = Infinity, x1 = -1, y1 = -1;
  for (let y = 0; y < c.height; y += 2) for (let x = 0; x < c.width; x += 2) {
    const i = (y * c.width + x) * 4;
    if (px[i + 3] > 200 && px[i] < 40) (x0 = Math.min(x0, x)), (y0 = Math.min(y0, y)), (x1 = Math.max(x1, x)), (y1 = Math.max(y1, y));
  }
  if (x1 < 0) return null;
  const kx = r.width / c.width, ky = r.height / c.height;
  return { x: r.left + x0 * kx, y: r.top + y0 * ky, w: (x1 - x0) * kx, h: (y1 - y0) * ky };
});

test('PDF: the projector draws the page; fit, width, zoom and trim change what is drawn', async ({ page }) => {
  await send({ cmd: 'show_doc', hash: pdf });
  await send({ cmd: 'pdf_view', fit: 'fit', zoom: 1, cx: 0.5, cy: 0.5, trim: false });
  await page.goto('/#/output');
  const { width: W, height: H } = page.viewportSize();
  await expect.poll(() => ink(page)).not.toBeNull();
  const fit = await ink(page); // portrait page, whole: the block is half the page height
  expect(fit.h / H).toBeGreaterThan(0.4);
  expect(fit.h / H).toBeLessThan(0.6);

  await send({ cmd: 'pdf_view', trim: true }); // white margins gone: the ink fills the height
  await expect.poll(async () => (await ink(page))?.h / fit.h).toBeGreaterThan(1.3);
  await send({ cmd: 'pdf_view', trim: false, fit: 'width' }); // page as wide as the screen: block half of it
  await expect.poll(async () => (await ink(page))?.w / W).toBeGreaterThan(0.45);
  await send({ cmd: 'pdf_view', fit: 'fit' });
  await expect.poll(async () => (await ink(page))?.h / fit.h).toBeCloseTo(1, 1);
  await send({ cmd: 'pdf_view', zoom: 2, cx: 0.5, cy: 0.5 });
  await expect.poll(async () => (await ink(page))?.w / fit.w).toBeGreaterThan(1.8);
  await send({ cmd: 'pdf_view', zoom: 1, cx: 0.5, cy: 0.5 });
});

// A canvas off the page keeps its pixels until garbage collection; with GPU compositing on an integrated GPU that was
// enough to run a 7 GB laptop out of memory (kb/performance-audit.md). Left: the page on screen and the ones drawn ahead.
test('PDF: pages that left the screen give their pixels back at once', async ({ page }) => {
  await page.addInitScript(() => {
    const make = document.createElement.bind(document);
    window.canvases = [];
    document.createElement = (tag, o) => { const e = make(tag, o); if (tag === 'canvas') window.canvases.push(e); return e; };
  });
  await send({ cmd: 'show_doc', hash: pdf, page: 0 });
  await send({ cmd: 'pdf_view', fit: 'fit', zoom: 1, cx: 0.5, cy: 0.5, trim: false });
  await page.goto('/#/output');
  await expect.poll(() => ink(page)).not.toBeNull();
  for (const cmd of ['next', 'next', 'prev', 'prev', 'next']) {
    const at = (await state()).index;
    await send({ cmd });
    await expect.poll(async () => (await state()).index).not.toBe(at);
    await page.waitForTimeout(700); // the fade is over and the page ahead drawn
  }
  await send({ cmd: 'pdf_view', zoom: 2 });
  await page.waitForTimeout(500);
  await send({ cmd: 'pdf_view', zoom: 1 });
  await page.waitForTimeout(500);
  const held = await page.evaluate(() => window.canvases.filter((c) => !c.isConnected && c.width * c.height > 0).length);
  expect(held).toBeLessThanOrEqual(2);
});

// A sync sends its progress many times a second, each time with the whole live state: that must not look like a change.
test('PDF: the next page is still drawn ahead while the same state keeps arriving', async ({ page }) => {
  await page.addInitScript(() => {
    const make = document.createElement.bind(document);
    window.canvases = 0;
    document.createElement = (tag, o) => (tag === 'canvas' && window.canvases++, make(tag, o));
  });
  await page.routeWebSocket((url) => url.pathname === '/ws', (ws) => {
    let last, timer;
    ws.connectToServer().onMessage((m) => {
      ws.send((last = m));
      timer ??= setInterval(() => ws.send(last), 100);
    });
    ws.onClose(() => clearInterval(timer));
  });
  await send({ cmd: 'show_doc', hash: pdf, page: 0 });
  await page.goto('/#/output');
  await expect.poll(() => ink(page)).not.toBeNull();
  await expect.poll(() => page.evaluate(() => window.canvases), { timeout: 4000 }).toBeGreaterThan(1);
});

test('video: the projector plays, pauses and seeks as the state says', async ({ page }) => {
  await send({ cmd: 'show_doc', hash: vid });
  await page.goto('/#/output');
  const v = page.locator('video');
  const at = () => v.evaluate((el) => ({ paused: el.paused, t: el.currentTime }));
  await expect.poll(async () => (await at()).t).toBeGreaterThan(0.3); // playing
  await send({ cmd: 'video', play: false });
  await expect.poll(async () => (await at()).paused).toBe(true);
  await send({ cmd: 'video', pos: 5 });
  await expect.poll(async () => (await at()).t).toBeCloseTo(5, 0);
  await send({ cmd: 'blank' }); // nothing drawn under blank; play brings it back where it was
  await expect(v).toHaveCount(0);
  await send({ cmd: 'video', play: true });
  await expect.poll(async () => (await at()).paused).toBe(false);
  expect((await at()).t).toBeGreaterThanOrEqual(5);
  await send({ cmd: 'video', play: false });
});

test('operator keys on a PDF: + − 0 F M, Shift + arrows', async ({ page }) => {
  await send({ cmd: 'show_doc', hash: pdf });
  await send({ cmd: 'pdf_view', fit: 'fit', zoom: 1, cx: 0.5, cy: 0.5, trim: false });
  await page.goto('/#/operator');
  await expect(page.locator('.right .page canvas')).toHaveCount(1); // the preview drew: Shift + arrows have a frame
  const view = async () => (await state()).pdf;
  await page.keyboard.press('+');
  await expect.poll(async () => (await view()).zoom).toBeGreaterThan(1);
  const z = (await view()).zoom;
  await page.keyboard.press('-');
  await expect.poll(async () => (await view()).zoom).toBeLessThan(z);
  await page.keyboard.press('+');
  await page.keyboard.press('+');
  const { cy } = await view();
  // Panning needs the preview redrawn at the new zoom (its frame): press again until it has.
  await expect(async () => {
    await page.keyboard.press('Shift+ArrowDown');
    expect((await view()).cy).not.toBeCloseTo(cy, 3);
  }).toPass({ timeout: 5000 });
  await page.keyboard.press('0');
  await expect.poll(async () => (await view()).zoom).toBe(1);
  // Each key acts on the page's own copy of the state: wait for it to show the change before the next press.
  const radio = (name) => page.getByRole('radio', { name });
  for (const [fit, name] of [['fill', 'Riempi'], ['width', 'Larghezza'], ['fit', 'Adatta']]) {
    await page.keyboard.press('f');
    await expect(radio(name)).toHaveAttribute('aria-checked', 'true');
    expect((await view()).fit).toBe(fit);
  }
  const trim = page.getByRole('button', { name: 'Margini' });
  await page.keyboard.press('m');
  await expect(trim).toHaveAttribute('aria-pressed', 'true');
  await page.keyboard.press('m');
  await expect(trim).toHaveAttribute('aria-pressed', 'false');
  expect((await view()).trim).toBe(false);
});

test('operator keys on a video: Space, ← / → 5 s, Home', async ({ page }) => {
  await send({ cmd: 'show_doc', hash: vid });
  await send({ cmd: 'video', play: false, pos: 1 });
  await page.goto('/#/operator');
  await expect(page.locator('.right video')).toHaveCount(1);
  const v = async () => (await state()).video;
  const time = page.locator('.bar .seek span'); // the page's own copy: each key moves from what it shows
  await expect(time).toHaveText('0:01 / 0:08');
  await page.keyboard.press('ArrowRight');
  await expect(time).toHaveText('0:06 / 0:08');
  expect((await v()).pos).toBeCloseTo(6, 0);
  await page.keyboard.press('ArrowLeft');
  await expect(time).toHaveText('0:01 / 0:08');
  await page.keyboard.press('Home');
  await expect(time).toHaveText('0:00 / 0:08');
  expect((await v()).pos).toBe(0);
  const play = page.locator('.bar button.play');
  await page.keyboard.press(' ');
  await expect(play).toContainText('Pausa');
  expect((await v()).playing).toBe(true);
  await page.keyboard.press(' ');
  await expect(play).toContainText('Riproduci');
  expect((await v()).playing).toBe(false);
});

test.describe('phone', () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

  test('PDF: page thumbnails, a tap goes to the page, zoom and fit buttons', async ({ page }) => {
    await send({ cmd: 'show_doc', hash: pdf });
    await send({ cmd: 'pdf_view', fit: 'fit', zoom: 1, cx: 0.5, cy: 0.5, trim: false });
    await page.goto('/#/remote');
    const thumbs = page.locator('.scroll .page img.thumb');
    await expect(thumbs).toHaveCount(3);
    for (const t of await thumbs.all()) await expect.poll(() => t.evaluate((el) => el.complete && el.naturalWidth)).toBeGreaterThan(0);
    await page.getByRole('button', { name: 'Pagina 2' }).tap();
    await expect.poll(async () => (await state()).index).toBe(1);
    await expect(page.locator('.scroll .page.cur')).toHaveAccessibleName('Pagina 2');
    await page.getByRole('button', { name: 'Ingrandisci' }).tap();
    await expect.poll(async () => (await state()).pdf.zoom).toBeGreaterThan(1);
    await expect(page.getByRole('button', { name: 'Pagina intera' })).not.toHaveText('100%');
    await page.getByRole('button', { name: 'Pagina intera' }).tap();
    await expect.poll(async () => (await state()).pdf.zoom).toBe(1);
    await expect(page.getByRole('button', { name: 'Riduci' })).toBeDisabled();
    await page.getByRole('button', { name: 'Adatta' }).tap();
    await expect.poll(async () => (await state()).pdf.fit).toBe('fill');
    await expect(page.getByRole('button', { name: 'Riempi' })).toBeVisible();
    await page.getByRole('button', { name: 'Riempi' }).tap();
    await page.getByRole('button', { name: 'Larghezza' }).tap();
  });

  test('video: poster frame, position, seek bar, ±10 s, play/pause', async ({ page }) => {
    await send({ cmd: 'show_doc', hash: vid });
    await send({ cmd: 'video', play: false, pos: 2 });
    await page.goto('/#/remote');
    const poster = page.locator('.scroll img.thumb');
    await expect.poll(() => poster.evaluate((el) => el.complete && el.naturalWidth)).toBeGreaterThan(0);
    await expect(page.locator('.bar .seek span')).toHaveText('0:02 / 0:08');
    await page.getByRole('button', { name: '+10 s' }).tap();
    await expect.poll(async () => (await state()).video.pos).toBeCloseTo(8, 0); // capped at the end
    await page.getByRole('button', { name: '−10 s' }).tap();
    await expect.poll(async () => (await state()).video.pos).toBe(0);
    await page.getByLabel('Posizione del video').fill('4');
    await expect.poll(async () => (await state()).video.pos).toBeCloseTo(4, 0);
    await expect(page.locator('.bar .seek span')).toHaveText('0:04 / 0:08');
    await page.getByRole('button', { name: 'Riproduci' }).tap();
    await expect.poll(async () => (await state()).video.playing).toBe(true);
    await page.getByRole('button', { name: 'Pausa' }).tap();
    await expect.poll(async () => (await state()).video.playing).toBe(false);
  });
});
