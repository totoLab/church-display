<script>
  import Icon from './Icon.svelte';
  import { t } from './i18n.js';
  import { live, videoPos, videoToggle, videoSeek, clock } from './live.svelte.js';

  // Controls of the video on air, for the operator and the phone. `keys`: show the keyboard shortcuts.
  // `touch` (phone): a thick scrubber and ±10 s steps.
  let { keys = false, touch = false } = $props();
  const skip = (s) => videoSeek(Math.min(live.video.duration, videoPos() + s));
  let drag = $state(null); // position under the finger while dragging the bar
  let pos = $derived(drag ?? videoPos());
</script>

{#if live.video}
  <div class="bar" class:touch>
    <div class="seek">
      <!-- Blurred after use, so Space and the arrows go back to driving what is on air. -->
      <input type="range" min="0" max={live.video.duration} step="0.1" value={pos} style:--p={pos / live.video.duration} aria-label={t('Posizione del video')} aria-valuetext={clock(pos)}
        oninput={(e) => (drag = +e.currentTarget.value)}
        onchange={(e) => (videoSeek(+e.currentTarget.value), (drag = null), e.currentTarget.blur())} />
      <span>{clock(pos)} / {clock(live.video.duration)}</span>
    </div>
    <div class="btns">
      {#if touch}<button class="back" onclick={() => skip(-10)}>−10 s</button>{/if}
      <button class="primary play" onclick={videoToggle}><Icon name={live.video.playing ? 'pause' : 'play'} />{live.video.playing ? t('Pausa') : t('Riproduci')}{#if keys}<small>{t('Spazio')}</small>{/if}</button>
      {#if touch}<button class="fwd" onclick={() => skip(10)}>+10 s</button>{/if}
      <button class="start" onclick={() => videoSeek(0)}><Icon name="undo" />{t('Dall’inizio')}{#if keys}<small>{t('Inizio')}</small>{/if}</button>
    </div>
  </div>
{/if}

<style>
  .bar { display: flex; flex-direction: column; gap: 8px; }
  .seek { display: flex; align-items: center; gap: 10px; }
  /* Drawn here, not native: WebKitGTK drew the native fill short of the knob. The fill ends at the knob's centre. */
  input { flex: 1; min-width: 0; height: 32px; margin: 0; padding: 0; border: 0; appearance: none; -webkit-appearance: none; background: transparent; cursor: pointer; }
  input::-webkit-slider-runnable-track { height: 6px; border-radius: 3px; background: linear-gradient(to right, var(--accent) calc(var(--p) * (100% - 18px) + 9px), var(--control-border) 0); }
  input::-webkit-slider-thumb { -webkit-appearance: none; width: 18px; height: 18px; margin-top: -6px; border: 2px solid var(--accent); border-radius: 50%; background: #fff; }
  span { font-size: 0.85rem; font-variant-numeric: tabular-nums; color: var(--muted); white-space: nowrap; }
  .btns { display: flex; flex-wrap: wrap; gap: 8px; }
  button { flex: 1 1 auto; min-height: 48px; padding: 0 12px; display: flex; align-items: center; justify-content: center; gap: 6px; font-weight: 600; }
  small { font-weight: 500; font-size: 0.75rem; opacity: 0.8; }
  /* Phone: the whole bar is the target, filled up to a handle; the time sits above it. */
  .touch .seek { flex-direction: column; gap: 4px; }
  .touch input { flex: none; width: 100%; height: 48px; touch-action: none; }
  .touch input::-webkit-slider-runnable-track { height: 48px; border-radius: 12px; background: linear-gradient(to right, var(--accent) calc(var(--p) * (100% - 14px) + 7px), var(--control-border) 0); }
  .touch input::-webkit-slider-thumb { width: 14px; height: 48px; margin: 0; border-radius: 7px; }
  .touch span { order: -1; }
  .touch .btns { display: grid; grid-template-columns: 1fr 1.6fr 1fr 1.3fr; }
  .touch button { flex-direction: column; gap: 2px; min-width: 0; min-height: 56px; padding: 0 4px; font-size: 0.85rem; line-height: 1.15; }
  /* Sideways phone: one slim row of buttons, so the preview keeps its height. */
  @media (max-height: 500px) {
    .touch { gap: 6px; }
    .touch .seek { gap: 2px; }
    .touch input, .touch input::-webkit-slider-runnable-track, .touch input::-webkit-slider-thumb { height: 40px; }
    .touch button { flex-direction: row; gap: 6px; min-height: 40px; }
  }
</style>
