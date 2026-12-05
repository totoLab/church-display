<script>
  import { untrack } from 'svelte';
  import { live, send, api, post, thumbUrl, docFileUrl, clock } from './live.svelte.js';
  import { probe } from './video.js';
  import Icon from './Icon.svelte';
  import { t, tError, plural } from './i18n.js';

  // PDFs and videos on this PC (used where they are, never synced). PC: drop files on the window or "Apri file…" (in the header), click one to put it on air, close with the
  // ×. Phone (`big`): the list only; `onshown` takes the phone back to "In onda".
  // `onpreview(hash)`: PC with preview on: a click opens the pages off air. `onlive(hash)`: double click, straight on air.
  // `ondocs(list)`: the list was (re)loaded, so a preview of a deleted document can be closed.
  let { big = false, onshown = () => {}, onpreview = null, onlive = null, ondocs = () => {} } = $props();
  let docs = $state(null); // [{ hash, name, pages, … }], most recently used first
  let q = $state('');
  let jobs = $state([]); // imports in progress or failed: { id, name, step, n, total, error }
  let over = $state(false); // a file is being dragged over the panel
  let confirm = $state(''); // hash whose closing awaits "Chiudi"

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

  /** Open the system file picker (the header's "Apri file…" button and Ctrl O). */
  export async function pick() {
    add(await post('/api/docs/pick', {}));
  }

  let seq = 0;
  async function add({ files = [], error }) {
    if (error) jobs.push({ id: ++seq, name: t('Apri file…'), error });
    for (const f of files) await importOne(f); // one at a time: measuring pages is the slow part
  }

  // The core took note of the file where it is; measure it (pdf.js: pages, margins, thumbnails; a video: duration,
  // poster), then send what was measured.
  async function importOne(file) {
    const job = { id: ++seq, name: file.name.replace(/\.(pdf|mp4|m4v|webm)$/i, ''), step: 'pages', n: 0, total: 0, error: '' };
    jobs.push(job);
    const j = jobs.find((x) => x.id === job.id); // the reactive copy
    const fail = (msg) => (j.error = msg);
    if (file.error) return fail(tError(file.error));
    if (file.doc) return done(j); // already here: it moved to the top of the list
    if (/\.(mp4|m4v|webm)$/i.test(file.name)) return importVideo(j, file);
    const thumbs = [];
    let measured;
    try {
      const { analyze } = await import('./pdf.js'); // pdf.js loads only when needed
      const bytes = await (await fetch(docFileUrl(file.hash))).arrayBuffer();
      measured = await analyze(bytes, (n, jpeg, total) => {
        thumbs.push(jpeg);
        j.n = n;
        j.total = total;
      });
    } catch (e) {
      console.warn('pdf import:', e);
      post(`/api/docs/${file.hash}/delete`, {}); // not added: forget the file
      return fail(e?.name === 'PasswordException' ? t('Il PDF è protetto da password: toglila e riprova.') : t('Il PDF non si legge: il file potrebbe essere danneggiato.'));
    }
    const d = await post('/api/docs', { hash: file.hash, name: file.name, pages: measured.pages, crops: measured.crops });
    if (d.error) return fail(d.error);
    j.step = 'thumbs';
    for (let n = 1; n <= thumbs.length; n++) await post(`/api/docs/${file.hash}/thumb/${n}`, thumbs[n - 1]);
    await post('/api/docs/ready', {});
    done(j);
  }

  // This PC's webview decides what it can play: a file it can't is not added.
  async function importVideo(j, { hash, name }) {
    j.step = 'video';
    let v;
    try {
      v = await probe(docFileUrl(hash));
    } catch (e) {
      console.warn('video import:', e);
      post(`/api/docs/${hash}/delete`, {});
      return (j.error = t('Formato video non supportato: converti il file in MP4 (H.264) o WebM.'));
    }
    const d = await post('/api/docs', { hash, name, duration: v.duration });
    if (d.error) return (j.error = d.error);
    if (v.poster) await post(`/api/docs/${hash}/thumb/1`, v.poster);
    await post('/api/docs/ready', {});
    done(j);
  }
  const done = (j) => (jobs = jobs.filter((x) => x.id !== j.id));

  async function remove(d) {
    confirm = '';
    const r = await post(`/api/docs/${d.hash}/delete`, {});
    if (!r.error) ondocs((docs = docs.filter((x) => x.hash !== d.hash)));
  }

  // Drag and drop arrives from the core (see `drag_drop` in main.rs); only the PC's list takes it.
  $effect(() => {
    if (big) return;
    const drag = (e) => (over = e.detail);
    const drop = (e) => ((over = false), add(e.detail));
    addEventListener('cd-drag', drag);
    addEventListener('cd-drop', drop);
    return () => (removeEventListener('cd-drag', drag), removeEventListener('cd-drop', drop));
  });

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

  const STEP = { pages: 'Preparazione pagine {n} di {total}…', thumbs: 'Quasi fatto…', video: 'Controllo del video…' }; // i18n-keys
