<script module>
  // Same defaults as the core's Theme::default(); older saved themes lack the newer fields, so missing ones fall back here.
  export const DEFAULT = {
    font: 'sans', size: 100, color: '#ffffff', weight: 'bold', italic: false, uppercase: false, outline: 0, outline_color: '#000000',
    shadow: true, shadow_color: '#000000', shadow_opacity: 75, shadow_blur: 15, shadow_distance: 4,
    align: 'center', valign: 'middle', line_height: 100, letter_spacing: 0, band: false, band_color: '#000000', band_opacity: 50,
    bg_color: '#000000', bg_image: '', blur: 0, brightness: 100, tint: '#000000', tint_strength: 0,
    ref_show: true, ref_position: 'bottom', ref_align: 'center', ref_size: 100, transition: 'fade', transition_ms: 400,
  };

  // A background is drawn once into a picture at the window's size (per window, image and setting), blur, brightness and
  // blur zoom included. WebKitGTK composites on the CPU here: a live CSS filter or a picture of another size is redone on
  // every frame of a fade (4 and 10 frames per fade, against ~19 on black; kb/performance.md). The blur is done by
  // hand, as WebKitGTK has no canvas `filter`; a blurred picture has no fine detail, so it is blurred small (≈ 8 px there)
  // and stretched. Null = keep the image and the CSS filter (it failed to load, or it moves).
  const baked = new Map(); // key → { url: promise, users }, least recently asked for first
  /** The drawn picture's URL (a promise), kept until `release()` is called and it has grown old. */
  function bake(src, blur, brightness, W, H) {
    const k = `${src} ${blur} ${brightness} ${W}x${H}`;
    const e = baked.get(k) ?? { url: draw(src, blur, brightness, W, H), users: 0 };
    baked.delete(k);
    baked.set(k, e);
    e.users++;
    // Screen-sized pictures add up (Settings sliders make one per step): keep the last few, and any still on a screen.
    for (const [old, o] of baked) {
      if (baked.size <= 12) break;
      if (o.users) continue;
      baked.delete(old);
      o.url.then((u) => u && URL.revokeObjectURL(u));
    }
    return { url: e.url, release: () => e.users-- };
  }
  async function draw(src, blur, brightness, W, H) {
    try {
      // Its own address: the installed app is another origin than the core, and the copy the <img> cached came without
      // CORS headers (and is cached as immutable).
      const res = await fetch(`${src}?bake`);
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      const file = await res.blob();
      if (await isAnimated(file)) return null;
      const img = new Image();
      img.src = URL.createObjectURL(file);
      await img.decode().finally(() => URL.revokeObjectURL(img.src));
      const canvas = (w, h) => Object.assign(document.createElement('canvas'), { width: Math.round(w), height: Math.round(h) });
      // Big enough to cover the window (object-fit then only crops). A blurred picture is zoomed to hide its soft edges.
      const cover = Math.max(W / img.naturalWidth, H / img.naturalHeight), zoom = blur ? 1.06 : 1;
      let from = img;
      if (blur || brightness !== 100) {
        // Only a blurred picture can be worked on small; a darkened one keeps the screen's detail.
        const h = Math.min(img.naturalHeight, blur ? Math.min(1080, Math.max(90, Math.round((1080 * 8) / blur))) : Math.ceil(img.naturalHeight * cover));
        from = canvas((img.naturalWidth * h) / img.naturalHeight, h);
        const x = from.getContext('2d', { willReadFrequently: true });
        x.drawImage(img, 0, 0, from.width, h);
        const d = x.getImageData(0, 0, from.width, h);
        boxBlur(d, Math.round((blur * h) / 1080));
        const b = brightness / 100;
        if (b !== 1) for (let i = 0; i < d.data.length; i += 4) (d.data[i] *= b), (d.data[i + 1] *= b), (d.data[i + 2] *= b);
        x.putImageData(d, 0, 0);
      }
      const out = canvas(img.naturalWidth * cover, img.naturalHeight * cover);
      const sw = from.width / zoom, sh = from.height / zoom;
      out.getContext('2d').drawImage(from, (from.width - sw) / 2, (from.height - sh) / 2, sw, sh, 0, 0, out.width, out.height);
      const blob = await new Promise((ok) => out.toBlob(ok, 'image/webp', 0.92)); // keeps transparency (PNG if no WebP)
      out.width = out.height = 0;
      return blob && URL.createObjectURL(blob);
    } catch (e) {
      console.warn('background not drawn ahead:', e?.message ?? e);
      return null;
    }
  }
  /** Three box blurs of radius r (≈ a Gaussian of that sigma), across then down, edges repeated. */
  function boxBlur({ data, width: w, height: h }, r) {
    if (r < 1) return;
    const line = new Float32Array(Math.max(w, h) * 4);
    const pass = (n, at) => {
      for (let i = 0; i < n; i++) for (let ch = 0; ch < 3; ch++) line[i * 4 + ch] = data[at(i) + ch];
      for (let ch = 0; ch < 3; ch++) {
        const v = (i) => line[Math.min(n - 1, Math.max(0, i)) * 4 + ch];
        let sum = 0;
        for (let i = -r; i <= r; i++) sum += v(i);
        for (let i = 0; i < n; i++) {
          data[at(i) + ch] = sum / (2 * r + 1);
          sum += v(i + r + 1) - v(i - r);
        }
      }
    };
    for (let k = 0; k < 3; k++) {
      for (let y = 0; y < h; y++) pass(w, (i) => (y * w + i) * 4);
      for (let x = 0; x < w; x++) pass(h, (i) => (i * w + x) * 4);
    }
  }
</script>

<script>
  import { assetUrl } from './live.svelte.js';
  import { isAnimated } from './image.js';
  import PdfPage from './PdfPage.svelte';
  import VideoLayer from './VideoLayer.svelte';
  import { cubicOut } from 'svelte/easing';
  import { devicePixelRatio, innerHeight, innerWidth } from 'svelte/reactivity/window';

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
  let filter = $derived(bgT.blur || bgT.brightness !== 100 ? `blur(${(bgT.blur / 10.8).toFixed(2)}cqh) brightness(${bgT.brightness}%)` : null);
  let bakedBg = $state(null);
  $effect(() => {
    const [src, blur, br] = [bg, bgT.blur, bgT.brightness], dpr = devicePixelRatio.current ?? 1;
    const [W, H] = [Math.round(innerWidth.current * dpr), Math.round(innerHeight.current * dpr)];
    bakedBg = null;
    // The projector fades, so every background is drawn ahead there; previews only need it for blur and brightness.
    if (!src || !(filter || animate)) return;
    const picture = bake(src, blur, br, W, H);
    let on = true;
    picture.url.then((u) => on && (bakedBg = u));
    return () => {
      on = false;
      picture.release();
    };
  });
</script>

{#snippet layers(content)}
  {#if t.outline}<span class="layer" aria-hidden="true" style={backCss}>{content}</span>{/if}
  <span class="layer" style={frontCss}>{content}</span>
{/snippet}

<div class="screen">
  {#key `${plain} ${bgT.bg_color} ${bg} ${filter} ${bgT.blur} ${bgT.tint} ${bgT.tint_strength}`}
    <div class="layer-full" style:background={plain ? '#000' : bgT.bg_color} transition:fadeT>
      {#if bg && !plain}<img class="bg" src={bakedBg ?? bg} alt="" style:filter={bakedBg ? null : filter} style:transform={bgT.blur && !bakedBg ? 'scale(1.06)' : ''} />{/if}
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
