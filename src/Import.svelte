<script>
  import Icon from './Icon.svelte';
  import { api, post, live } from './live.svelte.js';

  // Settings → Importa. Songs: VideoPsalm songbooks, only songs the library lacks are added. Bibles: several are kept,
  // one is in use; new ones come from a file or from getBible (public domain, downloaded by this window).

  // ── Songs ──
  let files = $state([]); // [{ file, text, book, use, name, total, new, present, duplicate, error }]
  let songMsg = $state('');
  let busy = $state(false);

  async function pickSongs(e) {
    const picked = [...e.currentTarget.files];
    e.currentTarget.value = ''; // picking the same files again still fires
    songMsg = '';
    const texts = await Promise.all(picked.map((f) => f.text()));
    files = picked.map((f, i) => ({ file: f.name, text: texts[i], book: '', use: true }));
    await preview();
  }
  // Counts per file, against the library as it is now (and with the songbook names typed here).
  async function preview() {
    const r = await post('/api/import/songs', { files: files.map((f) => ({ text: f.text, book: f.book })), apply: false });
    if (r.error) return (songMsg = r.error);
    r.files.forEach((x, i) => Object.assign(files[i], x, { book: files[i].book || x.name || '', use: files[i].use && !x.error && x.new > 0 }));
  }
  let toAdd = $derived(files.filter((f) => f.use).reduce((n, f) => n + f.new, 0));
  async function importSongs() {
    busy = true;
    const chosen = files.filter((f) => f.use);
    const r = await post('/api/import/songs', { files: chosen.map((f) => ({ text: f.text, book: f.book })), apply: true });
    busy = false;
    if (r.error) return (songMsg = r.error);
    songMsg = r.added === 1 ? '1 canto aggiunto' : `${r.added} canti aggiunti`;
    files = [];
  }
  const plural = (n, one, many) => `${n} ${n === 1 ? one : many}`;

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

  async function addBible(text, label) {
    say(`Salvataggio di ${label}…`);
    const r = await post('/api/bibles', new Blob([text], { type: 'application/json' }));
    if (r.error) return say(`${label}: ${r.error}`, true);
    say(`«${r.translation}» salvata (${r.verses.toLocaleString('it-IT')} versetti)`);
  }
  async function pickBible(e) {
    const f = e.currentTarget.files[0];
    e.currentTarget.value = '';
    if (f) addBible(await f.text(), f.name);
  }
  async function useBible(translation) {
    const r = await post('/api/bibles/use', { translation });
    if (r.error) say(r.error, true);
  }
  async function deleteBible(translation) {
    confirmDel = '';
    const r = await post('/api/bibles/delete', { translation });
    say(r.error || `«${translation}» eliminata`, !!r.error);
  }

  // ── Download (getBible) ──
  const GETBIBLE = 'https://api.getbible.net/v2';
  let catalog = $state(null); // null = not loaded, [] after an error
  let catalogErr = $state('');
  let lang = $state('it');
  let downloading = $state('');
  const langName = (() => {
    const d = new Intl.DisplayNames(['it'], { type: 'language' });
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
      catalog = Object.values(all).map((t) => ({ key: t.abbreviation, name: t.translation, lang: t.lang, language: langName(t.lang, t.language), license: t.distribution_license }));
    } catch {
      catalog = [];
      catalogErr = 'Elenco non disponibile: controlla la connessione a internet e riprova.';
    }
  }
  loadCatalog();
  let languages = $derived(
    [...new Map((catalog ?? []).map((t) => [t.lang, t.language])).entries()].sort((a, b) => a[1].localeCompare(b[1], 'it')),
  );
  let offered = $derived((catalog ?? []).filter((t) => t.lang === lang).sort((a, b) => a.name.localeCompare(b.name, 'it')));
  async function download(t) {
    downloading = t.key;
    say(`Scaricamento di «${t.name}»…`);
    try {
      const text = await fetch(`${GETBIBLE}/${t.key}.json`).then((r) => (r.ok ? r.text() : Promise.reject()));
      await addBible(text, `«${t.name}»`);
    } catch {
      say(`Scaricamento di «${t.name}» non riuscito: controlla la connessione e riprova.`, true);
    }
    downloading = '';
  }
</script>

