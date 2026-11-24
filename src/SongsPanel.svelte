<script>
  import { send, api } from './live.svelte.js';

  // `big`: phone sizing. `onshown`: called after a song is sent live (the phone jumps back to "In onda").
  let { big = false, onshown = () => {} } = $props();
  let q = $state('');
  let books = $state([]); // [{ name, count }]
  let results = $state(null); // search hits, or null while not searching
  let cache = $state({}); // book → songs, loaded when a songbook is first opened
  let open = $state({}); // browse mode: book → expanded
  let closed = $state({}); // search mode: book → collapsed by the user (groups start expanded)
  let seq = 0;

  api('/api/songbooks').then((b) => (books = b));

  // Debounced server-side search (title + lyrics, accent-insensitive).
  $effect(() => {
    const query = q.trim();
    const mine = ++seq;
    closed = {};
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

  function show(id) {
    send({ cmd: 'show_song', id });
    onshown();
  }
</script>

<div class="panel" class:big>
  <label for="song-q">Cerca canto (titolo, testo o numero)</label>
  <input id="song-q" data-search placeholder="Cerca per titolo, testo o numero…" bind:value={q} autocomplete="off" />
  <div class="books">
    {#each groups as g (g.name)}
      <div class="group">
        <button class="head" aria-expanded={g.expanded} onclick={() => toggle(g.name)}>
          <svg aria-hidden="true" viewBox="0 0 24 24" class:turned={g.expanded}><path d="M9 18l6-6-6-6" /></svg>
          <span class="name">{g.name}</span>
          <span class="count">{g.songs && results ? g.songs.length : g.count}</span>
        </button>
        {#if g.expanded}
          <ul>
            {#if g.songs}
              {#each g.songs as s (s.id)}
                <li><button onclick={() => show(s.id)}><span class="num">{s.number || ''}</span><span>{s.title}</span></button></li>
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
  </div>
</div>

<style>
  .panel { display: flex; flex-direction: column; gap: 12px; min-height: 0; height: 100%; }
  label { font-size: 0.8rem; font-weight: 600; color: var(--muted); }
  input { font-size: 1.1rem; font-weight: 500; }
  .books { display: flex; flex-direction: column; gap: 8px; overflow-y: auto; min-height: 0; flex: 1; }
  .head { width: 100%; display: flex; align-items: center; gap: 10px; min-height: 48px; padding: 0 12px; text-align: left; font-weight: 600; font-size: 1.05rem; }
  .name { flex: 1; }
  .count { font-size: 0.85rem; font-weight: 500; color: var(--muted); }
  svg { width: 20px; height: 20px; flex: none; fill: none; stroke: currentColor; stroke-width: 2.5; stroke-linecap: round; stroke-linejoin: round; transition: transform 0.15s; }
  svg.turned { transform: rotate(90deg); }
  ul { list-style: none; margin: 4px 0 0; padding: 0 0 0 12px; display: flex; flex-direction: column; gap: 2px; border-left: 3px solid var(--border); margin-left: 18px; }
  li button { width: 100%; display: flex; align-items: baseline; gap: 12px; padding: 10px 12px; border: 0; background: transparent; text-align: left; border-radius: 8px; font-size: 1.02rem; }
  li button:hover { background: var(--accent-soft); }
  .num { flex: none; min-width: 3ch; text-align: right; font-variant-numeric: tabular-nums; font-weight: 600; color: var(--muted); }
  .empty { color: var(--muted); padding: 10px 12px; margin: 0; }
  .big .head { min-height: 56px; }
  .big li button { min-height: 52px; font-size: 1.1rem; font-weight: 500; }
</style>
