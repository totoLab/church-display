// The PC's windows (operator, projector) send their own errors to the core's log file; phones don't.
import { test, expect } from '@playwright/test';
import { api } from './core.js';

const log = async () => (await api('/api/log')).text;
const lines = async (s) => (await log()).split('\n').filter((l) => l.includes(s)).length;

test('operator: an uncaught error lands in the log once, however often it happens', async ({ page }) => {
  await page.goto('/#/operator');
  await expect(page.locator('.left')).toBeVisible();
  const msg = `prova operatore ${Date.now()}`;
  for (let i = 0; i < 3; i++) await page.evaluate((m) => setTimeout(() => { throw new Error(m); }), msg);
  await expect.poll(() => lines(msg)).toBe(1);
  expect(await log()).toMatch(new RegExp(`ERROR\\].*operator: .*${msg}`));
});

test('projector: a failed promise and a console warning land in the log', async ({ page }) => {
  await page.goto('/#/output');
  const msg = `prova proiettore ${Date.now()}`;
  await page.evaluate((m) => (Promise.reject(new Error(`${m} promessa`)), console.warn(`%c${m} avviso`, 'font-weight: bold')), msg);
  await expect.poll(() => lines(`output: Error: ${msg} promessa`)).toBe(1);
  await expect.poll(() => lines(`output: ${msg} avviso`)).toBe(1);
  expect(await log()).toMatch(new RegExp(`WARN\\].*output: ${msg} avviso\n`)); // styled text: no %c, no CSS
});

test('operator: getting the core back after a lost connection is logged', async ({ page }) => {
  let n = 0;
  await page.routeWebSocket('**/ws?*', (ws) => {
    ws.connectToServer();
    if (++n === 1) setTimeout(() => ws.close(), 500); // the first connection drops; the page reconnects by itself
  });
  const before = await lines('operator: connection to the core back after');
  await page.goto('/#/operator');
  await expect.poll(() => lines('operator: connection to the core back after'), { timeout: 10_000 }).toBe(before + 1);
});

test('phone: errors stay on the phone (the log is PC only)', async ({ page }) => {
  const sent = [];
  page.on('request', (r) => r.url().includes('/api/log') && sent.push(r.url()));
  await page.goto('/#/remote');
  await page.evaluate(() => setTimeout(() => { throw new Error('prova telefono'); }));
  await page.waitForTimeout(500);
  expect(sent).toEqual([]);
});
