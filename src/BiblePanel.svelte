<script>
  import { send, api } from './live.svelte.js';

  // `compact`: phone layout (one picker at a time). `onshown`: called after a verse is sent live.
  let { compact = false, onshown = () => {} } = $props();
  let translation = $state('');
  let books = $state([]);
  let ref = $state('');
  let found = $state(null); // lookup result for what is typed
  let error = $state('');
  let sel = $state({ book: null, chapter: null, verse: null });
  let step = $state('book'); // compact only: book | chapter | verse
  let ot = $state(false); // testament shown in the book grid

  api('/api/bible').then((b) => {
    translation = b.translation;
    books = b.books;
  });

  // Typed reference → resolved name, live as you type.
  $effect(() => {
    const q = ref.trim();
    found = null;
    error = '';
    if (!q) return;
    const t = setTimeout(async () => {
      const r = await api('/api/bible/lookup', { q });
      if (r.error) error = r.error;
      else found = r;
    }, 150);
    return () => clearTimeout(t);
  });

  let shownBooks = $derived(books.filter((b) => (b.no <= 39) === ot));
  let book = $derived(books.find((b) => b.no === sel.book));
  let chapters = $derived(book ? book.chapters.map((_, i) => i + 1) : []);
  let verses = $derived(book && sel.chapter ? Array.from({ length: book.chapters[sel.chapter - 1] }, (_, i) => i + 1) : []);

  function show(b, chapter, verse) {
    send({ cmd: 'show_verse', book: b, chapter, verse });
    sel = { book: b, chapter, verse };
    onshown();
  }
  function submit() {
    if (found) show(found.book, found.chapter, found.verse);
  }
  function pickBook(no) {
    sel = { book: no, chapter: null, verse: null };
    step = 'chapter';
  }
  function pickChapter(c) {
    sel = { ...sel, chapter: c, verse: null };
    step = 'verse';
  }
  const label = $derived(found ? `${found.name} ${found.chapter}:${found.verse}${found.to > found.verse ? '-' + found.to : ''}` : '');
</script>

<div class="panel" class:compact>
  <label for="bible-ref">Scrivi il riferimento</label>
  <div class="row">
    <div class="search">
      <svg aria-hidden="true" viewBox="0 0 24 24"><circle cx="11" cy="11" r="7" /><path d="M20 20l-4-4" /></svg>
      <input id="bible-ref" data-search placeholder="gv 3 16" bind:value={ref} onkeydown={(e) => e.key === 'Enter' && submit()} autocomplete="off" />
    </div>
    {#if compact}<button class="on go" disabled={!found} onclick={submit}>Mostra</button>{/if}
  </div>
  {#if found}
    <div class="resolved">→ {label}</div>
  {:else if error}
    <div class="err">{error}</div>
  {:else}
    <div class="hint">Esempi: gv 3 16 · gv 3:16-18 · sal 23 · john 3 16 — Invio per mostrare</div>
  {/if}
  {#if !translation && books.length === 0}<div class="err">Nessuna Bibbia importata</div>{/if}

  <div class="or"><span>oppure scegli</span></div>

  {#if compact}
    <div class="steps">
      <button class:primary={step === 'book'} onclick={() => (step = 'book')}>{book ? book.name : 'Libro'}</button>
      <button class:primary={step === 'chapter'} disabled={!book} onclick={() => (step = 'chapter')}>{sel.chapter ? 'Cap. ' + sel.chapter : 'Capitolo'}</button>
      <button class:primary={step === 'verse'} disabled={!sel.chapter} onclick={() => (step = 'verse')}>Versetto</button>
    </div>
  {/if}

  <div class="pickers">
    {#if !compact || step === 'book'}
      <div class="col">
        <div class="cap">LIBRO · {ot ? 'ANTICO' : 'NUOVO'} TESTAMENTO</div>
        <div class="grid books">
          {#each shownBooks as b (b.no)}
            <button class:primary={sel.book === b.no} onclick={() => pickBook(b.no)}>{b.name}</button>
          {/each}
        </div>
        <button class="dashed" onclick={() => (ot = !ot)}>{ot ? 'Nuovo' : 'Antico'} Testamento…</button>
      </div>
    {/if}
    {#if !compact || step !== 'book'}
      <div class="col">
        {#if !compact || step === 'chapter'}
          <div class="cap">CAPITOLO</div>
          <div class="grid nums">
            {#each chapters as c (c)}
              <button class:primary={sel.chapter === c} onclick={() => pickChapter(c)}>{c}</button>
            {:else}
              <div class="hint wide">Scegli un libro</div>
            {/each}
          </div>
        {/if}
        {#if !compact || step === 'verse'}
          <div class="cap">VERSETTO</div>
          <div class="grid nums">
            {#each verses as v (v)}
              <button class:on={sel.verse === v} onclick={() => show(sel.book, sel.chapter, v)}>{v}</button>
            {:else}
              <div class="hint wide">Scegli un capitolo</div>
            {/each}
          </div>
        {/if}
      </div>
    {/if}
  </div>
</div>

<style>
  .panel { display: flex; flex-direction: column; gap: 12px; min-height: 0; height: 100%; overflow-y: auto; }
  label { font-size: 0.8rem; font-weight: 600; color: var(--muted); }
  .row { display: flex; gap: 8px; }
  input { font-size: 1.25rem; font-weight: 600; height: 52px; }
  .search { position: relative; flex: 1; min-width: 0; }
  .search input { padding-left: 48px; }
  .search svg { position: absolute; left: 14px; top: 50%; transform: translateY(-50%); width: 24px; height: 24px; fill: none; stroke: var(--muted); stroke-width: 2.5; stroke-linecap: round; pointer-events: none; }
  .go { height: 52px; padding: 0 18px; font-weight: 700; }
  .go:disabled { opacity: 0.5; cursor: default; }
  .resolved { font-weight: 600; color: var(--accent-ink); }
  .err { font-weight: 600; color: var(--live-ink); }
  .hint { font-size: 0.85rem; color: var(--muted); }
  .hint.wide { grid-column: 1 / -1; }
  .or { display: flex; align-items: center; gap: 8px; font-size: 0.8rem; font-weight: 600; color: var(--muted); }
  .or::after { content: ''; flex: 1; height: 1px; background: var(--border); }
  .pickers { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; align-items: start; }
  .col { display: flex; flex-direction: column; gap: 8px; }
  .cap { font-size: 0.75rem; font-weight: 700; letter-spacing: 0.04em; color: var(--muted); }
  .grid { display: grid; gap: 4px; }
  .books { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .nums { grid-template-columns: repeat(6, minmax(0, 1fr)); }
  .grid button { height: 36px; padding: 0 8px; border-radius: 8px; font-size: 0.9rem; font-weight: 500; }
  .books button { text-align: left; font-size: 0.85rem; padding: 0 6px; white-space: nowrap; }
  .nums button { padding: 0; }
  .dashed { height: 36px; border-style: dashed; background: transparent; font-size: 0.9rem; }
  .steps { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 6px; }
  .steps button { height: 48px; font-weight: 600; font-size: 0.9rem; }
  .steps button:disabled { opacity: 0.5; cursor: default; }
  .compact .pickers { grid-template-columns: 1fr; }
  .compact .grid button { height: 48px; font-size: 1rem; }
  .compact .nums { grid-template-columns: repeat(6, minmax(0, 1fr)); gap: 6px; }
  .compact .books { grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 6px; }
</style>
