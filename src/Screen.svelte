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
  // Same defaults as the core's Theme::default(); older saved themes lack the newer fields, so missing ones fall back here.
  const DEFAULT = {
    font: 'sans', size: 100, color: '#ffffff', weight: 'bold', italic: false, uppercase: false, outline: 0, outline_color: '#000000',
    shadow: true, shadow_color: '#000000', shadow_opacity: 75, shadow_blur: 15, shadow_distance: 4,
    align: 'center', valign: 'middle', line_height: 100, letter_spacing: 0, band: false, band_color: '#000000', band_opacity: 50,
    bg_color: '#000000', bg_image: '', blur: 0, brightness: 100, tint: '#000000', tint_strength: 0, logo: '',
    ref_show: true, ref_position: 'bottom', ref_align: 'center', ref_size: 100,
  };
  const t = $derived({ ...DEFAULT, ...(theme ?? {}) });

  const WEIGHTS = { light: 300, normal: 400, bold: 650 };
  const rgba = (hex, pct) => {
    const n = parseInt(hex.slice(1), 16);
    return `rgba(${n >> 16}, ${(n >> 8) & 255}, ${n & 255}, ${pct / 100})`;
  };
  // Text look shared by the lyrics, the reference and the text logo. Units are em, so effects scale with the auto-fit size.
  let look = $derived({ color: t.color, 'font-family': FONTS[t.font] ?? FONTS.sans, 'font-style': t.italic ? 'italic' : 'normal' });
  let shadow = $derived(t.shadow ? `0 ${t.shadow_distance / 100}em ${t.shadow_blur / 100}em ${rgba(t.shadow_color, t.shadow_opacity)}` : 'none');
  // With an outline the text is drawn twice (see `layers`): a back copy with the stroke and the shadow, and the plain
  // letters on top, so the stroke only shows outside the letters (hence twice the width). Not paint-order: WebKitGTK
  // (the Linux webview) drops text-shadow on any element with paint-order set, so the shadow vanished there.
  let backCss = $derived(`-webkit-text-stroke: ${(t.outline * 2) / 100}em ${t.outline_color}; text-shadow: ${shadow}`);
  let frontCss = $derived(`text-shadow: ${t.outline ? 'none' : shadow}`);
  const css = (o) => Object.entries(o).map(([k, v]) => `${k}: ${v}`).join('; ');
  let lookCss = $derived(css(look));
  let textCss = $derived(
    css({
      'font-weight': WEIGHTS[t.weight] ?? 650,
      'text-transform': t.uppercase ? 'uppercase' : 'none',
      'line-height': (1.3 * t.line_height) / 100,
      'letter-spacing': `${t.letter_spacing / 100}em`,
      'text-align': t.align,
      ...(t.band ? { background: rgba(t.band_color, t.band_opacity), padding: '0.25em 0.6em', 'border-radius': '0.2em' } : {}),
    }),
  );
  const ALIGN = { left: 'flex-start', center: 'center', right: 'flex-end' };
  const VALIGN = { top: 'flex-start', middle: 'center', bottom: 'flex-end' };

  // Start from a size that suits the length, then shrink until it fits (a long verse is never split, it shrinks).
  let base = $derived((text.length > 260 ? 6.5 : text.length > 160 ? 8 : 10) * (t.size / 100));
  let box = $state();
  $effect(() => {
    const el = box;
    if (!el) return;
    void text, base, inset, textCss, lookCss, frontCss, backCss; // re-fit whenever these change
    // Measure the text block itself, not scrollHeight: with the text at the bottom it overflows upwards,
    // and scrollHeight never counts overflow on that side.
    const over = () => el.firstElementChild.offsetHeight > el.clientHeight + 1;
    let k = 1;
    el.style.fontSize = `${base}cqh`;
    while (over() && k > 0.25) {
      k *= 0.92;
      el.style.fontSize = `${base * k}cqh`;
    }
    fit = over() ? 0 : base * k; // 0: doesn't fit even at the smallest size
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

{#snippet layers(content)}
  {#if t.outline}<span class="layer" aria-hidden="true" style={backCss}>{content}</span>{/if}
  <span class="layer" style={frontCss}>{content}</span>
{/snippet}

<div class="screen" style:background={blank ? '#000' : t.bg_color}>
  {#if !blank}
    {#if bg}<img class="bg" src={bg} alt="" style:filter={filter} style:transform={t.blur ? 'scale(1.06)' : ''} />{/if}
    {#if t.tint_strength}<div class="tint" style:background={t.tint} style:opacity={t.tint_strength / 100}></div>{/if}
    {#if logo}
      {#if t.logo}
        <img class="logo" src={assetUrl(t.logo)} alt="Logo" />
      {:else}
        <div class="fit" style={lookCss}><div class="text" style={textCss}>{@render layers('ChurchDisplay')}</div></div>
      {/if}
    {:else if text}
      <div class="fit" bind:this={box} style={lookCss} style:inset style:align-items={ALIGN[t.align]} style:justify-content={VALIGN[t.valign]}>
        <div class="text" style={textCss}>{@render layers(text)}</div>
      </div>
      {#if showRef}
        <div class="ref" class:top={refTop} style:font-size="{refSize}cqh" style:text-align={t.ref_align ?? 'center'} style={lookCss}>{@render layers(reference)}</div>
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
  .text { white-space: pre-line; overflow-wrap: anywhere; max-width: 100%; }
  /* Stack the outline copy and the letters in one grid cell, so both lay out identically. */
  .text, .ref { display: grid; }
  .layer { grid-area: 1 / 1; min-width: 0; }
  .ref .layer { overflow: hidden; text-overflow: ellipsis; }
  .ref { position: absolute; left: 6cqw; right: 6cqw; bottom: 3.5cqh; line-height: 1.3; font-weight: 500; opacity: 0.85; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .ref.top { top: 3.5cqh; bottom: auto; }
</style>
