// Operator window, beyond the basics in operator.spec.js: the remaining live keys and the help sheet that lists them,
// the Bible box and pickers in the page, the song list (songbooks, grouping, colours), the logo ▾ picker, the editor.
import { test, expect } from '@playwright/test';
import { api, state, send, songId, openBook, setSettings } from './core.js';
import { uploadPng } from './fixtures.js';

const KEYS_BOOK = 'Raccolta tasti';
test.beforeAll(async () => {
  if (!(await songId('Canto col ritornello')))
    await api('/api/songs', { id: '', title: 'Canto col ritornello', book: KEYS_BOOK, number: 1, sections: [['S1', 'strofa a'], ['Rit.', 'ritornello'], ['S2', 'strofa b'], ['Rit.', 'ritornello'], ['S3', 'strofa c']].map(([label, text]) => ({ label, text })) });
});
test.beforeEach(async ({ page }) => {
  await send({ cmd: 'show_verse', book: 19, chapter: 1, verse: 1 });
  await page.goto('/#/operator');
});

const index = async () => (await state()).index;

test('live keys: Home, End, R (next chorus), Pag↓ Pag↑, ↓ ↑, .', async ({ page }) => {
  await send({ cmd: 'show_song', id: await songId('Canto col ritornello') });
  // Keys act on the page's own copy of the state: wait for the page (its progress bar) before the next press.
  const bar = page.locator('.mid [role=progressbar]');
  const press = async (key, i) => {
    await page.keyboard.press(key);
    await expect(bar).toHaveAttribute('aria-valuenow', String((i + 1) * 20));
    expect(await index()).toBe(i);
  };
  await expect(bar).toHaveAttribute('aria-valuenow', '20');
  await press('r', 1);
  await press('r', 3);
  await press('r', 1); // wraps round to the first chorus
  await press('End', 4);
  await press('Home', 0);
  await press('PageDown', 1);
  await press('ArrowDown', 2);
  await press('PageUp', 1);
  await press('ArrowUp', 0);
  await page.keyboard.press('.');
  await expect.poll(async () => (await state()).blank).toBe(true);
  await page.keyboard.press('.');
  await expect.poll(async () => (await state()).blank).toBe(false);
});

// Every on-air, PDF and video key the help sheet lists is driven by a check (here, operator.spec.js or docs.spec.js),
// and every key those checks drive is listed. A key added to one side only fails here.
const DRIVEN = ['→', '↓', 'Pag↓', 'Spazio', '←', '↑', 'Pag↑', 'Inizio', 'Fine', '1', '9', 'R', 'B', '.', 'L', 'Esc', '+', '-', '0', 'F', 'M', 'Maiusc + frecce', 'Alt O'];
test('the help sheet lists exactly the live keys the checks drive', async ({ page }) => {
  await page.keyboard.press('?');
  const listed = new Set();
  for (const group of ['In onda', 'PDF', 'Video']) {
    const g = page.locator('.kgroup', { has: page.locator(`h3:text-is("${group}")`) });
    for (const k of await g.locator('kbd').allTextContents()) listed.add(k.trim());
  }
  expect([...listed].sort()).toEqual([...new Set(DRIVEN)].sort());
});

test('Bible: a typed reference, typed words and the book → chapter → verse pickers put verses on air', async ({ page }) => {
  await page.keyboard.press('Alt+2');
  const box = page.locator('#bible-ref');
  await box.fill('giovani 3 16'); // typo in the book name
  await expect(page.locator('.resolved')).toHaveText('→ Giovanni 3:16');
  await box.press('Enter');
  await expect.poll(async () => (await state()).slides[(await state()).index]?.label).toBe('3:16');
  await expect(box).not.toBeFocused(); // the arrows now go verse by verse

  await box.fill('testo prova');
  await expect(page.locator('.hits button')).toHaveCount(20); // words: at most 20 verses
  await page.locator('.hits button').nth(2).click();
  await expect.poll(async () => (await state()).slides[(await state()).index]?.label).toBe('1:3');

  await box.fill('');
  await page.getByRole('button', { name: 'Nuovo', exact: true }).click();
  await page.locator('.grid.books button', { hasText: 'Giovanni' }).click();
  await page.locator('.grid.nums.chap button', { hasText: /^2$/ }).click();
  await page.locator('.grid.nums.vers button', { hasText: /^5$/ }).click();
  await expect.poll(async () => { const s = await state(); return [s.kind, s.slides[s.index]?.label]; }).toEqual(['bible', '2:5']);
});

