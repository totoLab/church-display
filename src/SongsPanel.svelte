<script>
  import { tick, untrack } from 'svelte';
  import { live, send, api } from './live.svelte.js';
  import Icon from './Icon.svelte';
  import { t } from './i18n.js';
  import { bookColor } from './bookColor.js';

  // `big`: phone sizing. `onshown`: called after a song is sent live (the phone jumps back to "In onda").
  // `onedit(id, book, newBook)`: PC only; opens the editor from the deleted-songs list ('' = new song).
  // While the editor is open, `onpick` replaces "show live" (clicking a song opens it in the editor) and
  // `current` is the song being edited.
  // `onpreview(id)`: PC with preview on (Settings → Generale): a click shows the song in the middle column, not on air.
  // `onlive(id)`: double click with preview on puts the song straight on air.
  let { big = false, onshown = () => {}, onedit = null, onpick = null, onpreview = null, onlive = null, current = '' } = $props();
  let q = $state('');
  let books = $state([]); // [{ name, count }]
  let loaded = $state(false); // songbook list arrived (an empty library is not "loading")
  let results = $state(null); // search hits, or null while not searching
  let cache = $state({}); // book → songs, loaded when a songbook is first opened
  let open = $state({}); // browse mode: book → expanded
  let closed = $state({}); // search mode: book → collapsed by the user (groups start expanded)
  let seq = 0;
  let deleted = $state(null); // songs whose last change is a deletion, loaded when that group is opened
  let showDeleted = $state(false);
  let version = $state(0); // bumped when the library changes, re-runs the search

  const loadBooks = () => api('/api/songbooks').then((b) => ((books = b), (loaded = true)));
  loadBooks();

  // Someone saved, deleted or restored a song (here or on another client): reload what is on screen.
  let seen = live.library;
  $effect(() => {
    const v = live.library;
    untrack(() => {
      if (v === seen) return;
      seen = v;
      loadBooks();
      // Closed songbooks are dropped; open ones keep their list until the new one arrives (no «Caricamento…» blink).
      cache = Object.fromEntries(Object.keys(open).filter((name) => open[name] && cache[name]).map((name) => [name, cache[name]]));
      for (const name of Object.keys(open)) if (open[name]) api('/api/songs', { book: name, limit: 2000 }).then((r) => (cache[name] = r));
      if (showDeleted) api('/api/songs/deleted').then((r) => (deleted = r));
      else deleted = null;
      version++;
    });
  });

  // Debounced server-side search (title + lyrics, accent-insensitive).
  $effect(() => {
    const query = q.trim();
    const mine = ++seq;
    version;
    untrack(() => (closed = {}));
    if (!query) {
      results = null;
      return;
    }
    const t = setTimeout(() => api('/api/songs', { q: query, limit: 500 }).then((r) => mine === seq && (results = r)), 120);
    return () => clearTimeout(t);
  });

  // The same toggle-with-list look in both modes; search just fills each list with its matches.
  let groups = $derived(
    results
      ? books
          
          .map((b) => ({ name: b.name, color: b.color, songs: results.filter((s) => s.book === b.name), expanded: !closed[b.name] }))
          .filter((g) => g.songs.length)
      : books.map((b) => ({ name: b.name, color: b.color, count: b.count, songs: cache[b.name] ?? null, expanded: !!open[b.name] })),
  );

  function toggle(name) {
    if (results) return (closed[name] = !closed[name]);
    open[name] = !open[name];
    if (open[name] && !cache[name]) api('/api/songs', { book: name, limit: 2000 }).then((r) => (cache[name] = r));
  }

  function toggleDeleted() {
    showDeleted = !showDeleted;
    if (showDeleted && !deleted) api('/api/songs/deleted').then((r) => (deleted = r));
  }

  function show(id) {
    if (onpick) return onpick(id);
    if (onpreview) return onpreview(id);
    send({ cmd: 'show_song', id });
    onshown();
  }

  // Keyboard in the search box: ↓ ↑ move through the hits in the order shown, Enter shows the highlighted one
  // (the first by default) and leaves the box so the arrows drive the slides again; Esc clears and leaves.
  let hits = $derived(results ? groups.filter((g) => g.expanded).flatMap((g) => g.songs) : []);
  let hi = $state(0);
  let panel;
  $effect(() => {
    results;
    hi = 0;
  });
  $effect(() => {
    hi, hits;
    tick().then(() => panel?.querySelector('.song.hi')?.scrollIntoView({ block: 'nearest' }));
  });
  function onkey(e) {
    const el = e.currentTarget;
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      if (!hits.length) return;
      e.preventDefault();
      hi = Math.max(0, Math.min(hits.length - 1, hi + (e.key === 'ArrowDown' ? 1 : -1)));
    } else if (e.key === 'Enter' && hits[hi]) {
      e.preventDefault();
      show(hits[hi].id);
      el.blur();
    } else if (e.key === 'Escape') {
      e.preventDefault(); // the editor's Esc (close) must not fire too
      q = '';
      el.blur();
    }
  }
  // Number column as wide as the longest number in the list, so numbers line up without wasted space.
  const numWidth = (list) => String(Math.max(0, ...(list ?? []).map((s) => s.number || 0)) || '').length;