</script>

<div class="panel" class:big class:over>
  <label for="doc-q">{t('Cerca documento')}</label>
  <div class="search">
    <svg aria-hidden="true" viewBox="0 0 24 24"><circle cx="11" cy="11" r="7" /><path d="M20 20l-4-4" /></svg>
    <input id="doc-q" data-search aria-label={t('Cerca documento per nome')} placeholder={t('Cerca per nome…')} bind:value={q} onkeydown={onkey} autocomplete="off" />
    {#if q}<button class="clear" aria-label={t('Cancella ricerca')} onclick={(e) => { q = ''; e.currentTarget.previousElementSibling.focus(); }}><Icon name="x" /></button>{/if}
  </div>

  {#each jobs as j (j.id)}
    <div class="job" class:err={j.error} role="status">
      <Icon name="file" />
      <div class="what">
        <b>{j.name}</b>
        {#if j.error}
          <span>{j.error}</span>
        {:else}
          <span>{t(STEP[j.step], { n: j.n, total: j.total || '…' })}</span>
          <!-- No value = busy: opening a file and checking a video have no count. -->
          <progress max={j.total || 1} value={j.step === 'pages' ? j.n || undefined : j.step === 'thumbs' ? j.total : undefined}></progress>
        {/if}
      </div>
      {#if j.error}<button class="icon-btn" aria-label={t('Chiudi')} onclick={() => done(j)}><Icon name="x" /></button>{/if}
    </div>
  {/each}

  <div class="list scrolls flush">
    {#each shown ?? [] as d (d.hash)}
      <div class="doc" class:cur={(live.pdf ?? live.video)?.hash === d.hash}>
        <button class="pick" disabled={d.missing} onclick={() => show(d)} ondblclick={() => onpreview && onlive?.(d.hash)}>
          <img src={thumbUrl(d.hash, 1)} alt="" loading="lazy" onerror={(e) => (e.currentTarget.style.visibility = 'hidden')} />
          <span class="name">{d.name}</span>
          <span class="meta">{#if d.missing}{t('File non trovato')}{:else if d.kind === 'video'}<Icon name="film" /> {clock(d.duration)}{:else}{plural(d.pages, '{n} pagina', '{n} pagine')}{/if}</span>
        </button>
        {#if !big}
          {#if confirm === d.hash}
            <div class="sure">
              <button class="danger" onclick={() => remove(d)}><Icon name="x" />{t('Chiudi')}</button>
              <button onclick={() => (confirm = '')}>{t('Annulla')}</button>
            </div>
          {:else}
            <button class="icon-btn" aria-label={t('Chiudi {name}', { name: d.name })} title={t('Chiudi (il file resta sul computer)')} onclick={() => (confirm = d.hash)}><Icon name="x" /></button>
          {/if}
        {/if}
      </div>
    {:else}
      {#if docs && q.trim()}
        <p class="empty">{t('Nessun documento trovato')}</p>
      {:else if docs && big}
        <p class="empty">{t('Nessun documento. Si aggiungono dal computer, nella scheda File.')}</p>
      {:else if docs}
        <button class="drop" onclick={pick}>
          <Icon name="file" />
          <b>{t('Trascina qui un PDF o un video')}</b>
          <span>{t('oppure fai clic per sceglierlo. Il file resta dov’è: non viene copiato né sincronizzato.')}</span>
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
  .pick:disabled { opacity: 0.55; }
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
