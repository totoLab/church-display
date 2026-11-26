<script>
  import { untrack } from 'svelte';
  import { live, send, api } from './live.svelte.js';

  // `big`: phone sizing. `onshown`: called after a song is sent live (the phone jumps back to "In onda").
  // `onedit(id, book, newBook)`: PC only; shows the edit buttons and opens the editor ('' = new song).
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
</script>

<div class="panel" class:big>
  <div class="top">
    <label for="song-q">Cerca canto (titolo, testo o numero)</label>
    {#if onedit}<button class="new" onclick={() => onedit('', '')}>+ Nuovo canto</button>{/if}
  </div>
  {#if onpick}<p class="mode">Stai modificando: un clic su un canto lo apre nell'editor.</p>{/if}
  <input id="song-q" data-search placeholder="Cerca per titolo, testo o numero…" bind:value={q} autocomplete="off" />
  <div class="books">
    {#each groups as g (g.name)}
      <div class="group">
        <div class="headrow">
          <button class="head" aria-expanded={g.expanded} onclick={() => toggle(g.name)}>
            <svg aria-hidden="true" viewBox="0 0 24 24" class:turned={g.expanded}><path d="M9 18l6-6-6-6" /></svg>
            <span class="name">{g.name}</span>
            <span class="count">{g.songs && results ? g.songs.length : g.count}</span>
          </button>
          {#if onedit}<button class="add" aria-label="Nuovo canto in «{g.name}»" title="Nuovo canto in questa raccolta" onclick={() => onedit('', g.name)}>+</button>{/if}
        </div>
        {#if g.expanded}
          <ul>
            {#if g.songs}
              {#each g.songs as s (s.id)}
                <li>
                  <button class="song" class:cur={s.id === current} onclick={() => show(s.id)}><span class="num">{s.number || ''}</span><span>{s.title}</span></button>
                  {#if onedit}<button class="edit" aria-label="Modifica «{s.title}»" title="Modifica" onclick={() => onedit(s.id)}>✎</button>{/if}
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
      <button class="newbook" onclick={() => onedit('', '', true)}>+ Nuova raccolta</button>
      <div class="group trash">
        <button class="head" aria-expanded={showDeleted} onclick={toggleDeleted}>
          <svg aria-hidden="true" viewBox="0 0 24 24" class:turned={showDeleted}><path d="M9 18l6-6-6-6" /></svg>
          <span class="name">Canti eliminati</span>
        </button>
        {#if showDeleted}
          <ul>
            {#each deleted ?? [] as s (s.id)}
              <li><button class="song" class:cur={s.id === current} onclick={() => onedit(s.id)}><span class="num">{s.number || ''}</span><span>{s.title}<small>{` · ${s.book}`}</small></span></button></li>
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
  .top { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  .new { flex: none; white-space: nowrap; min-height: 36px; padding: 0 12px; font-weight: 600; color: var(--accent-ink); border-color: var(--accent); }
  li { display: flex; align-items: center; gap: 4px; }
  .edit { flex: none; width: 36px; height: 36px; padding: 0; border: 0; background: transparent; color: var(--muted); font-size: 1.1rem; opacity: 0; }
  li:hover .edit, .edit:focus-visible { opacity: 1; }
  .edit:hover { color: var(--accent-ink); background: var(--accent-soft); }
  .trash .name, .trash small { color: var(--muted); }
  .mode { margin: 0; padding: 8px 12px; border-radius: 8px; background: var(--accent-soft); color: var(--accent-ink); font-weight: 600; font-size: 0.9rem; }
  .headrow { display: flex; gap: 6px; }
  .headrow .head { flex: 1; min-width: 0; }
  .add { flex: none; width: 48px; font-size: 1.3rem; font-weight: 600; color: var(--accent-ink); }
  .newbook { min-height: 44px; font-weight: 600; color: var(--accent-ink); border-style: dashed; }
  .song.cur { background: var(--accent-soft); box-shadow: inset 3px 0 0 var(--accent); }
  input { font-size: 1.1rem; font-weight: 500; }
  .books { display: flex; flex-direction: column; gap: 8px; overflow-y: auto; min-height: 0; flex: 1; }
  .head { width: 100%; display: flex; align-items: center; gap: 10px; min-height: 48px; padding: 0 12px; text-align: left; font-weight: 600; font-size: 1.05rem; }
  .name { flex: 1; }
  .count { font-size: 0.85rem; font-weight: 500; color: var(--muted); }
  svg { width: 20px; height: 20px; flex: none; fill: none; stroke: currentColor; stroke-width: 2.5; stroke-linecap: round; stroke-linejoin: round; transition: transform 0.15s; }
  svg.turned { transform: rotate(90deg); }
  ul { list-style: none; margin: 4px 0 0; padding: 0 0 0 12px; display: flex; flex-direction: column; gap: 2px; border-left: 3px solid var(--border); margin-left: 18px; }
  .song { flex: 1; min-width: 0; width: 100%; display: flex; align-items: baseline; gap: 12px; padding: 10px 12px; border: 0; background: transparent; text-align: left; border-radius: 8px; font-size: 1.02rem; }
  .song:hover { background: var(--accent-soft); }
  .num { flex: none; min-width: 3ch; text-align: right; font-variant-numeric: tabular-nums; font-weight: 600; color: var(--muted); }
  .empty { color: var(--muted); padding: 10px 12px; margin: 0; }
  .big .head { min-height: 56px; }
  .big .song { min-height: 52px; font-size: 1.1rem; font-weight: 500; }
</style>
