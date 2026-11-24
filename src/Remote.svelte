<script>
  import { live, send } from './live.svelte.js';
</script>

<main>
  <header>{live.connected ? live.title || '—' : '…'}</header>
  <pre>{live.blank ? '(blank)' : (live.slides[live.index] ?? '')}</pre>
  <div class="row">
    <button onclick={() => send({ cmd: 'prev' })}>◀</button>
    <button onclick={() => send({ cmd: 'next' })}>▶</button>
  </div>
  <button class:on={live.blank} onclick={() => send({ cmd: 'blank' })}>BLANK</button>
</main>

<style>
  :global(body) { margin: 0; font-family: system-ui, sans-serif; background: #111; color: #eee; }
  main { display: flex; flex-direction: column; gap: 12px; padding: 16px; height: 100dvh; box-sizing: border-box; }
  header { font-weight: 600; }
  pre { flex: 1; white-space: pre-wrap; font: inherit; background: #222; padding: 12px; border-radius: 8px; overflow: auto; margin: 0; }
  .row { display: flex; gap: 12px; }
  button { flex: 1; font-size: 2rem; padding: 20px; border: 0; border-radius: 12px; background: #333; color: #fff; touch-action: manipulation; }
  .on { background: #b33; }
</style>
