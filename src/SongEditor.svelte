<script>
  import { api, post, send } from './live.svelte.js';

  // Song editor + history. `id` = '' for a new song (`book` preselects its songbook).
  // Unlike Settings, saving is explicit: every save is a new entry in the song's history (and, later, in sync).
  let { id = '', book = '', onclose = () => {} } = $props();

  const blank = () => ({ id: '', title: '', book, number: null, sections: [{ label: 'S1', text: '' }] });
  let song = $state(id ? null : blank());
  let saved = $state(id ? null : JSON.stringify(blank())); // last saved version, to spot unsaved changes
  let history = $state([]);
  let deleted = $state(false);
  let books = $state([]);
  let tab = $state('edit'); // edit | history
  let pick = $state(0); // history entry shown on the right
  let status = $state(''); // '', 'saving', 'saved', or an error
  let ask = $state(''); // '', 'delete', 'close': inline confirmations
  let areas = $state([]);

  api('/api/songbooks').then((b) => (books = b));

  async function load(sid) {
    const r = await api(`/api/songs/${encodeURIComponent(sid)}`);
    if (r.error) return (status = r.error);
    history = r.history;
    deleted = !r.song;
    // A deleted song opens on its last version, ready to be restored.
    const cur = { ...(r.song ?? r.history.find((h) => h.song)?.song ?? blank()) };
    cur.number ||= null; // unnumbered: empty field, not "0"
    song = structuredClone(cur);
    saved = JSON.stringify(cur);
    pick = 0;
  }
  if (id) load(id);

  let dirty = $derived(song && !deleted && JSON.stringify(song) !== saved);
  $effect(() => {
    if (dirty && (status === 'saved' || status === 'restored')) status = '';
  });

  async function save() {
    if (!song || deleted) return;
    status = 'saving';
    const r = await post('/api/songs', { ...$state.snapshot(song), number: Math.max(0, Math.floor(Number(song.number) || 0)) });
    if (r.error) return (status = r.error);
    await load(r.id);
    status = 'saved';
  }

  async function remove() {
    ask = '';
    const r = await post(`/api/songs/${encodeURIComponent(song.id)}/delete`, {});
    if (r.error) return (status = r.error);
    await load(song.id);
    status = '';
  }

  async function restore(hlc) {
    const r = await post(`/api/songs/${encodeURIComponent(song.id)}/restore`, { hlc });
    if (r.error) return (status = r.error);
    await load(song.id);
    tab = 'edit';
    status = 'restored';
  }

  function close() {
    if (dirty && ask !== 'close') return (ask = 'close');
    onclose();
  }

  // ---- sections ----
  const nextVerse = () => 'S' + (song.sections.filter((s) => /^S\d+$/.test(s.label)).length + 1);
  function add(label, at = song.sections.length, text = '') {
    song.sections.splice(at, 0, { label, text });
    setTimeout(() => areas[at]?.focus());
  }
  function move(i, d) {
    const [s] = song.sections.splice(i, 1);
    song.sections.splice(i + d, 0, s);
  }
  const rows = (t) => Math.max(3, t.split('\n').length + 1);

  // ---- history ----
  const when = (hlc) => new Date(Number(hlc.slice(0, 13))).toLocaleString('it-IT', { dateStyle: 'medium', timeStyle: 'short' });
  let shown = $derived(history[pick]);

  function onkey(e) {
    if (e.key === 'Escape') return close();
    if ((e.ctrlKey || e.metaKey) && e.key === 's') {
      e.preventDefault();
      save();
    }
  }
</script>

<svelte:window onkeydown={onkey} />

