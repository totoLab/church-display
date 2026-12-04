<script>
  import { untrack } from 'svelte';
  import { live, send, api, post, thumbUrl } from './live.svelte.js';
  import Icon from './Icon.svelte';
  import { t, plural } from './i18n.js';

  // PDFs on this PC (never synced). PC: drop files here or "Apri PDF…", click one to put it on air, delete with the
  // bin. Phone (`big`): the list only; `onshown` takes the phone back to "In onda".
  // `onpreview(hash)`: PC with preview on: a click opens the pages off air. `onlive(hash)`: double click, straight on air.
  // `ondocs(list)`: the list was (re)loaded, so a preview of a deleted document can be closed.
  let { big = false, onshown = () => {}, onpreview = null, onlive = null, ondocs = () => {} } = $props();
  let docs = $state(null); // [{ hash, name, pages, … }], most recently used first
  let q = $state('');
  let jobs = $state([]); // imports in progress or failed: { id, name, step, n, total, error }
  let over = $state(false); // a file is being dragged over the panel
  let confirm = $state(''); // hash whose delete awaits "Elimina"
  let input = $state();

  const load = () => api('/api/docs').then((r) => Array.isArray(r) && ondocs((docs = r)));
  load();
  let seen = live.docs;
  $effect(() => {
    const v = live.docs;
    untrack(() => v !== seen && ((seen = v), load()));
  });

  const fold = (s) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
  let shown = $derived(docs && q.trim() ? docs.filter((d) => fold(d.name).includes(fold(q.trim()))) : docs);

  function show(d) {
    if (onpreview) return onpreview(d.hash);
    send({ cmd: 'show_doc', hash: d.hash });
    onshown();
  }

  /** Open the system file picker (the "Apri PDF…" button and Ctrl O). */
  export function pick() {
    input?.click();
  }

  let seq = 0;
  async function add(files) {
    const pdfs = [...files].filter((f) => f.type === 'application/pdf' || /\.pdf$/i.test(f.name));
    if (!pdfs.length && files.length) jobs.push({ id: ++seq, name: files[0].name, error: t('Non è un PDF: si possono aggiungere solo file PDF.') });
    for (const f of pdfs) await importOne(f); // one at a time: measuring pages is the slow part
  }

  // Store the file, measure it with pdf.js (pages, margins, thumbnails), then send what was measured.
  async function importOne(file) {
    const job = { id: ++seq, name: file.name.replace(/\.pdf$/i, ''), step: 'upload', n: 0, total: 0, error: '' };
    jobs.push(job);
    const j = jobs.find((x) => x.id === job.id); // the reactive copy
    const fail = (msg) => (j.error = msg);
    const up = await post('/api/docs/file', file);
    if (up.error) return fail(up.error);
    if (up.doc) return done(j); // already here: it moved to the top of the list
    j.step = 'pages';
    const thumbs = [];
    let measured;
    try {
      const { analyze } = await import('./pdf.js'); // pdf.js loads only when needed
      measured = await analyze(await file.arrayBuffer(), (n, jpeg, total) => {
        thumbs.push(jpeg);
        j.n = n;
        j.total = total;
      });
    } catch (e) {
      console.warn('pdf import:', e);
      post(`/api/docs/${up.hash}/delete`, {}); // the stored file is no use
      return fail(e?.name === 'PasswordException' ? t('Il PDF è protetto da password: toglila e riprova.') : t('Il PDF non si legge: il file potrebbe essere danneggiato.'));
    }
    const d = await post('/api/docs', { hash: up.hash, name: file.name, pages: measured.pages, crops: measured.crops });
    if (d.error) return fail(d.error);
    j.step = 'thumbs';
    for (let n = 1; n <= thumbs.length; n++) await post(`/api/docs/${up.hash}/thumb/${n}`, thumbs[n - 1]);
    await post('/api/docs/ready', {});
    done(j);
  }
  const done = (j) => (jobs = jobs.filter((x) => x.id !== j.id));

  async function remove(d) {
    confirm = '';
    const r = await post(`/api/docs/${d.hash}/delete`, {});
    if (!r.error) ondocs((docs = docs.filter((x) => x.hash !== d.hash)));
  }

  // Drag and drop. Only files count (dragging text from a field must not light the panel up).
  const files = (e) => [...(e.dataTransfer?.types ?? [])].includes('Files');
  function ondragover(e) {
    if (big || !files(e)) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = 'copy';
    over = true;
  }
  function ondrop(e) {
    if (big || !files(e)) return;
    e.preventDefault();
    over = false;
    add(e.dataTransfer.files);
  }

  function onkey(e) {
    if (e.key === 'Enter' && shown?.length) {
      e.preventDefault();
      show(shown[0]);
      e.currentTarget.blur();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      q = '';
      e.currentTarget.blur();
    }
  }

  const STEP = { upload: 'Copia del file…', pages: 'Preparazione pagine {n} di {total}…', thumbs: 'Quasi fatto…' }; // i18n-keys
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="panel" class:big class:over {ondragover} ondragleave={(e) => !e.currentTarget.contains(e.relatedTarget) && (over = false)} {ondrop}>
  <label for="doc-q">{t('Cerca documento')}</label>
  <div class="search">
    <svg aria-hidden="true" viewBox="0 0 24 24"><circle cx="11" cy="11" r="7" /><path d="M20 20l-4-4" /></svg>
    <input id="doc-q" data-search aria-label={t('Cerca documento per nome')} placeholder={t('Cerca per nome…')} bind:value={q} onkeydown={onkey} autocomplete="off" />
    {#if q}<button class="clear" aria-label={t('Cancella ricerca')} onclick={(e) => { q = ''; e.currentTarget.previousElementSibling.focus(); }}><Icon name="x" /></button>{/if}
  </div>

  {#if !big}
    <input class="file" type="file" accept="application/pdf,.pdf" multiple bind:this={input} onchange={(e) => (add(e.currentTarget.files), (e.currentTarget.value = ''))} />
    <button class="open" onclick={pick}><Icon name="folder" />{t('Apri PDF…')}<small>Ctrl O</small></button>
  {/if}

  {#each jobs as j (j.id)}
    <div class="job" class:err={j.error} role="status">
      <Icon name="file" />
      <div class="what">
        <b>{j.name}</b>
        {#if j.error}
          <span>{j.error}</span>
        {:else}
          <span>{t(STEP[j.step], { n: j.n, total: j.total || '…' })}</span>
          <progress max={j.total || 1} value={j.step === 'pages' ? j.n : j.step === 'thumbs' ? j.total : 0}></progress>
        {/if}
      </div>
      {#if j.error}<button class="icon-btn" aria-label={t('Chiudi')} onclick={() => done(j)}><Icon name="x" /></button>{/if}
    </div>
  {/each}

  <div class="list scrolls flush">
    {#each shown ?? [] as d (d.hash)}
      <div class="doc" class:cur={live.pdf?.hash === d.hash}>
        <button class="pick" onclick={() => show(d)} ondblclick={() => onpreview && onlive?.(d.hash)}>
          <img src={thumbUrl(d.hash, 1)} alt="" loading="lazy" onerror={(e) => (e.currentTarget.style.visibility = 'hidden')} />
          <span class="name">{d.name}</span>
          <span class="meta">{plural(d.pages, '{n} pagina', '{n} pagine')}</span>
        </button>
        {#if !big}
          {#if confirm === d.hash}
            <div class="sure">
              <button class="danger" onclick={() => remove(d)}><Icon name="trash" />{t('Elimina')}</button>
              <button onclick={() => (confirm = '')}>{t('Annulla')}</button>
            </div>
          {:else}
            <button class="icon-btn" aria-label={t('Elimina {name} da questo PC', { name: d.name })} title={t('Elimina da questo PC')} onclick={() => (confirm = d.hash)}><Icon name="trash" /></button>
          {/if}
        {/if}
      </div>
    {:else}
      {#if docs && q.trim()}
        <p class="empty">{t('Nessun documento trovato')}</p>
      {:else if docs && big}
        <p class="empty">{t('Nessun documento. Si aggiungono dal computer, nella scheda Documenti.')}</p>
      {:else if docs}
        <button class="drop" onclick={pick}>
          <Icon name="file" />
          <b>{t('Trascina qui un PDF')}</b>
          <span>{t('oppure fai clic per sceglierlo. Resta su questo computer: non viene sincronizzato.')}</span>
        </button>
      {:else}
        <p class="empty">{t('Caricamento…')}</p>
      {/if}
    {/each}
  </div>

  {#if over}<div class="veil" aria-hidden="true"><Icon name="file" />{t('Rilascia per aggiungere')}</div>{/if}
</div>

<style>
  .panel { position: relative; display: flex; flex-direction: column; gap: 12px; min-height: 0; height: 100%; }
  label { font-size: 0.75rem; font-weight: 700; letter-spacing: 0.04em; text-transform: uppercase; color: var(--muted); }
  .file { display: none; }
  .open { min-height: 48px; display: flex; align-items: center; justify-content: center; gap: 8px; font-weight: 600; }
  .open small { font-weight: 500; font-size: 0.75rem; opacity: 0.8; }
  .job { display: flex; align-items: center; gap: 10px; padding: 10px 12px; border-radius: 10px; background: var(--accent-soft); color: var(--accent-ink); }
  .job.err { background: var(--live-bg); color: var(--live-ink); }
  .what { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 4px; font-size: 0.9rem; }
  .what b { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--text); }
  progress { width: 100%; height: 6px; accent-color: var(--accent); }
  .list { flex: 1; min-height: 0; overflow-y: auto; display: flex; flex-direction: column; gap: 6px; }
  /* Wraps so the Elimina / Annulla confirmation gets its own line instead of squeezing the name to a few letters. */
  .doc { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; }
  .pick { flex: 1; min-width: 0; display: grid; grid-template-columns: 56px 1fr; grid-template-rows: auto auto; column-gap: 12px; align-items: center; padding: 6px 10px 6px 6px; border: 0; background: transparent; text-align: left; border-radius: 10px; }
  .pick:hover { background: var(--accent-soft); }
  .cur .pick { box-shadow: inset 0 0 0 2px var(--live); }
  /* Thumbnail: the first page, letterboxed in a fixed slot so names line up. */
  .pick img { grid-row: 1 / 3; width: 56px; height: 56px; object-fit: contain; background: var(--chip); border-radius: 6px; }
  .name { font-weight: 600; font-size: 1.02rem; overflow-wrap: anywhere; align-self: end; }
  .meta { font-size: 0.85rem; color: var(--muted); align-self: start; }
  .icon-btn { width: 44px; height: 44px; flex: none; display: grid; place-items: center; border-color: transparent; background: transparent; color: var(--muted); }
  .icon-btn:hover { color: var(--text); }
  .sure { display: flex; justify-content: flex-end; gap: 6px; flex: 1 0 100%; padding: 0 0 6px; }
  .sure button { min-height: 44px; padding: 0 12px; display: flex; align-items: center; gap: 6px; font-weight: 600; }
  .danger { background: var(--live); border-color: var(--live); color: #fff; }
  .danger:hover { background: var(--live-hover); }
  .drop { margin-top: 4px; min-height: 200px; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 8px; padding: 24px; text-align: center; border: 2px dashed var(--control-border); border-radius: 14px; background: transparent; color: var(--muted); }
  .drop :global(.icon) { width: 2.4em; height: 2.4em; }
  .drop b { color: var(--text); font-size: 1.1rem; }
  .drop span { max-width: 30ch; font-size: 0.9rem; }
  .empty { color: var(--muted); padding: 10px 12px; margin: 0; }
  .veil { position: absolute; inset: -8px; z-index: 5; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 10px; border: 3px dashed var(--accent); border-radius: 14px; background: color-mix(in srgb, var(--accent-soft) 92%, transparent); color: var(--accent-ink); font-weight: 700; font-size: 1.15rem; pointer-events: none; }
  .veil :global(.icon) { width: 2.4em; height: 2.4em; }
  .big .pick { grid-template-columns: 64px 1fr; min-height: 76px; }
  .big .pick img { width: 64px; height: 64px; }
</style>