test('song list: songbooks open and close; a search keeps songs under their songbook; each songbook has its colour', async ({ page }) => {
  const head = (name) => page.locator('.left button.head', { hasText: name });
  await openBook(page);
  await expect(head('Raccolta UI')).toHaveAttribute('aria-expanded', 'true');
  await expect(page.locator('.left button.song', { hasText: 'Secondo canto' })).toBeVisible();
  await head('Raccolta UI').click();
  await expect(head('Raccolta UI')).toHaveAttribute('aria-expanded', 'false');
  await expect(page.locator('.left button.song', { hasText: 'Secondo canto' })).toHaveCount(0);

  await page.locator('#song-q').fill('strofa');
  const group = (name) => page.locator('.left .group', { has: page.locator('button.head', { hasText: name }) });
  await expect(group('Raccolta UI').locator('button.song')).toHaveText(['1Primo canto', '2Secondo canto', '3Terzo canto']);
  await expect(group(KEYS_BOOK).locator('button.song')).toHaveText(['1Canto col ritornello']);
  await expect(head('Raccolta UI').locator('.count')).toHaveText('3');

  const colour = (name) => group(name).evaluate((el) => getComputedStyle(el).getPropertyValue('--bk').trim());
  expect(await colour('Raccolta UI')).toMatch(/^#[0-9a-f]{6}$/);
  await setSettings((s) => ({ book_colors: { ...s.book_colors, 'Raccolta UI': '#ff00aa' } }));
  await expect.poll(() => colour('Raccolta UI')).toBe('#ff00aa');
  await setSettings((s) => { const c = { ...s.book_colors }; delete c['Raccolta UI']; return { book_colors: c }; });
});

test('logo button: the ▾ picks the active logo and the button shows its thumbnail', async ({ page }) => {
  const img = await uploadPng(40, 20, [0, 200, 0]);
  const { settings: before } = await api('/api/settings');
  await setSettings(() => ({ logos: [{ id: 'ui-pick', name: 'Logo verde', image: img, full: false, plain: true }] }));
  await api('/api/logo', { active: '' });
  const btn = page.locator('.logobtn > button').first();
  await expect(btn.locator('img.thumb')).toHaveCount(0);
  await page.getByRole('button', { name: 'Scegli il logo' }).click();
  await page.locator('.logobtn .menu button', { hasText: 'Logo verde' }).click();
  await expect.poll(async () => (await state()).active_logo).toBe('ui-pick');
  await expect(btn.locator('img.thumb')).toHaveAttribute('src', new RegExp(img));
  await expect(page.locator('.logobtn .menu')).toHaveCount(0); // picking closes the menu
  await page.getByRole('button', { name: 'Scegli il logo' }).click();
  await page.locator('.logobtn .menu button', { hasText: 'Nessun logo' }).click();
  await expect.poll(async () => (await state()).active_logo).toBe('');
  await setSettings(() => ({ logos: before.logos }));
  await api('/api/logo', { active: before.active_logo });
});

test('song editor: a new song is refused with a message until it is complete, then saved; then deleted', async ({ page }) => {
  await page.locator('details.new summary').click();
  await page.locator('details.new .menu button', { hasText: 'Canto' }).click();
  const ed = page.locator('.ed');
  await ed.getByPlaceholder('Titolo del canto').fill('Canto nuovo UI');
  await ed.getByRole('button', { name: /Salva/ }).click();
  await expect(ed.locator('.status.err')).not.toBeEmpty(); // no songbook or no text: the core's reason is shown

  await ed.locator('.field select').selectOption('Raccolta UI');
  await ed.getByLabel('Testo della diapositiva 1').fill('riga del canto nuovo');
  await ed.getByRole('button', { name: /Salva/ }).click();
  await expect(ed.locator('.status')).not.toHaveClass(/err/);
  await expect.poll(() => songId('Canto nuovo UI')).toBeTruthy();
  const id = await songId('Canto nuovo UI');
  expect((await api(`/api/songs/${id}`)).song.book).toBe('Raccolta UI');

  await ed.getByRole('button', { name: 'Elimina canto' }).click();
  await ed.getByRole('button', { name: 'Sì, elimina' }).click();
  await expect.poll(() => songId('Canto nuovo UI')).toBeFalsy();
  expect((await api('/api/songs/deleted')).some((s) => s.id === id)).toBe(true); // in the trash, restorable
});

// The core's state is rewritten on its way in (sync "away"); the answer is caught on its way out.
test('back after a long time offline: the question lists the held edits; «Decidi dopo», discard (confirmed) and send', async ({ page }) => {
  await page.routeWebSocket((url) => url.pathname === '/ws', (ws) => {
    const server = ws.connectToServer();
    server.onMessage((m) => {
      const st = JSON.parse(m);
      ws.send(JSON.stringify({ ...st, sync: { ...st.sync, folder: '/cartella', state: 'away', away_count: 2, away: [{ kind: 'song', label: 'Canto tenuto', deleted: false }, { kind: 'song', label: 'Canto tolto', deleted: true }] } }));
    });
  });
  const answers = [];
  await page.route('**/api/sync/away', (r) => (answers.push(r.request().postDataJSON()), r.fulfill({ json: { ok: true } })));
  await page.reload(); // a new connection, through the rewrite
  const ask = page.getByRole('alertdialog', { name: 'Questo PC è rimasto offline a lungo' });
  await expect(ask).toBeVisible();
  await expect(ask.locator('h3')).toHaveText('2 modifiche non inviate');
  await expect(ask.locator('li')).toHaveText(['Canto tenuto', 'Canto tolto (eliminato)']);

  await ask.getByRole('button', { name: 'Decidi dopo' }).click();
  await expect(ask).toHaveCount(0);
  await page.getByRole('button', { name: 'Sincronizzazione in pausa' }).click(); // the header reopens it
  await expect(ask).toBeVisible();

  await ask.getByRole('button', { name: 'Scarta e risincronizza' }).click(); // asks once more
  expect(answers).toEqual([]);
  await ask.getByRole('button', { name: 'Sì, scarta 2 modifiche' }).click();
  await expect.poll(() => answers).toEqual([{ keep: false }]);
  await ask.getByRole('button', { name: 'Invia le mie modifiche' }).click();
  await expect.poll(() => answers).toEqual([{ keep: false }, { keep: true }]);
});

test('song editor: a change made elsewhere reloads the song; with unsaved edits it warns instead', async ({ page }) => {
  const song = await api('/api/songs', { id: '', title: 'Canto in modifica', book: 'Raccolta UI', number: 91, sections: [{ label: 'S1', text: 'versione vecchia' }] });
  const text = (t) => ({ ...song, sections: [{ label: 'S1', text: t }] });
  try {
    await send({ cmd: 'show_song', id: song.id });
    await expect(page.locator('.mid h1')).toContainText('Canto in modifica');
    await page.keyboard.press('Alt+e');
    const ed = page.locator('.ed');
    await expect(ed.getByLabel('Testo della diapositiva 1')).toHaveValue('versione vecchia');
    await api('/api/songs', text('versione nuova')); // sync, a restore…
    await expect(ed.getByLabel('Testo della diapositiva 1')).toHaveValue('versione nuova');
    await ed.getByPlaceholder('Titolo del canto').fill('Canto in modifica qui');
    await api('/api/songs', text('versione altrui'));
    await expect(ed.locator('.status')).toContainText('cambiato altrove');
    await expect(ed.getByPlaceholder('Titolo del canto')).toHaveValue('Canto in modifica qui'); // the edits being typed stay
  } finally {
    await api(`/api/songs/${song.id}/delete`, {});
  }
});

test('song editor: a song deleted elsewhere shows as deleted, ready to be restored', async ({ page }) => {
  const song = await api('/api/songs', { id: '', title: 'Canto da togliere', book: 'Raccolta UI', number: 92, sections: [{ label: 'S1', text: 'riga' }] });
  await send({ cmd: 'show_song', id: song.id });
  await expect(page.locator('.mid h1')).toContainText('Canto da togliere');
  await page.keyboard.press('Alt+e');
  await expect(page.getByPlaceholder('Titolo del canto')).toHaveValue('Canto da togliere');
  await api(`/api/songs/${song.id}/delete`, {});
  await expect(page.locator('.ed .banner')).toContainText('eliminato');
});

test('header: a quick sync round never shows; a long one shows for at least a second', async ({ page }) => {
  let round;
  await page.routeWebSocket((url) => url.pathname === '/ws', (ws) => {
    const server = ws.connectToServer();
    let st;
    const put = (progress) => ws.send(JSON.stringify({ ...st, sync: { ...st.sync, folder: '/cartella', state: 'ok', last: 1, progress } }));
    server.onMessage((m) => ((st = JSON.parse(m)), put(null)));
    round = put;
  });
  await page.reload(); // a new connection, through the rewrite
  const status = page.locator('header .status').first();
  await expect(status).toHaveText('Sincronizzato');

  round(0);
  await page.waitForTimeout(300);
  expect(await status.textContent()).toBe('Sincronizzato');
  round(null);
  await page.waitForTimeout(1200);
  expect(await status.textContent()).toBe('Sincronizzato');

  round(40);
  await expect(status).toHaveText('Sincronizzo… 40%');
  round(null); // done right after it appeared: stays up
  await page.waitForTimeout(500);
  expect(await status.textContent()).toContain('Sincronizzo…');
  await expect(status).toHaveText('Sincronizzato');
});

test('«Sincronizza ora» answers the click at once, even when the round is instant', async ({ page }) => {
  await page.routeWebSocket((url) => url.pathname === '/ws', (ws) => {
    ws.connectToServer().onMessage((m) => {
      const st = JSON.parse(m);
      ws.send(JSON.stringify({ ...st, sync: { ...st.sync, folder: '/cartella', state: 'ok', last: 1, progress: null } }));
    });
  });
  await page.route('**/api/sync/now', (r) => r.fulfill({ json: { ok: true } })); // no round is ever reported
  await page.reload();
  await page.getByRole('button', { name: 'Impostazioni' }).click();
  await page.locator('nav button', { hasText: 'Sincronizza' }).click();
  const button = page.getByRole('button', { name: 'Sincronizza ora' });
  await button.click();
  await expect(page.getByText('Sincronizzazione in corso… 0%')).toBeVisible({ timeout: 500 });
  await expect(button).toBeDisabled({ timeout: 100 });
  await expect(button).toBeEnabled();
  await expect(page.getByText('Sincronizzazione in corso… 0%')).toHaveCount(0);
});

test('pasted lyrics are split into slides, headings naming them', async ({ page }) => {
  await page.goto('/#/operator');
  await page.locator('details.new summary').click();
  await page.locator('details.new .menu button').first().click();
  await page.getByRole('button', { name: /Incolla tutto il testo/ }).click();
  await page.getByLabel('Testo intero del canto').fill('Strofa 1\nuno\n\nRit.\ncoro\n\nBridge\nponte\n\n2.\ndue');
  await page.getByRole('button', { name: /Crea 4 diapositive/ }).click();
  const labels = page.locator('.ledit, body').first().locator('input');
  await expect.poll(() => labels.evaluateAll((l) => l.map((i) => i.value).filter((v) => ['S1', 'Rit.', 'Bridge', 'S2'].includes(v)))).toEqual(['S1', 'Rit.', 'Bridge', 'S2']);
});
