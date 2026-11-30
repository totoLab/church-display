<script>
  import { live, send } from './live.svelte.js';
  import { t } from './i18n.js';

  // `big`: phone sizing. Slides always stack in one column.
  let { big = false } = $props();
  let els = $state([]);
  let onAir = $derived(!live.blank && !live.logo);

  // Keep the slide that is on air in view as the singer moves through the song.
  // A new song or chapter centres its slide; otherwise the list moves only as far as needed.
  // Long moves are faked: jump silently to just short of the target, then glide the last bit
  // (a real smooth scroll from the top would race through every verse before it).
  const GLIDE = 160;
  let shown = '';
  $effect(() => {
    const el = els[live.index];
    if (!el) return;
    const fresh = shown !== live.title;
    shown = live.title;
    let sc = el.parentElement;
    while (sc && !/auto|scroll/.test(getComputedStyle(sc).overflowY)) sc = sc.parentElement;
    if (!sc) return;
    const r = el.getBoundingClientRect(), b = sc.getBoundingClientRect();
    const delta = fresh ? r.top - b.top - (sc.clientHeight - r.height) / 2
      : r.top < b.top ? r.top - b.top - 8 : r.bottom > b.bottom ? r.bottom - b.bottom + 8 : 0;
    if (!delta) return;
    const top = sc.scrollTop + delta;
    if (Math.abs(delta) > GLIDE) sc.scrollTop = top - Math.sign(delta) * GLIDE;
    sc.scrollTo({ top, behavior: 'smooth' });
  });
</script>

<div class="list" class:big>
  {#each live.slides as s, i (live.title + i)}
    <button bind:this={els[i]} class="card" class:cur={i === live.index && onAir} onclick={() => send({ cmd: 'goto', index: i })}>
      <span class="tags">
        <span class="tag">{s.label}</span>
        {#if i === live.index && onAir}<span class="air">{t('IN ONDA')}</span>{/if}
      </span>
      <span class="text">{s.text}</span>
    </button>
  {/each}
</div>

<style>
  .list { display: flex; flex-direction: column; gap: 12px; }
  .card { display: flex; flex-direction: column; gap: 8px; padding: 14px; text-align: left; border-radius: 12px; font-size: 1.05rem; line-height: 1.45; font-weight: 500; }
  .card.cur { border: 3px solid var(--live); background: var(--live-bg); padding: 12px; }
  .tags { display: flex; gap: 8px; align-items: center; }
  .tag { font-size: 0.8rem; font-weight: 700; padding: 2px 8px; border-radius: 6px; background: var(--chip); }
  .cur .tag { background: var(--live); color: #fff; }
  .air { font-size: 0.75rem; font-weight: 700; color: var(--live-ink); letter-spacing: 0.04em; }
  .text { white-space: pre-line; }
  .cur .text { font-weight: 600; }
  .big { gap: 8px; }
  .big .card { font-size: 1.1rem; padding: 12px 14px; }
</style>
