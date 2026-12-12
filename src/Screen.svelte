<script module>
  // Same defaults as the core's Theme::default(); older saved themes lack the newer fields, so missing ones fall back here.
  export const DEFAULT = {
    font: 'sans', size: 100, color: '#ffffff', weight: 'bold', italic: false, uppercase: false, outline: 0, outline_color: '#000000',
    shadow: true, shadow_color: '#000000', shadow_opacity: 75, shadow_blur: 15, shadow_distance: 4,
    align: 'center', valign: 'middle', line_height: 100, letter_spacing: 0, band: false, band_color: '#000000', band_opacity: 50,
    bg_color: '#000000', bg_image: '', blur: 0, brightness: 100, tint: '#000000', tint_strength: 0,
    ref_show: true, ref_position: 'bottom', ref_align: 'center', ref_size: 100, transition: 'fade', transition_ms: 400,
  };
</script>

<script>
  import { assetUrl } from './live.svelte.js';
  import PdfPage from './PdfPage.svelte';
  import VideoLayer from './VideoLayer.svelte';
  import { cubicOut } from 'svelte/easing';

  // What the projector shows, drawn with a theme. Used full-size by the projector and scaled down by every preview:
  // all sizes are in container units (cqh), so a preview is an exact miniature of the real screen.
  // The parent gives the box its size (the projector: the viewport; previews: a 16:9 box).
  // `fit` reports the font size the text ended up at (cqh), so the editor can flag slides too long for the screen.
  // `animate`: play the theme's transition when the content changes (the projector; previews cut, so they never lag).
  // `pdf`: a PDF page instead of text ({ hash, page (1-based), fit, zoom, cx, cy, trim, crops }, from the live state);
  // the theme still gives the background around it. `video`: a video instead of text (`live.video`); with `animate`
  // (the projector) it has sound. `report`: this is the live view on this device (see PdfPage).
  let { theme = null, text = '', reference = '', blank = false, logo = false, logoArt = null, logoBg = null, animate = false, fit = $bindable(), pdf = null, video = null, report = false } = $props();

  const FONTS = {
    sans: '"Inter Variable", Inter, system-ui, "Segoe UI", Arial, sans-serif',
    serif: 'Georgia, Cambria, "Times New Roman", serif',
    condensed: '"Arial Narrow", "Roboto Condensed", "Liberation Sans Narrow", "Nimbus Sans Narrow", sans-serif',
  };
  const t = $derived({ ...DEFAULT, ...(theme ?? {}) });
  // The logo's own background: plain black (default), or the default theme's (`logoBg`). Stays plain under blank, so
  // Blank → Logo never flashes the theme background. No logo: just black.
  const plain = $derived((logo || blank) && (!logoArt || logoArt.plain));
  const bgT = $derived(logo && logoArt && !logoArt.plain && logoBg ? { ...DEFAULT, ...logoBg } : t);

  const WEIGHTS = { light: 300, normal: 400, bold: 650 };
  const rgba = (hex, pct) => {
    const n = parseInt(hex.slice(1), 16);
    return `rgba(${n >> 16}, ${(n >> 8) & 255}, ${n & 255}, ${pct / 100})`;
  };
  // Text look shared by the lyrics and the reference. Units are em, so effects scale with the auto-fit size.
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
  // An attachment rather than bind:this, so during a crossfade the outgoing copy keeps its size and the incoming
  // one fits itself. It re-runs whenever anything it reads changes.
  function fitter(el) {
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
  }

  // Transitions. Each layer (background, text, reference, blank) is keyed on its own content, so only what changed
  // animates: the reference of a song stays put from verse to verse, and a new verse over the same background
  // leaves the background alone. Old and new copies overlap (all layers are absolutely positioned): a crossfade.
  let ms = $derived(animate && t.transition !== 'none' ? (t.transition_ms ?? 400) : 0);
  // Scaled to the element's own opacity (the reference is 0.85), so it doesn't overshoot and snap back.
  const fadeT = (node) => {
    const o = +getComputedStyle(node).opacity;
    return { duration: ms, css: (k) => `opacity: ${k * o}` };
  };
  // "rise": the new text comes up from slightly below while the old one fades out moving up.
  const riseIn = (node) => (t.transition === 'rise' ? { duration: ms, easing: cubicOut, css: (k, u) => `opacity: ${k}; transform: translateY(${u * 4}cqh)` } : fadeT(node));
  // Returned as a function, so Svelte works the options out on every outro: it caches a plain object per element, and a
  // slide brought back mid-fade (Svelte revives it) would otherwise fade out later with the theme it had then.
  const riseOut = (node) => () => (t.transition === 'rise' ? { duration: ms, css: (k, u) => `opacity: ${k}; transform: translateY(${-u * 2}cqh)` } : fadeT(node));

  // The reference sits in a fixed strip at the top or bottom edge, so it never moves with the text.
  // The text box keeps that strip clear. Older themes lack the ref_* fields, hence the fallbacks.
  let refSize = $derived(4.5 * ((t.ref_size ?? 100) / 100)); // cqh
  let showRef = $derived(!!reference && t.ref_show !== false);
  let refTop = $derived(t.ref_position === 'top');
  let inset = $derived(showRef ? (refTop ? `${7 + refSize * 1.3}cqh 6cqw 6cqh` : `6cqh 6cqw ${7 + refSize * 1.3}cqh`) : '6cqh 6cqw');

  let bg = $derived(assetUrl(bgT.bg_image));
  // Blur is set for a 1080-line screen and scales with the box.
  let filter = $derived(`blur(${(bgT.blur / 10.8).toFixed(2)}cqh) brightness(${bgT.brightness}%)`);
