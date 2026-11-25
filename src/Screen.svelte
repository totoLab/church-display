<script>
  import { assetUrl } from './live.svelte.js';

  // What the projector shows, drawn with a theme. Used full-size by the projector and scaled down by every preview:
  // all sizes are in container units (cqh), so a preview is an exact miniature of the real screen.
  // The parent gives the box its size (the projector: the viewport; previews: a 16:9 box).
  let { theme = null, text = '', reference = '', blank = false, logo = false } = $props();

  const FONTS = {
    sans: '"Inter Variable", Inter, system-ui, "Segoe UI", Arial, sans-serif',
    serif: 'Georgia, Cambria, "Times New Roman", serif',
    condensed: '"Arial Narrow", "Roboto Condensed", "Liberation Sans Narrow", "Nimbus Sans Narrow", sans-serif',
  };
  const t = $derived(theme ?? { font: 'sans', size: 100, color: '#ffffff', shadow: true, bg_color: '#000000', bg_image: '', blur: 0, brightness: 100, tint: '#000000', tint_strength: 0, logo: '' });

  // Start from a size that suits the length, then shrink until it fits (a long verse is never split, it shrinks).
  let base = $derived((text.length > 260 ? 6.5 : text.length > 160 ? 8 : 10) * (t.size / 100));
  let box = $state();
  $effect(() => {
    const el = box;
    if (!el) return;
    void text, reference, base; // re-fit whenever these change
    let k = 1;
    el.style.fontSize = `${base}cqh`;
    while (el.scrollHeight > el.clientHeight + 1 && k > 0.25) {
      k *= 0.92;
      el.style.fontSize = `${base * k}cqh`;
    }
  });

  let bg = $derived(assetUrl(t.bg_image));
  // Blur is set for a 1080-line screen and scales with the box.
  let filter = $derived(`blur(${(t.blur / 10.8).toFixed(2)}cqh) brightness(${t.brightness}%)`);
</script>

<div class="screen" style:background={blank ? '#000' : t.bg_color}>
  {#if !blank}
    {#if bg}<img class="bg" src={bg} alt="" style:filter={filter} style:transform={t.blur ? 'scale(1.06)' : ''} />{/if}
    {#if t.tint_strength}<div class="tint" style:background={t.tint} style:opacity={t.tint_strength / 100}></div>{/if}
    {#if logo}
      {#if t.logo}
        <img class="logo" src={assetUrl(t.logo)} alt="Logo" />
      {:else}
        <div class="fit" style:color={t.color} style:font-family={FONTS[t.font]} class:shadow={t.shadow}><div class="text">ChurchDisplay</div></div>
      {/if}
    {:else if text}
      <div class="fit" bind:this={box} style:color={t.color} style:font-family={FONTS[t.font]} class:shadow={t.shadow}>
        <div class="text">{text}</div>
        {#if reference}<div class="ref">{reference}</div>{/if}
      </div>
    {/if}
  {/if}
</div>

<style>
  .screen { position: relative; width: 100%; height: 100%; overflow: hidden; container-type: size; }
  .bg { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
  .tint { position: absolute; inset: 0; }
  .logo { position: absolute; inset: 15%; width: 70%; height: 70%; object-fit: contain; }
  .fit {
    position: absolute; inset: 6cqh 6cqw; display: flex; flex-direction: column; align-items: center; justify-content: center;
    gap: 0.35em; text-align: center; overflow: hidden; font-size: 10cqh;
  }
  .text { white-space: pre-line; font-weight: 600; line-height: 1.3; overflow-wrap: anywhere; }
  .ref { font-size: 0.5em; font-weight: 500; opacity: 0.85; }
  .shadow { text-shadow: 0 0.04em 0.15em rgba(0, 0, 0, 0.75); }
</style>
