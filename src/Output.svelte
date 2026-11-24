<script>
  import { live } from './live.svelte.js';
  let text = $derived(live.blank ? '' : (live.slides[live.index] ?? ''));
</script>

<main>{text}</main>

<style>
  :global(body) { margin: 0; background: #000; cursor: none; overflow: hidden; }
  main {
    height: 100vh; display: flex; align-items: center; justify-content: center;
    padding: 4vh 6vw; box-sizing: border-box; white-space: pre-line; text-align: center;
    color: #fff; font: 600 5.5vh/1.3 system-ui, sans-serif;
  }
</style>