<div class="page">
  <h3 class="first">Canti da VideoPsalm</h3>
  <p class="hint">
    Scegli uno o più canzonieri VideoPsalm (file .json). Si aggiungono solo i canti che non ci sono già: quelli presenti,
    anche se modificati o eliminati da qualche PC, restano come sono.
  </p>
  <div class="actions">
    <label class="button primary"><Icon name="folder" />Scegli file VideoPsalm…<input type="file" accept=".json" multiple onchange={pickSongs} /></label>
  </div>
  {#if files.length}
    <div class="files">
      {#each files as f, i (f.file + i)}
        <div class="file" class:bad={f.error}>
          <input type="checkbox" aria-label="Importa {f.file}" bind:checked={f.use} disabled={!!f.error || !f.new} />
          <span class="name"><b>{f.file}</b>
            {#if f.error}<small class="error">{f.error}</small>
            {:else if f.total !== undefined}
              <small>
                {plural(f.total, 'canto', 'canti')} · <b>{plural(f.new, 'nuovo', 'nuovi')}</b>
                {#if f.present} · {f.present} già presenti{/if}
                {#if f.duplicate} · {plural(f.duplicate, 'possibile doppione', 'possibili doppioni')} (stesso numero nella raccolta), saltati{/if}
              </small>
            {/if}
          </span>
          {#if !f.error}
            <label class="book">Raccolta <input bind:value={f.book} onchange={preview} /></label>
          {/if}
        </div>
      {/each}
    </div>
    <div class="actions">
      <button class="primary" disabled={!toAdd || busy} onclick={importSongs}><Icon name="download" />{busy ? 'Importazione…' : `Importa ${plural(toAdd, 'canto', 'canti')}`}</button>
      <button onclick={() => (files = [])}><Icon name="x" />Annulla</button>
    </div>
  {/if}
  {#if songMsg}<p class="msg">{songMsg}</p>{/if}

  <h3>Bibbie</h3>
  <p class="hint">Le Bibbie salvate restano tutte: scegli quale usare. Passano agli altri PC con la sincronizzazione.</p>
  <div class="bibles">
    {#each bibles as b (b.translation)}
      <div class="bible" class:cur={b.active}>
        <span class="name"><b>{b.translation}</b><small>{plural(b.verses, 'versetto', 'versetti').replace(/^\d+/, b.verses.toLocaleString('it-IT'))}</small></span>
        {#if b.active}
          <span class="inuse"><Icon name="check" />In uso</span>
        {:else if confirmDel === b.translation}
          <span>Eliminare?</span>
          <button class="on" onclick={() => deleteBible(b.translation)}><Icon name="trash" />Sì, elimina</button>
          <button onclick={() => (confirmDel = '')}>No</button>
        {:else}
          <button class="primary" onclick={() => useBible(b.translation)}><Icon name="check" />Usa</button>
          <button onclick={() => (confirmDel = b.translation)}><Icon name="trash" />Elimina</button>
        {/if}
      </div>
    {:else}
      <p class="hint">Nessuna Bibbia salvata.</p>
    {/each}
  </div>
  <div class="actions">
    <label class="button"><Icon name="folder" />Aggiungi da file…<input type="file" accept=".json" onchange={pickBible} /></label>
  </div>
  {#if bibleMsg}<p class="msg" class:error={bibleErr}>{bibleMsg}</p>{/if}

  <h3>Scarica una Bibbia</h3>
  <p class="hint">Bibbie di pubblico dominio da getBible.net. Internet serve solo durante lo scaricamento.</p>
  {#if catalog === null}
    <p class="hint">Caricamento dell'elenco…</p>
  {:else if catalogErr}
    <p class="error">{catalogErr}</p>
    <div class="actions"><button onclick={loadCatalog}><Icon name="refresh" />Riprova</button></div>
  {:else}
    <label class="lang">Lingua
      <select bind:value={lang}>
        {#each languages as [code, name] (code)}<option value={code}>{name}</option>{/each}
      </select>
    </label>
    <div class="bibles">
      {#each offered as t (t.key)}
        {@const have = bibles.some((b) => b.translation === t.name)}
        <div class="bible">
          <span class="name"><b>{t.name}</b><small>{t.license}</small></span>
          {#if have}<span class="inuse"><Icon name="check" />Già salvata</span>{/if}
          <button class:primary={!have} disabled={!!downloading} onclick={() => download(t)}>
            <Icon name="download" />{downloading === t.key ? 'Scaricamento…' : have ? 'Aggiorna' : 'Scarica'}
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
