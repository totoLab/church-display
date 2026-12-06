<script>
  import { live, liveKey, livePdf } from './live.svelte.js';
  import { resetView } from './pdfmath.js';
  import Screen from './Screen.svelte';

  // Component CSS is bundled for every view, so a global `body` rule would leak into the operator and phone.
  $effect(() => {
    const b = document.body;
    b.style.cssText = 'margin:0;background:#000;cursor:none;overflow:hidden';
    return () => (b.style.cssText = '');
  });

  let slide = $derived(live.slides[live.index]);
  let pdf = $derived(livePdf());

  // PDF: draw the next page ahead of time, framed as it will open (a new page starts from the whole fit).
  $effect(() => {
    const p = pdf;
    if (!p || p.page >= live.slides.length) return;
    const t = setTimeout(() => import('./pdf.js').then(({ prerender }) => prerender(p.hash, p.page + 1, { fit: p.fit, trim: p.trim, ...resetView(p.fit) }, p.crops?.[p.page], innerWidth, innerHeight)), 300);
    return () => clearTimeout(t);
  });
</script>

<!-- If the projector window gets the focus (a stray click, a presenter clicker), the live keys still work. -->
<svelte:window onkeydown={liveKey} />

<main>
  <Screen theme={live.theme} text={slide?.text ?? ''} reference={slide?.reference ?? ''} blank={live.blank} logo={live.logo} logoArt={live.logos.find((l) => l.id === live.active_logo)} logoBg={live.logo_bg} {pdf} video={live.video} report animate />
</main>

<style>
  main { width: 100vw; height: 100vh; }
</style>
