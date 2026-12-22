<script>
  import Icon from './Icon.svelte';
  import Scope from './Scope.svelte';
  import { t, tError, plural, locale, lang as uiLang } from './i18n.js';
  import { api, post, live } from './live.svelte.js';
  import { untrack } from 'svelte';

  // Settings → Importa. Songs: from VideoPsalm and other software (the core tells the format from the content), only
  // songs the library lacks are added. Bibles: several are kept, one is in use; new ones come from a file or from getBible
  // (public domain, downloaded by this window).

  // ── Songs ──
  let files = []; // [{ name, data }] as sent: data is base64
  let books = $state([]); // one row per songbook: [{ key, name, use, total, new, present, duplicate }]
  let bad = $state([]); // [{ file, error }]
  let songMsg = $state('');
  let busy = $state(false);

  const base64 = (f) =>
    new Promise((done, fail) => {
      const r = new FileReader();
      r.onload = () => done(r.result.slice(r.result.indexOf(',') + 1));
      r.onerror = () => fail(r.error);
      r.readAsDataURL(f);
    });
  async function pickSongs(e) {
    const picked = [...e.currentTarget.files];
    e.currentTarget.value = ''; // picking the same files again still fires
    songMsg = '';
    books = [];
    bad = [];
    try {
      files = await Promise.all(picked.map(async (f) => ({ name: f.name, data: await base64(f) })));
    } catch (err) {
      return (songMsg = String(err));
    }
    await send(false);
  }
  // Counts per songbook, against the library as it is now (and with the songbook names typed here).
  async function send(apply) {
    const choices = Object.fromEntries(books.map((b) => [b.key, { name: b.name, use: b.use }]));
    const r = await post('/api/import/songs', { files, books: choices, apply });
    if (r.error) return (songMsg = r.error), r;
    bad = r.errors;
    books = r.books.map((x) => ({ ...x, use: (choices[x.key]?.use ?? true) && x.new > 0 }));
    return r;
  }
  // Songs added elsewhere meanwhile (sync, another window): count again, so the button says what will really be added.
  $effect(() => {
    live.library;
    untrack(() => files.length && send(false));
  });
  let toAdd = $derived(books.filter((b) => b.use).reduce((n, b) => n + b.new, 0));
  async function importSongs() {
    busy = true;
    const r = await send(true);
    busy = false;
    if (r.error) return;
    songMsg = plural(r.added, '{n} canto aggiunto', '{n} canti aggiunti');
    cancel();
  }
  const cancel = () => ((files = []), (books = []), (bad = []));

  // ── Bibles ──
  let bibles = $state([]);
  let bibleMsg = $state('');
  let bibleErr = $state(false);
  let confirmDel = $state('');
  $effect(() => {
    live.library; // sync or another window added, switched or deleted one
    api('/api/bibles').then((b) => (bibles = b));
  });
  const say = (msg, err = false) => ((bibleMsg = msg), (bibleErr = err));

  async function addBible(file, label) {
    say(t('Salvataggio di {name}…', { name: label }));
    const r = await post('/api/bibles', file);
    if (r.error) return say(`${label}: ${r.error}`, true);
    say(t('«{name}» salvata ({n} versetti)', { name: r.translation, n: r.verses.toLocaleString(locale) }));
  }
  async function pickBible(e) {
    const input = e.currentTarget, f = input.files[0];
    const data = f && new Blob([await f.arrayBuffer()]); // read before clearing: WebKit can lose the file's data once the input is reset; bytes, as an OpenLP Bible is binary
    input.value = '';
    if (f) addBible(data, f.name);
  }
  async function useBible(translation) {
    const r = await post('/api/bibles/use', { translation });
    if (r.error) say(r.error, true);
  }
  async function deleteBible(translation) {
    confirmDel = '';
    const r = await post('/api/bibles/delete', { translation });
    say(r.error || t('«{name}» eliminata', { name: translation }), !!r.error);
  }

  // ── Download (getBible) ──
  const GETBIBLE = 'https://api.getbible.net/v2';
  let catalog = $state(null); // null = not loaded, [] after an error
  let catalogErr = $state('');
  let lang = $state('it');
  let downloading = $state('');
  const langName = (() => {
    const d = new Intl.DisplayNames([uiLang], { type: 'language' });
    return (code, fallback) => {
      try {
        const n = d.of(code);
        return n && n !== code ? n[0].toUpperCase() + n.slice(1) : fallback;
      } catch {
        return fallback;
      }
    };
  })();
  async function loadCatalog() {
    catalogErr = '';
    try {
      const all = await fetch(`${GETBIBLE}/translations.json`).then((r) => r.json());
      catalog = Object.values(all).map((b) => ({ key: b.abbreviation, name: b.translation, lang: b.lang, language: langName(b.lang, b.language), license: b.distribution_license }));
    } catch {
      catalog = [];
      catalogErr = t('Elenco non disponibile: controlla la connessione a internet e riprova.');
    }
  }
  loadCatalog();
  let languages = $derived(
    [...new Map((catalog ?? []).map((x) => [x.lang, x.language])).entries()].sort((a, b) => a[1].localeCompare(b[1], uiLang)),
  );
  let offered = $derived((catalog ?? []).filter((b) => b.lang === lang).sort((a, b) => a.name.localeCompare(b.name, 'it')));
  async function download(b) {
    downloading = b.key;
    say(t('Scaricamento di «{name}»…', { name: b.name }));
    try {
      const file = await fetch(`${GETBIBLE}/${b.key}.json`).then((r) => (r.ok ? r.blob() : Promise.reject()));
      await addBible(file, `«${b.name}»`);
    } catch {
      say(t('Scaricamento di «{name}» non riuscito: controlla la connessione e riprova.', { name: b.name }), true);
    }
    downloading = '';
  }
