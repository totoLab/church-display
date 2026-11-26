<script>
  import { untrack } from 'svelte';
  import { live, send, api } from './live.svelte.js';

  // `big`: phone sizing. `onshown`: called after a song is sent live (the phone jumps back to "In onda").
  // `onedit(id, book, newBook)`: PC only; opens the editor from the deleted-songs list ('' = new song).
  // While the editor is open, `onpick` replaces "show live" (clicking a song opens it in the editor) and
  // `current` is the song being edited.
  let { big = false, onshown = () => {}, onedit = null, onpick = null, current = '' } = $props();
  let q = $state('');
  let books = $state([]); // [{ name, count }]
  let results = $state(null); // search hits, or null while not searching
  let cache = $state({}); // book → songs, loaded when a songbook is first opened
  let open = $state({}); // browse mode: book → expanded
  let closed = $state({}); // search mode: book → collapsed by the user (groups start expanded)
  let seq = 0;
  let deleted = $state(null); // songs whose last change is a deletion, loaded when that group is opened
  let showDeleted = $state(false);
  let version = $state(0); // bumped when the library changes, re-runs the search

  const loadBooks = () => api('/api/songbooks').then((b) => (books = b));
  loadBooks();

  // Someone saved, deleted or restored a song (here or on another client): reload what is on screen.
  let seen = live.library;
  $effect(() => {
    const v = live.library;
    untrack(() => {
      if (v === seen) return;
      seen = v;
      loadBooks();
      cache = {};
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
          .map((b) => ({ name: b.name, songs: results.filter((s) => s.book === b.name), expanded: !closed[b.name] }))
          .filter((g) => g.songs.length)
      : books.map((b) => ({ name: b.name, count: b.count, songs: cache[b.name] ?? null, expanded: !!open[b.name] })),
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
    send({ cmd: 'show_song', id });
    onshown();
  }
  // Number column as wide as the longest number in the list, so numbers line up without wasted space.
  const numWidth = (list) => String(Math.max(0, ...(list ?? []).map((s) => s.number || 0)) || '').length;
</script>

<div class="panel" class:big>
  <label for="song-q">Cerca canto (titolo, testo o numero)</label>
  {#if onpick}<p class="mode">Stai modificando: un clic su un canto lo apre nell'editor.</p>{/if}
  <div class="search">
    <svg aria-hidden="true" viewBox="0 0 24 24"><circle cx="11" cy="11" r="7" /><path d="M20 20l-4-4" /></svg>
    <input id="song-q" data-search placeholder="Cerca per titolo, testo o numero…" bind:value={q} autocomplete="off" />
  </div>
  <div class="books scrolls">
    {#each groups as g (g.name)}
      <div class="group">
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
                  <button class="song" class:cur={s.id === current} onclick={() => show(s.id)}>{#if w}<span class="num">{s.number || ''}</span>{/if}<span>{s.title}</span></button>
                </li>
              {/each}
            {:else}
              <li class="empty">Caricamento…</li>
            {/if}
          </ul>
        {/if}
      </div>
    {:else}
      <p class="empty">{results ? 'Nessun canto trovato' : 'Caricamento…'}</p>
    {/each}
    {#if onedit && !results}
      <div class="group trash">
        <button class="head" aria-expanded={showDeleted} onclick={toggleDeleted}>
          <svg aria-hidden="true" viewBox="0 0 24 24" class:turned={showDeleted}><path d="M9 18l6-6-6-6" /></svg>
          <span class="name">Canti eliminati</span>
        </button>
        {#if showDeleted}
          {@const w = numWidth(deleted)}
          <ul style:--numw="{w}ch">
            {#each deleted ?? [] as s (s.id)}
              <li><button class="song" class:cur={s.id === current} onclick={() => onedit(s.id)}>{#if w}<span class="num">{s.number || ''}</span>{/if}<span>{s.title}<small>{` · ${s.book}`}</small></span></button></li>
            {:else}
              <li class="empty">{deleted ? 'Nessun canto eliminato' : 'Caricamento…'}</li>
            {/each}
          </ul>
        {/if}
      </div>
    {/if}
  </div>
</div>

<style>
  .panel { display: flex; flex-direction: column; gap: 12px; min-height: 0; height: 100%; }
  label { font-size: 0.8rem; font-weight: 600; color: var(--muted); }
  li { display: flex; align-items: center; gap: 4px; }
  .trash .name, .trash small { color: var(--muted); }
  .mode { margin: 0; padding: 8px 12px; border-radius: 8px; background: var(--accent-soft); color: var(--accent-ink); font-weight: 600; font-size: 0.9rem; }
  .song.cur { background: var(--accent-soft); box-shadow: inset 3px 0 0 var(--accent); }
  input { font-size: 1.1rem; font-weight: 500; }
  .search { position: relative; flex: none; }
  .search input { padding-left: 46px; }
  .search svg { position: absolute; left: 14px; top: 50%; transform: translateY(-50%); width: 22px; height: 22px; color: var(--muted); pointer-events: none; }
  .books { display: flex; flex-direction: column; gap: 8px; overflow-y: auto; min-height: 0; flex: 1; }
  .head { width: 100%; display: flex; align-items: center; gap: 10px; min-height: 48px; padding: 0 12px; text-align: left; font-weight: 600; font-size: 1.05rem; }
  .name { flex: 1; }
  .count { font-size: 0.85rem; font-weight: 500; color: var(--muted); }
  svg { width: 20px; height: 20px; flex: none; fill: none; stroke: currentColor; stroke-width: 2.5; stroke-linecap: round; stroke-linejoin: round; transition: transform 0.15s; }
  svg.turned { transform: rotate(90deg); }
  ul { list-style: none; margin: 4px 0 0; padding: 0 0 0 4px; display: flex; flex-direction: column; gap: 2px; border-left: 2px solid var(--border); margin-left: 8px; }
  .song { flex: 1; min-width: 0; width: 100%; display: flex; align-items: baseline; gap: 10px; padding: 10px 6px; border: 0; background: transparent; text-align: left; border-radius: 8px; font-size: 1.02rem; }
  .song:hover { background: var(--accent-soft); }
  .num { flex: none; min-width: var(--numw, 3ch); font-size: 0.9em; text-align: left; font-variant-numeric: tabular-nums; font-weight: 600; color: var(--muted); }
  .empty { color: var(--muted); padding: 10px 12px; margin: 0; }
  .big .head { min-height: 56px; }
  .big .song { min-height: 52px; font-size: 1.1rem; font-weight: 500; }
</style>
