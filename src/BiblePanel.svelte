<script>
  import Icon from './Icon.svelte';
  import { t } from './i18n.js';
  import { send, api, live, useBible } from './live.svelte.js';
  import { MediaQuery } from 'svelte/reactivity';
  import { tick, untrack } from 'svelte';

  // `compact`: touch layout (big buttons); on a phone the pickers come one at a time (`stepped`), on a tablet side by side. `onshown`: called after a verse is sent live.
  // `onlive(book, chapter, verse)`: double click on a verse with preview on puts it straight on air.
  // `onpreview(book, chapter, verse)`: PC with preview on: the chapter opens in the middle column instead of going on air.
  // `previewing`: a preview is open; when it closes the pickers go back to the verse on air.
  let { compact = false, onshown = () => {}, onpreview = null, onlive = null, previewing = false } = $props();
  let translation = $state('');
  let books = $state([]);
  let ref = $state('');
  let found = $state(null); // lookup result for what is typed
  let error = $state('');
  let hits = $state([]); // not a reference: verses containing the typed words
  let hi = $state(0); // the hit Enter shows; ↓ ↑ move it
  let panel;
  let searching = $state(false); // the lookup is taking long enough to say so
  let sel = $state({ book: null, chapter: null, verse: null });
  let step = $state('book'); // stepped only: book | chapter | verse
  // A tablet (both sides ≥ 600 px) has room for book | chapter | verse at once; a phone, either way round, doesn't.
  const tablet = new MediaQuery('(pointer: coarse) and (min-width: 600px) and (min-height: 600px)');
  const stepped = $derived(compact && !tablet.current);
  let ot = $state(false); // testament shown in the book grid
  let saved = $state([]); // every stored Bible (Settings → Importa adds them); the picker shows when there are several

  // Reloaded when sync, Settings or the picker changes the Bible.
  $effect(() => {
    live.library;
    api('/api/bible').then((b) => {
      translation = b.translation;
      books = b.books;
    });
    api('/api/bibles').then((l) => (saved = l));
  });
  // The verse on air follows to the new translation; with preview on it stays as it is and, like picking a chapter,
  // the chapter picked here (or else the one on air) opens in preview in the new translation.
  async function switchTo(translation) {
    const r = await useBible(translation, !!onpreview);
    const at = sel.chapter ? sel : r?.air;
    if (onpreview && at) onpreview(at.book, at.chapter, at.verse);
  }

  // Back from a preview: the pickers show the verse on air again, not the chapter that was previewed.
  let wasPreviewing = false;
  $effect(() => {
    const p = previewing;
    untrack(() => {
      if (wasPreviewing && !p && live.kind === 'bible' && live.chapter) {
        const [b, chapter] = live.chapter;
        sel = { book: b, chapter, verse: live.index + 1 };
        ot = b <= 39;
      }
      wasPreviewing = p;
    });
  });

  // Typed reference → resolved name, live as you type. The last answer stays on screen until the next one arrives
  // (clearing it on every key made the line blink); `asked` says which text it answers, so Enter never shows a stale one.
  let asked = '';
  $effect(() => {
    const q = ref.trim();
    live.library; // another Bible made active elsewhere: ask again, in that one
    if (!q) {
      found = null;
      hits = [];
      error = asked = '';
      searching = false;
      return;
    }
    let slow;
    const timer = setTimeout(async () => {
      // Only after a moment: a reference answers at once and a spinner would just blink.
      slow = setTimeout(() => (searching = true), 150);
      const r = await api('/api/bible/lookup', { q }).finally(() => clearTimeout(slow));
      if (ref.trim() !== q) return;
      searching = false;
      asked = q;
      found = r.error ? null : r;
      error = r.error ?? '';
      hits = r.verses ?? [];
      hi = 0;
    }, 150);
    return () => {
      clearTimeout(timer);
      clearTimeout(slow);
    };
  });

  // Traditional sections of the 66-book canon, by book number; each gets a colour (`--c1`…`--c5`).
  const SECTIONS = [
    [5, t('Pentateuco')], [17, t('Libri storici')], [22, t('Libri poetici')], [27, t('Profeti maggiori')], [39, t('Profeti minori')],
    [43, t('Vangeli')], [44, t('Atti')], [57, t('Lettere di Paolo')], [65, t('Lettere generali')], [66, t('Apocalisse')],
  ];
  const sectionOf = (no) => {
    const i = SECTIONS.findIndex(([last]) => no <= last);
    return i < 0 ? { name: t('Altri libri'), color: 0 } : { name: SECTIONS[i][1], color: (i % 5) + 1 };
  };
  let groups = $derived(
    books
      .filter((b) => (b.no <= 39) === ot)
      .reduce((gs, b) => {
        const sec = sectionOf(b.no);
        if (gs.at(-1)?.name !== sec.name) gs.push({ ...sec, books: [] });
        gs.at(-1).books.push(b);
        return gs;
      }, []),
  );
  let book = $derived(books.find((b) => b.no === sel.book));
  let chapters = $derived(book ? book.chapters.map((_, i) => i + 1) : []);
  let verses = $derived(book && sel.chapter ? Array.from({ length: book.chapters[sel.chapter - 1] }, (_, i) => i + 1) : []);

  function show(b, chapter, verse) {
    if (onpreview) onpreview(b, chapter, verse);
    else send({ cmd: 'show_verse', book: b, chapter, verse });
    sel = { book: b, chapter, verse };
    ot = b <= 39; // the book grid follows what went on air (e.g. a typed reference)
    if (!onpreview) onshown();
  }
  /** Shows what is typed (looked up now if the live answer is behind the typing); true if a verse went on air. */
  async function submit() {
    const q = ref.trim();
    const r = q === asked ? (found ?? hits[hi]) : q && (await api('/api/bible/lookup', { q }));
    const v = r?.error ? r.verses?.[0] : r;
    if (!v) return false;
    show(v.book, v.chapter, v.verse);
    return true;
  }
  // Enter shows the verse (of several found, the one picked with ↓ ↑, the first by default) and leaves the box,
  // so the arrows go verse by verse; Esc clears and leaves.
  async function onkey(e) {
    if ((e.key === 'ArrowDown' || e.key === 'ArrowUp') && hits.length) {
      e.preventDefault();
      hi = Math.max(0, Math.min(hits.length - 1, hi + (e.key === 'ArrowDown' ? 1 : -1)));
      tick().then(() => panel.querySelector('.hits .hi')?.scrollIntoView({ block: 'nearest' }));
    } else if (e.key === 'Enter') {
      const box = e.currentTarget;
      if (await submit()) box.blur();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      ref = '';
      e.currentTarget.blur();
    }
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

<div class="panel scrolls" class:flush={!compact} class:compact class:stepped class:sidebyside={compact && !stepped} bind:this={panel}>
  {#if saved.length > 1}
    <div class="which">
      <label for="bible-which">{t('Bibbia')}</label>
      <select id="bible-which" value={translation} onchange={(e) => switchTo(e.currentTarget.value)}>
        {#each saved as b (b.translation)}<option value={b.translation}>{b.translation}</option>{/each}
      </select>
    </div>
  {/if}
  <label for="bible-ref">{t('Riferimento o parole del versetto')}</label>
  <div class="row">
    <div class="search">
      <svg aria-hidden="true" viewBox="0 0 24 24"><circle cx="11" cy="11" r="7" /><path d="M20 20l-4-4" /></svg>
      <input id="bible-ref" data-search placeholder={t('gv 3 16')} bind:value={ref} onkeydown={onkey} autocomplete="off" />
      {#if ref}<button class="clear" aria-label={t('Cancella riferimento')} onclick={(e) => { ref = ''; e.currentTarget.previousElementSibling.focus(); }}><Icon name="x" /></button>{/if}
    </div>
    {#if compact}<button class="on go" disabled={!found} onclick={submit}><Icon name="play" />{t('Mostra')}</button>{/if}
  </div>
  <div class="say">
    {#if searching}
      <div class="hint searching" role="status"><Icon name="refresh" />{t('Cerco…')}</div>
    {:else if found}
      <div class="resolved">→ {label}</div>
    {:else if hits.length}
      <div class="hint">{t('Versetti con queste parole')}{#if !compact}<br />{t('↓ ↑ per scegliere · Invio per mostrare')}{/if}</div>
    {:else if error}
      <div class="err">{error}</div>
    {:else}
      <div class="hint">{t('Esempi: gv 3 16 · gv 3:16-18 · sal 23 · john 3 16')}{#if !compact}<br />{t('Invio per mostrare · Esc per uscire')}{/if}</div>
    {/if}
  </div>
  {#if !translation && books.length === 0}<div class="err">{t('Nessuna Bibbia importata')}</div>{/if}

  {#if hits.length}
    <div class="hits">
      {#each hits as h, i (`${h.book} ${h.chapter} ${h.verse}`)}
        <button class:hi={i === hi} onclick={() => show(h.book, h.chapter, h.verse)} ondblclick={() => onpreview && onlive?.(h.book, h.chapter, h.verse)}>
          <b>{h.name} {h.chapter}:{h.verse}</b><span>{h.text}</span>
        </button>
      {/each}
    </div>
  {:else}
  <div class="or"><span>{t('oppure scegli')}</span></div>

  {#if stepped}
    <div class="steps">
      <button class:primary={step === 'book'} onclick={() => (step = 'book')}>{book ? book.name : t('Libro')}</button>
      <button class:primary={step === 'chapter'} disabled={!book} onclick={() => (step = 'chapter')}>{sel.chapter ? t('Cap. {n}', { n: sel.chapter }) : t('Capitolo')}</button>
      <button class:primary={step === 'verse'} disabled={!sel.chapter} onclick={() => (step = 'verse')}>{t('Versetto')}</button>
    </div>
  {/if}

  <div class="pickers">
    {#if !stepped || step === 'book'}
      <div class="col">
        <div class="cap">{t('Libro · Testamento')}</div>
        <div class="testament" role="group" aria-label={t('Testamento')}>
          <button class:primary={ot} aria-pressed={ot} onclick={() => (ot = true)}>{t(compact ? 'Antico Testamento' : 'Antico')}</button>
          <button class:primary={!ot} aria-pressed={!ot} onclick={() => (ot = false)}>{t(compact ? 'Nuovo Testamento' : 'Nuovo')}</button>
        </div>
        {#each groups as g (g.name)}
          <div class="section" style="--c: var(--c{g.color})">
            <div class="sec-name"><i></i>{g.name}</div>
            <div class="grid books">
              {#each g.books as b (b.no)}
                <button class:primary={sel.book === b.no} title={b.name} onclick={() => pickBook(b.no)}>{b.name}</button>
              {/each}
            </div>
          </div>
        {/each}
      </div>
    {/if}
    {#if !stepped || step !== 'book'}
      <div class="col">
        {#if !stepped || step === 'chapter'}
          <div class="cap chap">{t('Capitolo')}</div>
          <div class="grid nums chap">
            {#each chapters as c (c)}
              <button class:primary={sel.chapter === c} onclick={() => pickChapter(c)}>{c}</button>
            {:else}
              <div class="hint wide">{t('Scegli un libro')}</div>
            {/each}
          </div>
        {/if}
        {#if !stepped || step === 'verse'}
          <div class="cap vers">{t('Versetto')}</div>
          <div class="grid nums vers">
            {#each verses as v (v)}
              <button class:on={sel.verse === v} onclick={() => show(sel.book, sel.chapter, v)} ondblclick={() => onpreview && onlive?.(sel.book, sel.chapter, v)}>{v}</button>
            {:else}
              <div class="hint wide">{t('Scegli un capitolo')}</div>
            {/each}
          </div>
        {/if}
      </div>
    {/if}
  </div>
  {/if}
</div>

<style>
  /* Section colours: ≥3:1 against the panel in each palette. */
  .panel { --c0: var(--muted); --c1: #b45309; --c2: #15803d; --c3: #7e22ce; --c4: #0f766e; --c5: #be185d; } /* lint-ok */
  @media (prefers-color-scheme: dark) {
    .panel { --c1: #fbbf24; --c2: #4ade80; --c3: #c084fc; --c4: #2dd4bf; --c5: #f472b6; } /* lint-ok */
  }
  .section { display: flex; flex-direction: column; gap: 4px; }
  .sec-name { display: flex; align-items: center; gap: 6px; font-size: 0.75rem; font-weight: 700; color: var(--c); }
  .sec-name i { width: 10px; height: 10px; border-radius: 50%; background: var(--c); }
  .section .books button:not(.primary) { border-left: 5px solid var(--c); background: color-mix(in srgb, var(--c) 9%, var(--panel)); }
  .section .books button:not(.primary):hover { background: color-mix(in srgb, var(--c) 18%, var(--panel)); }
  .panel { display: flex; flex-direction: column; gap: 12px; min-height: 0; height: 100%; overflow-y: auto; }
  label, .or, .cap { font-size: 0.75rem; font-weight: 700; letter-spacing: 0.04em; text-transform: uppercase; color: var(--muted); }
  .row { display: flex; gap: 8px; }
  .which { display: flex; align-items: center; gap: 10px; }
  .which select { flex: 1; min-width: 0; height: 36px; font-weight: 600; }
  .search { flex: 1; min-width: 0; }
  .go { height: 52px; padding: 0 18px; font-weight: 700; }
  .go:disabled { opacity: 0.5; cursor: default; }
  /* Result, error or the two-line hint: same height, so the pickers below don't jump while typing. */
  .say { min-height: 2.5em; flex: none; }
  .resolved { font-weight: 600; color: var(--accent-ink); }
  .err { font-weight: 600; color: var(--live-ink); }
  .hint { font-size: 0.85rem; color: var(--muted); text-wrap: pretty; }
  .searching { display: flex; align-items: center; gap: 6px; }
  .searching :global(.icon) { animation: spin .6s linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
  @media (prefers-reduced-motion: reduce) { .searching :global(.icon) { animation-duration: 2s; } }
  /* Phone held sideways hides the examples hint below; this one stays. */
  .stepped .say .hint.searching { display: flex; }
  .hint.wide { grid-column: 1 / -1; }
  .or { display: flex; align-items: center; gap: 8px; }
  .or::after { content: ''; flex: 1; height: 1px; background: var(--border); }
  .pickers { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; align-items: start; }
  .col { display: flex; flex-direction: column; gap: 8px; }
  .grid { display: grid; gap: 4px; }
  .books { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .nums { grid-template-columns: repeat(6, minmax(0, 1fr)); }
  .grid button { height: 36px; padding: 0 8px; border-radius: 8px; font-size: 0.9rem; font-weight: 500; }
  .books button { text-align: left; font-size: 0.85rem; padding: 0 8px; line-height: 1.1; overflow: hidden; overflow-wrap: anywhere; }
  .nums button { padding: 0; }
  .hits { display: flex; flex-direction: column; gap: 4px; }
  .hits button { display: flex; flex-direction: column; align-items: flex-start; flex: none; height: auto; padding: 8px 10px; text-align: left; font-weight: 400; font-size: 0.85rem; }
  .hits span { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; overflow: hidden; }
  .compact .hits button { font-size: 1rem; }
  .panel:not(.compact) .hits button.hi { box-shadow: inset 0 0 0 2px var(--accent); }
  .testament { display: grid; grid-template-columns: 1fr 1fr; gap: 4px; padding: 4px; background: var(--chip); border-radius: 10px; }
  .testament button { height: 40px; border: 0; background: transparent; font-weight: 600; font-size: 0.9rem; padding: 0 6px; }
  .testament button.primary { background: var(--accent); color: #fff; }
  .compact .testament button { height: 48px; font-size: 1rem; }
  .steps { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 6px; }
  .steps button { height: 48px; font-weight: 600; font-size: 0.9rem; }
  .steps button:disabled { opacity: 0.5; cursor: default; }
  .compact .which select { height: 48px; font-size: 1rem; }
  .compact .pickers { grid-template-columns: 1fr; }
  .compact .grid button { height: 48px; font-size: 1rem; }
  .compact .nums { grid-template-columns: repeat(6, minmax(0, 1fr)); gap: 6px; }
  .compact .books { gap: 6px; }
  /* Tablet: search on top, then book | chapter | verse, each column scrolling on its own (a long book's chapters can't push the verses away). */
  .sidebyside .pickers { flex: 1; min-height: 300px; grid-template-columns: 2fr 1fr 1fr; grid-template-rows: auto minmax(0, 1fr); align-items: stretch; }
  .sidebyside .pickers > .col:first-child { grid-area: 1 / 1 / 3 / 2; overflow-y: auto; }
  .sidebyside .pickers > .col:last-child { display: contents; }
  .sidebyside .chap { grid-column: 2; }
  .sidebyside .vers { grid-column: 3; }
  .sidebyside .grid.chap, .sidebyside .grid.vers { grid-row: 2; overflow-y: auto; align-content: start; }
  .sidebyside .nums { grid-template-columns: repeat(auto-fill, minmax(52px, 1fr)); }
  /* Phone held sideways (too short for a stack): search and steps in a left column, the picker filling the right one and scrolling alone. */
  @media (orientation: landscape) and (pointer: coarse) {
    .stepped { display: grid; grid-template-columns: 250px minmax(0, 1fr); grid-template-rows: repeat(6, auto) minmax(0, 1fr); column-gap: 16px; row-gap: 10px; }
    .stepped > * { grid-column: 1; }
    .stepped > label { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
    .stepped .or { display: none; }
    /* Mostra sits under the reference it found, so the box gets the column's whole width. */
    .stepped .row { display: contents; }
    .stepped .go { order: 1; height: 44px; justify-content: center; }
    .stepped .steps { order: 2; }
    /* No examples line: no room, and the box's placeholder already shows one. min-height 0 let iOS shrink the row under its text. */
    .stepped .say { min-height: auto; }
    .stepped .say .hint { display: none; }
    .stepped .steps { grid-template-columns: 1fr; }
    .stepped .steps button { height: 44px; }
    .stepped .hits { grid-column: 2; grid-row: 1 / -1; min-height: 0; overflow-y: auto; }
    .stepped .pickers { grid-column: 2; grid-row: 1 / -1; min-height: 0; overflow-y: auto; }
    .stepped .nums { grid-template-columns: repeat(10, minmax(0, 1fr)); }
  }
</style>