</script>

<div class="page">
  <h3 class="first">{t('Canti da un altro programma')}<Scope who="sync" /></h3>
  <p class="hint">
    {t('VideoPsalm, OpenLyrics, OpenLP (songs.sqlite), OpenSong, ChordPro o testo semplice. Da altri programmi: importa in OpenLP, poi esporta in OpenLyrics. Si aggiungono solo i canti che non ci sono già: quelli presenti, anche se modificati o eliminati da qualche PC, restano come sono.')}
  </p>
  <div class="actions">
    <label class="button primary"><Icon name="folder" />{t('Scegli file di canti…')}<input type="file" multiple onchange={pickSongs} /></label>
  </div>
  {#if books.length || bad.length}
    <div class="files">
      {#each books as b (b.key)}
        {@const label = b.key || t('Canti senza raccolta')}
        <div class="file">
          <input type="checkbox" aria-label={t('Importa {name}', { name: label })} bind:checked={b.use} disabled={!b.new} />
          <span class="name"><b>{label}</b>
            <small>
              {plural(b.total, '{n} canto', '{n} canti')} · <b>{plural(b.new, '{n} nuovo', '{n} nuovi')}</b>
              {#if b.present} · {plural(b.present, '{n} già presente', '{n} già presenti')}{/if}
              {#if b.duplicate} · {plural(b.duplicate, '{n} possibile doppione (stesso numero o titolo nella raccolta), saltato', '{n} possibili doppioni (stesso numero o titolo nella raccolta), saltati')}{/if}
            </small>
          </span>
          <label class="book">{t('Raccolta')} <input bind:value={b.name} onchange={() => send(false)} /></label>
        </div>
      {/each}
      {#each bad as f, i (i)}
        <div class="file bad">
          <span class="name"><b>{f.file}</b><small class="error">{tError(f.error)}</small></span>
        </div>
      {/each}
    </div>
    <div class="actions">
      <button class="primary" disabled={!toAdd || busy} onclick={importSongs}><Icon name="download" />{busy ? t('Importazione…') : plural(toAdd, 'Importa {n} canto', 'Importa {n} canti')}</button>
      <button onclick={cancel}><Icon name="x" />{t('Annulla')}</button>
    </div>
  {/if}
  {#if songMsg}<p class="msg">{songMsg}</p>{/if}

  <h3>{t('Bibbie')}<Scope who="sync" /></h3>
  <p class="hint">{t('Le Bibbie salvate restano tutte: scegli quale usare.')}</p>
  <div class="bibles">
    {#each bibles as b (b.translation)}
      <div class="bible" class:cur={b.active}>
        <span class="name"><b>{b.translation}</b><small>{plural(b.verses, '{n} versetto', '{n} versetti')}</small></span>
        {#if b.active}
          <span class="inuse"><Icon name="check" />{t('In uso')}</span>
        {:else if confirmDel === b.translation}
          <span>{t('Eliminare?')}</span>
          <button class="on" onclick={() => deleteBible(b.translation)}><Icon name="trash" />{t('Sì, elimina')}</button>
          <button onclick={() => (confirmDel = '')}>{t('No')}</button>
        {:else}
          <button class="primary" onclick={() => useBible(b.translation)}><Icon name="check" />{t('Usa')}</button>
          <button onclick={() => (confirmDel = b.translation)}><Icon name="trash" />{t('Elimina')}</button>
        {/if}
      </div>
    {:else}
      <p class="hint">{t('Nessuna Bibbia salvata.')}</p>
    {/each}
  </div>
  <div class="actions">
    <label class="button"><Icon name="folder" />{t('Aggiungi da file…')}<input type="file" accept=".json,.xml,.sqlite" onchange={pickBible} /></label>
  </div>
  {#if bibleMsg}<p class="msg" class:error={bibleErr}>{bibleMsg}</p>{/if}

  <h3>{t('Scarica una Bibbia')}<Scope who="sync" /></h3>
  <p class="hint">{t('Bibbie di pubblico dominio da getBible.net. Internet serve solo durante lo scaricamento.')}</p>
  {#if catalog === null}
    <p class="hint">{t("Caricamento dell'elenco…")}</p>
  {:else if catalogErr}
    <p class="error">{catalogErr}</p>
    <div class="actions"><button onclick={loadCatalog}><Icon name="refresh" />{t('Riprova')}</button></div>
  {:else}
    <label class="lang">{t('Lingua')}
      <select bind:value={lang}>
        {#each languages as [code, name] (code)}<option value={code}>{name}</option>{/each}
      </select>
    </label>
    <div class="bibles">
      {#each offered as bk (bk.key)}
        {@const have = bibles.some((b) => b.translation === bk.name)}
        <div class="bible">
          <span class="name"><b>{bk.name}</b><small>{bk.license}</small></span>
          {#if have}<span class="inuse"><Icon name="check" />{t('Già salvata')}</span>{/if}
          <button class:primary={!have} disabled={!!downloading} onclick={() => download(bk)}>
            <Icon name="download" />{t(downloading === bk.key ? 'Scaricamento…' : have ? 'Aggiorna' : 'Scarica')}
          </button>
        </div>
      {/each}
    </div>
  {/if}
</div>

<style>
  .page { overflow-y: auto; padding: 24px; max-width: 900px; }
  .hint { color: var(--muted); margin-top: 0; }
  .actions { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 12px; }
  h3 { margin: 32px 0 4px; }
  h3.first { margin-top: 0; }
  .error { color: var(--live-ink); }
  .msg { font-weight: 600; margin: 12px 0 0; }
  .msg.error { font-weight: 600; }
  /* A file input dressed as a button: the label is the button, the input stays reachable by keyboard. */
  label.button { display: inline-flex; align-items: center; gap: 0.45em; height: 40px; padding: 0 16px; border-radius: 10px; border: 1px solid var(--control-border); background: var(--panel); font-weight: 600; cursor: pointer; position: relative; }
  label.button:hover { background: var(--hover); }
  label.button.primary { background: var(--accent); border-color: var(--accent); color: #fff; }
  label.button:focus-within { outline: 3px solid var(--accent); outline-offset: 2px; }
  label.button input { position: absolute; opacity: 0; width: 1px; height: 1px; pointer-events: none; }
  .actions button { height: 40px; padding: 0 16px; font-weight: 600; }
  .actions button:disabled, .bible button:disabled { opacity: 0.5; cursor: default; }
  .files, .bibles { display: flex; flex-direction: column; gap: 6px; margin-top: 12px; }
  .file, .bible { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 12px; border: 1px solid var(--border); border-radius: 10px; padding: 10px 12px; }
  .bible.cur { border-color: var(--accent); }
  .file.bad { color: var(--muted); }
  .file > input[type='checkbox'] { width: 20px; height: 20px; flex: none; }
  .name { flex: 1; min-width: 200px; display: flex; flex-direction: column; gap: 2px; }
  .name b { overflow-wrap: anywhere; }
  .name small { color: var(--muted); }
  .book { display: flex; align-items: center; gap: 8px; color: var(--muted); font-size: 0.9rem; }
  .book input { height: 36px; width: 220px; max-width: 100%; }
  .bible button { height: 36px; padding: 0 14px; }
  .inuse { display: inline-flex; align-items: center; gap: 0.4em; font-weight: 600; color: var(--accent-ink); }
  .lang { display: inline-flex; align-items: center; gap: 8px; font-weight: 600; }
  .lang select { height: 40px; min-width: 200px; }
</style>
