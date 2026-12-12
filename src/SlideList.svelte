<script>
  import { live, send, thumbUrl } from './live.svelte.js';
  import { t } from './i18n.js';

  // `big`: phone sizing. Slides always stack in one column.
  // `item`: the operator's preview ({ title, slides, index }) instead of what is on air; `onpick(i)` then puts slide i on air.
  // `pop`: the list was just asked to show the slide on air; it pulses once so the eye finds it even if it didn't have to scroll.
  let { big = false, item = null, onpick = null, pop = false } = $props();
  let popped = false;
  let els = $state([]);
  let shownItem = $derived(item ?? live);
  let onAir = $derived(!item && !live.blank && !live.logo);
  // Under Schermo vuoto / Logo the slide that comes back still gets a (dashed) frame, so Next is never blind.
  let held = $derived(!item && (live.blank || live.logo));
  // The document whose pages (or video poster) are listed ('' for songs and verses).
  let doc = $derived(item ? (item.hash ?? '') : ((live.pdf ?? live.video)?.hash ?? ''));
  let video = $derived(shownItem.kind === 'video');

  // Keep the slide that is on air in view as the singer moves through the song.
  // A new song or chapter centres its slide; otherwise the list moves only as far as needed.
  // Long moves are faked: jump silently to just short of the target, then glide the last bit
  // (a real smooth scroll from the top would race through every verse before it).
  const GLIDE = 160;
  let shown = '';
  $effect(() => {
    const el = els[shownItem.index];
    if (!el) return;
    if (pop && !popped && !item && !live.blank && !live.logo && !matchMedia('(prefers-reduced-motion: reduce)').matches) {
      popped = true;
      els[live.index]?.animate([{ transform: 'scale(1)' }, { transform: 'scale(1.04)' }, { transform: 'scale(1)' }], { duration: 450, easing: 'ease-in-out' });
    }
    const fresh = shown !== shownItem.title;
    shown = shownItem.title;
    let sc = el.parentElement;
    while (sc && !/auto|scroll/.test(getComputedStyle(sc).overflowY)) sc = sc.parentElement;
    if (!sc) return;
    const r = el.getBoundingClientRect(), b = sc.getBoundingClientRect();
    // Going down, keep the next slide in view too (never pushing the current one off the top).
    const nb = (els[shownItem.index + 1] ?? el).getBoundingClientRect().bottom;
    const delta = fresh ? r.top - b.top - (sc.clientHeight - r.height) / 2
      : r.top < b.top ? r.top - b.top - 8 : Math.max(0, Math.min(nb - b.bottom + 8, r.top - b.top - 8));
    if (!delta) return;
    const top = sc.scrollTop + delta;
    if (Math.abs(delta) > GLIDE) sc.scrollTop = top - Math.sign(delta) * GLIDE;
    sc.scrollTo({ top, behavior: 'smooth' });
  });
</script>

<!-- A PDF shows its pages as thumbnails in a grid; songs and verses as text cards in one column. -->
{#if doc}
  <div class="grid">
    {#each shownItem.slides as s, i (doc + i)}
      <button bind:this={els[i]} class="page" class:cur={i === live.index && !item} class:held class:sel={item && i === item.index} aria-label={video ? s.label : t('Pagina {n}', { n: s.label })} onclick={() => (onpick ? onpick(i) : send({ cmd: 'goto', index: i }))}>
        <img class="thumb" src={thumbUrl(doc, i + 1)} alt="" loading="lazy" onerror={(e) => (e.currentTarget.style.visibility = 'hidden')} />
        <span class="tags">
          <span class="tag">{s.label}</span>
          {#if i === live.index && onAir}<span class="air">{t('IN ONDA')}</span>{:else if i === live.index && held}<span class="air">{t('NASCOSTA')}</span>{/if}
        </span>
      </button>
    {/each}
  </div>
{:else}
<div class="list" class:big>
  {#each shownItem.slides as s, i (shownItem.title + i)}
    <button bind:this={els[i]} class="card" class:cur={i === live.index && !item} class:held class:sel={item && i === item.index} onclick={() => (onpick ? onpick(i) : send({ cmd: 'goto', index: i }))}>
      <span class="tags">
        <span class="tag">{s.label}</span>
        {#if i === live.index && onAir}<span class="air">{t('IN ONDA')}</span>{:else if i === live.index && held}<span class="air">{t('NASCOSTA')}</span>{/if}
      </span>
      <span class="text">{s.text}</span>
    </button>
  {/each}
</div>
{/if}

<style>
  .list { display: flex; flex-direction: column; gap: 12px; }
  .card { display: flex; flex-direction: column; gap: 8px; padding: 14px; text-align: left; border-radius: 12px; font-size: 1.05rem; line-height: 1.45; font-weight: 500; }
  .card.cur { border: 3px solid var(--live); background: var(--live-bg); padding: 12px; }
  .tags { display: flex; gap: 8px; align-items: center; }
  .tag { font-size: 0.8rem; font-weight: 700; padding: 2px 8px; border-radius: 6px; background: var(--chip); }
  .cur .tag { background: var(--live); color: #fff; }
  .card.cur.held, .page.cur.held { border-style: dashed; background: none; }
  /* Preview: the slide picked (e.g. the verse typed) is marked, in the accent colour, never the on-air red. */
  .card.sel { border: 3px solid var(--accent); padding: 12px; }
  .page.sel { border: 3px solid var(--accent); padding: 6px; }
  .sel .tag { background: var(--accent); color: #fff; }
  .air { font-size: 0.75rem; font-weight: 700; color: var(--live-ink); letter-spacing: 0.04em; }
  .text { white-space: pre-line; }
  .cur .text { font-weight: 600; }
  .big { gap: 8px; }
  /* Pages: two columns at most, one when two would be too small to read; the page on air framed like a card on air. */
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(max(min(220px, 100%), 50% - 6px), 1fr)); gap: 12px; }
  .page { display: flex; flex-direction: column; gap: 8px; padding: 8px; border-radius: 12px; }
  .page.cur { border: 3px solid var(--live); background: var(--live-bg); padding: 6px; }
  /* The slot's size lives on the <img> itself: a box sized by aspect-ratio with an img at max-height: 100% inside was
     a size loop that iOS Safari solved as zero height (no thumbnails) and WebKitGTK as overflow (cropped page). */
  .thumb { display: block; width: 100%; aspect-ratio: 4 / 3; object-fit: contain; background: var(--chip); border-radius: 6px; }
  .big .card { font-size: 1.1rem; padding: 12px 14px; }
</style>
