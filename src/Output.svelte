<script>
  import { live } from './live.svelte.js';
  import Screen from './Screen.svelte';

  // Component CSS is bundled for every view, so a global `body` rule would leak into the operator and phone.
  $effect(() => {
    const b = document.body;
    b.style.cssText = 'margin:0;background:#000;cursor:none;overflow:hidden';
    return () => (b.style.cssText = '');
  });

  let slide = $derived(live.slides[live.index]);
</script>

<main>
  <Screen theme={live.theme} text={slide?.text ?? ''} reference={slide?.reference ?? ''} blank={live.blank} logo={live.logo} />
</main>

<style>
  main { width: 100vw; height: 100vh; }
</style>