</script>

<div class="panel" class:big bind:this={panel}>
  <label for="song-q">{t('Cerca canto')}</label>
  <div class="search">
    <svg aria-hidden="true" viewBox="0 0 24 24"><circle cx="11" cy="11" r="7" /><path d="M20 20l-4-4" /></svg>
    <input id="song-q" data-search aria-label={t('Cerca canto per titolo, testo o numero')} placeholder={t('Cerca per titolo, testo o numero…')} bind:value={q} onkeydown={onkey} autocomplete="off" />
    {#if q}<button class="clear" aria-label={t('Cancella ricerca')} onclick={(e) => { q = ''; e.currentTarget.previousElementSibling.focus(); }}><Icon name="x" /></button>{/if}
  </div>
  {#if onpick}<p class="mode">{t("Stai modificando: un clic su un canto lo apre nell'editor.")}</p>{/if}
  {#if results?.length && !big}<p class="keyhint"><kbd>↓</kbd> <kbd>↑</kbd> {t('scegli')} · <kbd>{t('Invio')}</kbd> {onpreview ? t('anteprima') : t('mostra')} · <kbd>Esc</kbd> {t('esci')}</p>{/if}
  <div class="books scrolls flush">
    {#each groups as g (g.name)}
      <div class="group" style:--bk={bookColor(g.name, g.color)}>
        <button class="head" aria-expanded={g.expanded} onclick={() => toggle(g.name)}>
          <svg aria-hidden="true" viewBox="0 0 24 24" class:turned={g.expanded}><path d="M9 18l6-6-6-6" /></svg>
          <span class="name">{g.name}</span>
          <span class="count">{g.songs && results ? g.songs.length : g.count}</span>
        </button>
        {#if g.expanded}
          {@const w = numWidth(g.songs)}
          <ul style:--numw="{w}ch">
            {#if g.songs}
              {#each g.songs as s (s.id)}
                <li>
                  <button class="song" class:cur={s.id === current} class:hi={results && hits[hi] === s} onclick={() => show(s.id)} ondblclick={() => !onpick && onpreview && onlive?.(s.id)}>{#if w}<span class="num">{s.number || ''}</span>{/if}<span>{s.title}</span></button>
                </li>
              {/each}
            {:else}
              <li class="empty">{t('Caricamento…')}</li>
            {/if}
          </ul>
        {/if}
      </div>
    {:else}
      <p class="empty">{t(results ? 'Nessun canto trovato' : loaded ? 'Nessun canto. Importali da Impostazioni → Importa.' : 'Caricamento…')}</p>
    {/each}
    {#if onedit && !results}
      <div class="group trash">
        <button class="head" aria-expanded={showDeleted} onclick={toggleDeleted}>
          <svg aria-hidden="true" viewBox="0 0 24 24" class:turned={showDeleted}><path d="M9 18l6-6-6-6" /></svg>
          <span class="name">{t('Canti eliminati')}</span>
        </button>
        {#if showDeleted}
          {@const w = numWidth(deleted)}
          <ul style:--numw="{w}ch">
            {#each deleted ?? [] as s (s.id)}
              <li><button class="song" class:cur={s.id === current} onclick={() => onedit(s.id)}>{#if w}<span class="num">{s.number || ''}</span>{/if}<span>{s.title}<small>{` · ${s.book}`}</small></span></button></li>
            {:else}
              <li class="empty">{t(deleted ? 'Nessun canto eliminato' : 'Caricamento…')}</li>
            {/each}
          </ul>
        {/if}
      </div>
    {/if}
  </div>
</div>

<style>
  .panel { display: flex; flex-direction: column; gap: 12px; min-height: 0; height: 100%; }
  li { display: flex; align-items: center; gap: 4px; }
  .trash .name, .trash small { color: var(--muted); }
  .mode { margin: 0; padding: 8px 12px; border-radius: 8px; background: var(--accent-soft); color: var(--accent-ink); font-weight: 600; font-size: 0.9rem; }
  .song.cur { background: var(--accent-soft); }
  .song.hi { box-shadow: inset 0 0 0 2px var(--accent); }
  .keyhint { margin: -4px 0 0; font-size: 0.8rem; color: var(--muted); }
  kbd { font: inherit; font-weight: 700; font-size: 0.75rem; padding: 0 5px; border: 1px solid var(--control-border); border-bottom-width: 2px; border-radius: 5px; color: var(--text); }
  /* Same caption as the Bible panel's, so both search boxes sit at the same height. */
  label { font-size: 0.75rem; font-weight: 700; letter-spacing: 0.04em; text-transform: uppercase; color: var(--muted); }
  .books { display: flex; flex-direction: column; gap: 8px; overflow-y: auto; min-height: 0; flex: 1; }
  /* A songbook is a coloured tab, a song a plain row: they must not be mistaken for each other. */
  .head { width: 100%; display: flex; align-items: center; gap: 10px; min-height: 36px; padding: 0 12px; text-align: left; font-weight: 700; font-size: 0.9rem; letter-spacing: 0.03em; text-transform: uppercase; background: color-mix(in srgb, var(--bk, var(--accent)) 14%, var(--panel)); border: 0; border-left: 5px solid var(--bk, var(--accent)); border-radius: 8px; }
  .head:hover { background: color-mix(in srgb, var(--bk, var(--accent)) 24%, var(--panel)); }
  .head > svg { color: var(--bk, var(--accent)); }
  .trash .head { --bk: var(--muted); }
  .name { flex: 1; }
  .count { font-size: 0.75rem; font-weight: 700; letter-spacing: 0; padding: 1px 8px; border-radius: 999px; background: var(--bk, var(--muted)); color: #fff; }
  .head svg { width: 20px; height: 20px; flex: none; fill: none; stroke: currentColor; stroke-width: 2.5; stroke-linecap: round; stroke-linejoin: round; transition: transform 0.15s; }
  svg.turned { transform: rotate(90deg); }
  ul { list-style: none; margin: 4px 0 0; padding: 0 0 0 4px; display: flex; flex-direction: column; gap: 0; border-left: 2px solid var(--bk, var(--border)); margin-left: 8px; }
  .song { flex: 1; min-width: 0; width: 100%; display: flex; align-items: baseline; gap: 10px; padding: 5px 8px 5px 12px; border: 0; background: transparent; text-align: left; border-radius: 8px; font-size: 1.02rem; overflow-wrap: anywhere; }
  .song:hover { background: var(--accent-soft); }
  .num { flex: none; min-width: var(--numw, 3ch); font-size: 0.9em; text-align: right; font-variant-numeric: tabular-nums; font-weight: 600; color: var(--muted); }
  .empty { color: var(--muted); padding: 10px 12px; margin: 0; }
  .big .head { min-height: 56px; font-size: 1rem; }
  .big .song { min-height: 52px; padding: 10px 8px 10px 12px; font-size: 1.1rem; font-weight: 500; }
</style>
