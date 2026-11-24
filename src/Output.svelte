<script>
  import { live } from './live.svelte.js';

  // Component CSS is bundled for every view, so a global `body` rule would leak into the operator and phone.
  $effect(() => {
    const b = document.body;
    b.style.cssText = 'margin:0;background:#000;cursor:none;overflow:hidden';
    return () => (b.style.cssText = '');
  });

  let slide = $derived(live.slides[live.index]);
  // ponytail: text placeholder until the logo image setting exists (plan: Settings/themes).
  let text = $derived(live.blank ? '' : live.logo ? 'ChurchDisplay' : (slide?.text ?? ''));
  let ref = $derived(live.blank || live.logo ? '' : (slide?.reference ?? ''));
  // ponytail: font steps by length; real auto-fit comes with themes.
  let size = $derived(text.length > 260 ? 3.6 : text.length > 160 ? 4.4 : 5.5);
</script>

<main style="font-size: {size}vh">
  <div class="text">{text}</div>
  {#if ref}<div class="ref">{ref}</div>{/if}
</main>

<style>
  main {
    height: 100vh; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 3vh;
    padding: 4vh 6vw; box-sizing: border-box; text-align: center; color: #fff; font-family: Inter, system-ui, sans-serif;
  }
  .text { white-space: pre-line; font-weight: 600; line-height: 1.3; text-shadow: 0 2px 8px rgba(0, 0, 0, 0.6); }
  .ref { font-size: 0.5em; font-weight: 500; color: #d1d5db; }
</style>
