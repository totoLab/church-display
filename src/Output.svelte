<script>
  import { live, liveKey } from './live.svelte.js';
  import Screen from './Screen.svelte';

  // Component CSS is bundled for every view, so a global `body` rule would leak into the operator and phone.
  $effect(() => {
    const b = document.body;
    b.style.cssText = 'margin:0;background:#000;cursor:none;overflow:hidden';
    return () => (b.style.cssText = '');
  });

  let slide = $derived(live.slides[live.index]);
</script>

<!-- If the projector window gets the focus (a stray click, a presenter clicker), the live keys still work. -->
<svelte:window onkeydown={liveKey} />

<main>
  <Screen theme={live.theme} text={slide?.text ?? ''} reference={slide?.reference ?? ''} blank={live.blank} logo={live.logo} animate />
</main>

<style>
  main { width: 100vw; height: 100vh; }
</style>
