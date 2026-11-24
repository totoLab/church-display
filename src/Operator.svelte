<script>
  import { live, send, api } from './live.svelte.js';

  let songs = $state([]);
  let q = $state('');
  let remoteUrl = $state('');
  api('/api/songs').then((s) => (songs = s));
  api('/api/info').then((i) => (remoteUrl = `http://${i.ip}:${location.port || i.port}/#/remote`));

  // ponytail: substring filter on titles; FTS5 accent-insensitive search lands in M1.
  const fold = (s) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
  let hits = $derived(songs.filter((s) => fold(s.title).includes(fold(q))).slice(0, 200));

  function onkey(e) {
    if (e.target.tagName === 'INPUT') return;
    if (['ArrowDown', 'ArrowRight', 'PageDown', ' '].includes(e.key)) send({ cmd: 'next' });
    else if (['ArrowUp', 'ArrowLeft', 'PageUp'].includes(e.key)) send({ cmd: 'prev' });
    else if (e.key === 'b') send({ cmd: 'blank' });
    else return;
    e.preventDefault();
  }
</script>

<svelte:window onkeydown={onkey} />

<main>
  <section>
    <input placeholder="Cerca canto…" bind:value={q} />
    <ul>
      {#each hits as s (s.id)}
        <li><button onclick={() => send({ cmd: 'show_song', id: s.id })}>{s.title}</button></li>
      {/each}
    </ul>
  </section>
  <section>
    <h2>{live.title}</h2>
    {#each live.slides as text, i}
      <button class="slide" class:live={i === live.index} onclick={() => send({ cmd: 'goto', index: i })}>{text}</button>
    {/each}
  </section>
  <section>
    <div class="preview">{live.blank ? '' : (live.slides[live.index] ?? '')}</div>
    <button class="big" class:on={live.blank} onclick={() => send({ cmd: 'blank' })}>BLANK</button>
    <p>Telefono: <code>{remoteUrl}</code></p>
    <p>{live.connected ? '● connesso' : '○ non connesso'}</p>
  </section>
</main>

<style>
  :global(body) { margin: 0; font-family: system-ui, sans-serif; }
  main { display: grid; grid-template-columns: 1fr 1.4fr 1fr; height: 100vh; }
  section { overflow: auto; padding: 12px; border-right: 1px solid #ddd; display: flex; flex-direction: column; gap: 8px; }
  input { font-size: 1.1rem; padding: 8px; }
  ul { list-style: none; margin: 0; padding: 0; }
  li button { width: 100%; text-align: left; padding: 6px; border: 0; background: none; cursor: pointer; }
  li button:hover { background: #eef; }
  h2 { margin: 0; font-size: 1.1rem; }
  .slide { white-space: pre-line; text-align: left; padding: 8px; border: 2px solid #ddd; border-radius: 6px; background: #fff; cursor: pointer; }
  .slide.live { border-color: #c22; background: #fff4f4; }
  .preview { aspect-ratio: 16/9; background: #000; color: #fff; white-space: pre-line; display: flex; align-items: center; justify-content: center; text-align: center; font-size: 0.8rem; padding: 8px; }
  .big { font-size: 1.4rem; padding: 14px; }
  .on { background: #c22; color: #fff; }
</style>