</script>

{#snippet layers(content)}
  {#if t.outline}<span class="layer" aria-hidden="true" style={backCss}>{content}</span>{/if}
  <span class="layer" style={frontCss}>{content}</span>
{/snippet}

<div class="screen">
  {#key `${plain} ${bgT.bg_color} ${bg} ${filter} ${bgT.blur} ${bgT.tint} ${bgT.tint_strength}`}
    <div class="layer-full" style:background={plain ? '#000' : bgT.bg_color} transition:fadeT>
      {#if bg && !plain}<img class="bg" src={bg} alt="" style:filter={filter} style:transform={bgT.blur ? 'scale(1.06)' : ''} />{/if}
      {#if bgT.tint_strength && !plain}<div class="tint" style:background={bgT.tint} style:opacity={bgT.tint_strength / 100}></div>{/if}
    </div>
  {/key}
  <!-- A new page fades like a new verse; zoom and pan of the same page don't (they redraw in place). -->
  <!-- Nothing is drawn under blank: while the black fades, Blank ↔ Logo must not let the slide show through. -->
  {#key blank ? '' : logo ? `logo ${logoArt?.image}` : pdf ? `pdf ${pdf.hash} ${pdf.page}` : video ? `video ${video.hash}` : text}
    {#if blank}
    {:else if logo}
      {#if logoArt}
        <img class="logo" class:full={logoArt.full} src={assetUrl(logoArt.image)} alt="Logo" transition:fadeT|global />
      {/if}
    {:else if pdf}
      <div class="layer-full" in:riseIn|global out:riseOut|global>
        <PdfPage hash={pdf.hash} page={pdf.page} view={pdf} crop={pdf.crops?.[pdf.page - 1]} {report} />
      </div>
    {:else if video}
      <div class="layer-full" in:riseIn|global out:riseOut|global>
        <VideoLayer {video} sound={animate} />
      </div>
    {:else if text}
      <div class="fit" {@attach fitter} style={lookCss} style:inset style:align-items={ALIGN[t.align]} style:justify-content={VALIGN[t.valign]} in:riseIn|global out:riseOut|global>
        <div class="text" style={textCss}>{@render layers(text)}</div>
      </div>
    {/if}
  {/key}
  {#key showRef && !blank && !logo && text ? reference : ''}
    {#if showRef && !blank && !logo && text}
      <div class="ref" class:top={refTop} style:font-size="{refSize}cqh" style:text-align={t.ref_align ?? 'center'} style={lookCss} transition:fadeT|global>{@render layers(reference)}</div>
    {/if}
  {/key}
  {#if blank}<div class="layer-full black" transition:fadeT></div>{/if}
</div>

<style>
  .screen { position: relative; width: 100%; height: 100%; overflow: hidden; container-type: size; background: #000; }
  .layer-full { position: absolute; inset: 0; }
  .black { background: #000; }
  .bg { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
  .tint { position: absolute; inset: 0; }
  .logo { position: absolute; inset: 15%; width: 70%; height: 70%; object-fit: contain; }
  .logo.full { inset: 0; width: 100%; height: 100%; }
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