<div class="overlay" role="dialog" aria-modal="true" aria-label="Modifica canto">
  <header>
    <b>{id || song?.id ? 'Modifica canto' : 'Nuovo canto'}</b>
    {#if song?.id}
      <div class="tabs">
        <button class:primary={tab === 'edit'} onclick={() => (tab = 'edit')}>Testo</button>
        <button class:primary={tab === 'history'} onclick={() => (tab = 'history')}>Cronologia ({history.length})</button>
      </div>
    {/if}
    <span class="grow"></span>
    <span class="status" class:err={status && !['saving', 'saved', 'restored'].includes(status)}>
      {status === 'saving' ? 'Salvataggio…' : status === 'saved' ? 'Salvato' : status === 'restored' ? 'Versione ripristinata' : status}
    </span>
    {#if ask === 'close'}
      <span class="warn">Modifiche non salvate.</span>
      <button class="on" onclick={onclose}>Esci senza salvare</button>
      <button onclick={() => (ask = '')}>Resta</button>
    {:else}
      {#if song?.id && !dirty && !deleted}
        <button onclick={() => send({ cmd: 'show_song', id: song.id })}>Metti in onda</button>
      {/if}
      {#if !deleted}<button class="primary" disabled={!dirty || status === 'saving'} onclick={save}>Salva<small>Ctrl S</small></button>{/if}
      <button onclick={close}>Chiudi</button>
    {/if}
  </header>

  {#if !song}
    <p class="empty">{status || 'Caricamento…'}</p>
  {:else if tab === 'edit'}
    <div class="page">
      {#if deleted}
        <div class="banner">
          <span>Questo canto è stato eliminato. Qui sotto c'è l'ultima versione.</span>
          <button class="primary" onclick={() => restore(history.find((h) => h.song).hlc)}>Ripristina il canto</button>
        </div>
      {/if}
      <fieldset class="meta" disabled={deleted}>
        <label class="title">Titolo<input bind:value={song.title} placeholder="Titolo del canto" /></label>
        <label>Raccolta
          <input bind:value={song.book} list="cd-books" placeholder="Scegli o scrivi una raccolta" />
          <datalist id="cd-books">{#each books as b (b.name)}<option value={b.name}></option>{/each}</datalist>
        </label>
        <label class="num">Numero<input type="number" min="0" bind:value={song.number} placeholder="—" /></label>
      </fieldset>
      <p class="hint">Ogni riquadro è una diapositiva. Il ritornello va ripetuto dove si canta (usa «Copia»). Lascia vuoto il numero se il canto non ne ha.</p>

      <fieldset class="sections" disabled={deleted}>
        {#each song.sections as s, i (s)}
          <div class="sec">
            <div class="bar">
              <input class="label" bind:value={s.label} aria-label="Etichetta della diapositiva {i + 1}" placeholder="S{i + 1}" />
              <span class="grow"></span>
              <button aria-label="Sposta su" disabled={i === 0} onclick={() => move(i, -1)}>↑</button>
              <button aria-label="Sposta giù" disabled={i === song.sections.length - 1} onclick={() => move(i, 1)}>↓</button>
              <button onclick={() => add(s.label, i + 1, s.text)}>Copia</button>
              <button aria-label="Togli la diapositiva {i + 1}" disabled={song.sections.length === 1} onclick={() => song.sections.splice(i, 1)}>Togli</button>
            </div>
            <textarea bind:this={areas[i]} bind:value={s.text} rows={rows(s.text)} aria-label="Testo della diapositiva {i + 1}"></textarea>
          </div>
        {/each}
        <div class="adds">
          <button onclick={() => add(nextVerse())}>+ Strofa</button>
          <button onclick={() => add('Rit.')}>+ Ritornello</button>
        </div>
      </fieldset>

      {#if song.id && !deleted}
        <div class="danger">
          {#if ask === 'delete'}
            <span>Eliminare «{song.title}»? Si può ripristinare da «Canti eliminati».</span>
            <button class="on" onclick={remove}>Sì, elimina</button>
            <button onclick={() => (ask = '')}>No</button>
          {:else}
            <button onclick={() => (ask = 'delete')}>Elimina canto</button>
          {/if}
        </div>
      {/if}
    </div>
  {:else}
    <div class="hist">
      <aside>
        {#each history as h, i (h.hlc)}
          <button class="item" class:cur={i === pick} onclick={() => (pick = i)}>
            <b>{when(h.hlc)}</b>
            <small>{i === 0 ? 'Versione attuale · ' : ''}{h.song ? h.song.title : 'Eliminato'} · {h.mine ? 'questo PC' : 'altro PC'}</small>
          </button>
        {/each}
      </aside>
      <div class="version">
        {#if shown}
          <div class="vhead">
            <div>
              <b>{shown.song ? shown.song.title : 'Canto eliminato'}</b>
              {#if shown.song}<small>{shown.song.book}{shown.song.number ? ` · ${shown.song.number}` : ''}</small>{/if}
            </div>
            <span class="grow"></span>
            {#if pick > 0 && shown.song}<button class="primary" onclick={() => restore(shown.hlc)}>Ripristina questa versione</button>{/if}
          </div>
          {#if pick === 0}<p class="hint">Questa è la versione attuale.</p>{:else}<p class="hint">Ripristinare crea una nuova versione: la cronologia non si perde.</p>{/if}
          {#each shown.song?.sections ?? [] as s, i (i)}
            <div class="ro"><span class="tag">{s.label}</span><span class="text">{s.text}</span></div>
          {/each}
        {/if}
      </div>
    </div>
  {/if}
</div>

<style>
  .overlay { position: fixed; inset: 0; z-index: 10; background: var(--bg); display: flex; flex-direction: column; }
  header { height: 64px; flex: none; display: flex; align-items: center; gap: 12px; padding: 0 20px; background: var(--panel); border-bottom: 1px solid var(--border); }
  header b { font-size: 1.1rem; margin-right: 8px; }
  header button { height: 44px; padding: 0 18px; font-weight: 600; display: flex; align-items: center; gap: 8px; }
  header small { font-weight: 500; font-size: 0.75rem; opacity: 0.8; }
  button:disabled { opacity: 0.45; cursor: default; }
  .tabs { display: flex; gap: 4px; padding: 4px; background: var(--chip); border-radius: 10px; }
  .tabs button { height: 40px; border: 0; background: transparent; }
  .tabs button.primary { background: var(--accent); color: #fff; }
  .grow { flex: 1; }
  .status { color: var(--muted); font-size: 0.9rem; }
  .status.err, .warn { color: var(--live-ink); font-weight: 600; }
  .empty { margin: auto; color: var(--muted); }

  .page { flex: 1; overflow-y: auto; padding: 24px; display: flex; flex-direction: column; gap: 16px; max-width: 900px; width: 100%; margin: 0 auto; }
  fieldset { border: 0; padding: 0; margin: 0; min-width: 0; }
  .meta input { font-size: 1.05rem; font-weight: 500; }
  .meta { display: grid; grid-template-columns: minmax(0, 2fr) minmax(0, 1.4fr) 110px; gap: 14px; }
  label { display: flex; flex-direction: column; gap: 6px; font-weight: 600; font-size: 0.9rem; }
  .hint { color: var(--muted); margin: 0; }
  .sections { display: flex; flex-direction: column; gap: 12px; }
  .sec { background: var(--panel); border: 1px solid var(--border); border-radius: 12px; padding: 10px; display: flex; flex-direction: column; gap: 8px; }
  .bar { display: flex; gap: 6px; align-items: center; }
  .bar button { min-height: 36px; padding: 0 12px; }
  .label { width: 90px; height: 36px; font-weight: 700; border-width: 1px; border-color: var(--border); }
  textarea { font: inherit; font-size: 1.05rem; line-height: 1.45; color: var(--text); background: var(--panel); border: 2px solid var(--border); border-radius: 10px; padding: 10px 12px; resize: vertical; width: 100%; }
  textarea:focus-visible { outline: none; border-color: var(--accent); }
  .adds { display: flex; gap: 10px; }
  .adds button { min-height: 44px; padding: 0 18px; font-weight: 600; }
  .banner, .danger { display: flex; align-items: center; gap: 12px; flex-wrap: wrap; }
  .banner { padding: 14px; border-radius: 12px; background: var(--live-bg); color: var(--live-ink); font-weight: 600; }
  .banner button, .danger button { min-height: 44px; padding: 0 18px; font-weight: 600; }
  .danger { padding-top: 12px; border-top: 1px solid var(--border); }

  .hist { flex: 1; min-height: 0; display: grid; grid-template-columns: 320px minmax(0, 1fr); }
  aside { overflow-y: auto; padding: 16px; display: flex; flex-direction: column; gap: 6px; background: var(--panel); border-right: 1px solid var(--border); }
  .item { display: flex; flex-direction: column; align-items: flex-start; gap: 2px; padding: 10px 12px; text-align: left; }
  .item.cur { border: 2px solid var(--accent); background: var(--accent-soft); padding: 9px 11px; }
  .item small { color: var(--muted); }
  .version { overflow-y: auto; padding: 20px; display: flex; flex-direction: column; gap: 10px; max-width: 800px; }
  .vhead { display: flex; align-items: center; gap: 12px; }
  .vhead div { display: flex; flex-direction: column; }
  .vhead b { font-size: 1.3rem; }
  .vhead small { color: var(--muted); }
  .vhead button { min-height: 44px; padding: 0 18px; font-weight: 600; }
  .ro { display: flex; flex-direction: column; gap: 6px; padding: 12px 14px; background: var(--panel); border: 1px solid var(--border); border-radius: 12px; }
  .tag { align-self: flex-start; font-size: 0.8rem; font-weight: 700; padding: 2px 8px; border-radius: 6px; background: var(--chip); }
  .text { white-space: pre-line; line-height: 1.45; }
</style>
