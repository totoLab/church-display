<script>
  import { assetUrl } from './live.svelte.js';

  // What the projector shows, drawn with a theme. Used full-size by the projector and scaled down by every preview:
  // all sizes are in container units (cqh), so a preview is an exact miniature of the real screen.
  // The parent gives the box its size (the projector: the viewport; previews: a 16:9 box).
  // `fit` reports the font size the text ended up at (cqh), so the editor can flag slides too long for the screen.
  let { theme = null, text = '', reference = '', blank = false, logo = false, fit = $bindable() } = $props();

  const FONTS = {
    sans: '"Inter Variable", Inter, system-ui, "Segoe UI", Arial, sans-serif',
    serif: 'Georgia, Cambria, "Times New Roman", serif',
    condensed: '"Arial Narrow", "Roboto Condensed", "Liberation Sans Narrow", "Nimbus Sans Narrow", sans-serif',
  };
  const t = $derived(theme ?? { font: 'sans', size: 100, color: '#ffffff', shadow: true, bg_color: '#000000', bg_image: '', blur: 0, brightness: 100, tint: '#000000', tint_strength: 0, logo: '', ref_show: true, ref_position: 'bottom', ref_align: 'center', ref_size: 100 });

  // Start from a size that suits the length, then shrink until it fits (a long verse is never split, it shrinks).
  let base = $derived((text.length > 260 ? 6.5 : text.length > 160 ? 8 : 10) * (t.size / 100));
  let box = $state();
  $effect(() => {
    const el = box;
    if (!el) return;
    void text, base, inset; // re-fit whenever these change
    let k = 1;
    el.style.fontSize = `${base}cqh`;
    while (el.scrollHeight > el.clientHeight + 1 && k > 0.25) {
      k *= 0.92;
      el.style.fontSize = `${base * k}cqh`;
    }
    fit = el.scrollHeight > el.clientHeight + 1 ? 0 : base * k; // 0: doesn't fit even at the smallest size
  });

  // The reference sits in a fixed strip at the top or bottom edge, so it never moves with the text.
  // The text box keeps that strip clear. Older themes lack the ref_* fields, hence the fallbacks.
  let refSize = $derived(4.5 * ((t.ref_size ?? 100) / 100)); // cqh
  let showRef = $derived(!!reference && t.ref_show !== false);
  let refTop = $derived(t.ref_position === 'top');
  let inset = $derived(showRef ? (refTop ? `${7 + refSize * 1.3}cqh 6cqw 6cqh` : `6cqh 6cqw ${7 + refSize * 1.3}cqh`) : '6cqh 6cqw');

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
      <div class="fit" bind:this={box} style:inset style:color={t.color} style:font-family={FONTS[t.font]} class:shadow={t.shadow}>
        <div class="text">{text}</div>
      </div>
      {#if showRef}
        <div class="ref" class:top={refTop} style:font-size="{refSize}cqh" style:text-align={t.ref_align ?? 'center'} style:color={t.color} style:font-family={FONTS[t.font]} class:shadow={t.shadow}>{reference}</div>
      {/if}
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
  .ref { position: absolute; left: 6cqw; right: 6cqw; bottom: 3.5cqh; line-height: 1.3; font-weight: 500; opacity: 0.85; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .ref.top { top: 3.5cqh; bottom: auto; }
  .shadow { text-shadow: 0 0.04em 0.15em rgba(0, 0, 0, 0.75); }
</style>
