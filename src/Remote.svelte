<script>
  import Icon from './Icon.svelte';
  import { t } from './i18n.js';
  import { untrack } from 'svelte';
  import { live, send, post, assetUrl, loadPreview, reloadPreview, leftPreview, showPreview, isOnAir, backText, pdfZoomIn, pdfZoomOut, pdfReset, pdfNextFit, api, progress } from './live.svelte.js';
  import VideoBar from './VideoBar.svelte';
  import SongsPanel from './SongsPanel.svelte';
  import BiblePanel from './BiblePanel.svelte';
  import SlideList from './SlideList.svelte';
  import DocsPanel from './DocsPanel.svelte';
  import { prefs, setPref } from './prefs.svelte.js';
  import { MediaQuery } from 'svelte/reactivity';

  let tab = $state('live'); // live | songs | bible | docs
  const tabs = [['live', t('In onda'), 'monitor'], ['songs', t('Canti'), 'music'], ['bible', t('Bibbia'), 'book'], ['docs', t('File'), 'file']];
  const sides = [['left', t('Sinistra')], ['right', t('Destra')]];
  // Same tests as the CSS below: phone/tablet held sideways, or a tablet (not a phone) held upright.
  const sideways = new MediaQuery('(orientation: landscape) and (pointer: coarse)');
  const tabletUpright = new MediaQuery('(orientation: portrait) and (pointer: coarse) and (min-width: 600px)');
  const ctl = $derived(sideways.current ? prefs.controlsSide : tabletUpright.current ? prefs.uprightControls : 'bottom');
  const rows = $derived(sideways.current
    ? [['railSide', t('Schede'), sides], ['controlsSide', t('Comandi'), sides]]
    : [['uprightControls', t('Comandi'), [['bottom', t('Sotto')], ...sides]]]);
  let layout = $state(); // the header's layout menu
  let recenter = $state(0); // bumped to remount the slide list, which centres the slide on air

  // Preview follows the PC's setting (Settings → Generale): a pick opens in the In onda tab, off air, until a slide is tapped.
  let preview = $state(null);
  let previewSeq = 0;
  async function openPreview(params) {
    const mine = ++previewSeq;
    tab = 'live';
    const r = await loadPreview(params);
    if (mine !== previewSeq) return;
    preview = r;
    if (!r) recenter++; // already on air: show it, centred
  }
  // Going live keeps the preview up until the core says it is on air, so the same list stays (no jump, no flash of the old one).
  let going = $state.raw(null);
  $effect(() => {
    if (preview && going === preview && isOnAir(preview)) preview = null;
  });
  function closePreview() {
    previewSeq++;
    preview = null;
    leftPreview();
    recenter++;
  }
  $effect(() => {
    if (!live.preview) preview = null;
  });
  // The library changed (here, the PC, sync, a restore): a song or chapter in preview follows (another Bible made active, a
  // song edited) or closes (deleted), so a tap puts on air what is shown. A pick made meanwhile wins.
  $effect(() => {
    live.library;
    untrack(async () => {
      const p = preview;
      if (!p) return;
      const mine = previewSeq;
      const r = await reloadPreview(p);
      if (mine === previewSeq && preview === p) preview = r;
    });
  });
  const FIT_NAMES = { fit: t('Adatta'), fill: t('Riempi'), width: t('Larghezza') };
  let pdf = $derived(live.kind === 'pdf' ? live.pdf : null);
</script>

<!-- pointerdown, not click: iOS doesn't bubble taps on plain areas up to window. -->
<svelte:window onpointerdown={(e) => { if (layout?.open && !layout.contains(e.target)) layout.open = false; }} />

<div class="app" class:rail-right={prefs.railSide === 'right'} class:colctl={ctl !== 'bottom'} class:ctl-left={ctl === 'left'}>
  {#if tab === 'live'}
    <header>
      <div class="titles">
        {#if preview}
          <b><span class="badge"><Icon name="eye" />{t('ANTEPRIMA')}</span> {preview.title}</b>
          <small>{preview.subtitle}</small>
        {:else}
          <b>{live.title || t('Niente in onda')}</b>
          <small>{live.subtitle}</small>
        {/if}
      </div>
      <span class="status"><i class="dot" class:ok={live.connected}></i><span class="word">{t(live.connected ? 'Connesso' : 'Non connesso')}</span></span>
      <label class="theme">
        <Icon name="image" />
        <select aria-label={t('Logo')} value={live.active_logo} onchange={(e) => post('/api/logo', { active: e.currentTarget.value })}>
          <option value="">{t('Nessun logo')}</option>
          {#each live.logos as l (l.id)}<option value={l.id}>{l.name}</option>{/each}
        </select>
      </label>
      {#if sideways.current || tabletUpright.current}
      <details class="layout" bind:this={layout}>
        <summary aria-label={t('Disposizione')}><Icon name="columns" /></summary>
        <div class="menu">
          {#each rows as [k, label, opts]}
            <span>{label}</span>
            {#each opts as [v, name]}
              <button class:on={prefs[k] === v} onclick={() => setPref(k, v)}>{name}</button>
            {/each}
          {/each}
        </div>
      </details>
      {/if}
    </header>
    <main class="live">
      <div class="list">
        {#if preview}
          <div class="pvbar">
            {#if live.slides.length}<button onclick={closePreview}><Icon name="target" />{backText()}</button>{/if}
            <span>{t('Tocca una diapositiva per mandarla in onda.')}</span>
          </div>
        {:else if live.slides.length}
          <div class="progress" role="progressbar" aria-valuenow={Math.round(progress() * 100)} aria-valuemin="0" aria-valuemax="100"><i style:transform="scaleX({progress()})"></i></div>
        {/if}
        <!-- Preview and on air share one slide list, so going live doesn't move it. -->
        <div class="scroll scrolls">
          {#if preview || live.slides.length}
            {#key recenter}<SlideList big pop={recenter > 0} item={preview} onpick={preview ? (i) => { going = preview; showPreview(preview, i); } : null} />{/key}
          {:else}
            <p class="empty">{t('Scegli un canto, un versetto o un documento dalle schede.')}</p>
          {/if}
        </div>
        <!-- With a side column the video bar goes here, where the seek bar can be long. -->
        {#if live.video && ctl !== 'bottom'}<div class="vbar"><VideoBar touch /></div>{/if}
      </div>
      <div class="controls">
        {#if pdf}
          <!-- PDF on air: zoom keeps the centre; the layout button cycles adatta → riempi → larghezza. -->
          <div class="pz">
            <div class="zoom">
              <button onclick={pdfZoomOut} disabled={pdf.zoom <= 1} aria-label={t('Riduci')}>−</button>
              <button class="pct" onclick={pdfReset} aria-label={t('Pagina intera')}>{Math.round(pdf.zoom * 100)}%</button>
              <button onclick={pdfZoomIn} disabled={pdf.zoom >= 5} aria-label={t('Ingrandisci')}>+</button>
            </div>
            <button class="fit" onclick={pdfNextFit}><Icon name="monitor" />{FIT_NAMES[pdf.fit]}</button>
          </div>
        {/if}
        <!-- A video is one slide: play/pause and seek take the place of previous/next. -->
        {#if live.video}
          {#if ctl === 'bottom'}<VideoBar touch />{/if}
        {:else}
        <div class="pair">
          <button aria-label={t('Diapositiva precedente')} onclick={() => send({ cmd: 'prev' })}>
            <svg aria-hidden="true" viewBox="0 0 24 24"><path d="M15 18l-6-6 6-6" /></svg>{t('Indietro')}
          </button>
          <button class="primary" aria-label={t('Diapositiva successiva')} onclick={() => send({ cmd: 'next' })}>
            <svg aria-hidden="true" viewBox="0 0 24 24"><path d="M9 18l6-6-6-6" /></svg>{t('Avanti')}
          </button>
        </div>
        {/if}
        <div class="pair small">
          <button class:on={live.blank} onclick={() => send({ cmd: 'blank' })}><Icon name="screen-off" />{t('Schermo vuoto')}</button>
          <button class:on={live.logo} onclick={() => send({ cmd: 'logo' })}>{#if live.logos.find((l) => l.id === live.active_logo)}<img class="thumb" src={assetUrl(live.logos.find((l) => l.id === live.active_logo).image)} alt="" />{:else}<Icon name="image" />{/if}Logo</button>
        </div>
      </div>
    </main>
  {/if}
  <!-- Canti and Bibbia stay mounted, so going back to them finds the search where it was. -->
  <main class="pad" hidden={tab !== 'songs'}><SongsPanel big onshown={() => (tab = 'live')} onpreview={live.preview ? (id) => openPreview({ song: id }) : null} /></main>
  <main class="pad" hidden={tab !== 'bible'}><BiblePanel compact onshown={() => (tab = 'live')} onpreview={live.preview ? (book, chapter, verse) => openPreview({ book, chapter, verse }) : null} previewing={!!preview} /></main>
  <main class="pad" hidden={tab !== 'docs'}><DocsPanel big onshown={() => (closePreview(), (tab = 'live'))} onpreview={live.preview ? (doc) => openPreview({ doc }) : null} ondocs={(docs) => preview?.hash && !docs.some((d) => d.hash === preview.hash) && closePreview()} /></main>

  <nav>
    {#each tabs as [id, name, icon]}
      <button class:cur={tab === id} onclick={() => { if (id === 'live') closePreview(); tab = id; }}><Icon name={icon} />{name}</button>
    {/each}
  </nav>
</div>

<style>
  .thumb { width: 2.2em; height: 1.3em; object-fit: contain; background: #000; border-radius: 3px; }
  .app { height: 100dvh; display: flex; flex-direction: column; }
  header { flex: none; display: flex; align-items: center; gap: 10px; padding: 14px 16px; background: var(--panel); border-bottom: 1px solid var(--border); }
  .titles { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .titles b { font-size: 1.05rem; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .titles small { color: var(--muted); }
  .status { display: flex; align-items: center; gap: 6px; font-size: 0.8rem; color: var(--muted); }
  .dot { width: 10px; height: 10px; border-radius: 50%; background: var(--live); }
  .dot.ok { background: var(--ok); }
  /* Narrow phone: the dot alone, so the title keeps its room (the words stay for screen readers). */
  @media (max-width: 500px) { .status .word { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); } }
  main { flex: 1; min-height: 0; display: flex; flex-direction: column; }
  main.pad { padding: 14px 16px; }
  .list { flex: 1; min-width: 0; min-height: 0; display: flex; flex-direction: column; }
  .scroll { flex: 1; min-height: 0; overflow-y: auto; padding: 12px 16px; }
  .badge { display: inline-flex; align-items: center; gap: 4px; padding: 1px 8px; margin-right: 4px; border-radius: 999px; font-size: 0.7rem; letter-spacing: 0.04em; vertical-align: middle; background: var(--accent); color: #fff; }
  .pvbar { flex: none; display: flex; flex-wrap: wrap; align-items: center; gap: 4px 12px; padding: 8px 16px 0; font-size: 0.9rem; color: var(--muted); }
  .pvbar button { display: inline-flex; align-items: center; gap: 6px; min-height: 40px; padding: 0 12px; font-weight: 600; }
  .empty { color: var(--muted); text-align: center; margin-top: 3rem; }
  .controls { flex: none; display: flex; flex-direction: column; gap: 8px; padding: 10px 16px 12px; background: var(--panel); border-top: 1px solid var(--border); }
  .pair { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; }
  .pair button { height: 72px; border-radius: 16px; font-weight: 600; font-size: 1rem; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 2px; }
  .pair.small button { flex-direction: row; gap: 8px; height: 52px; border-radius: 14px; font-size: 1.05rem; font-weight: 700; border-width: 2px; }
  svg { width: 30px; height: 30px; fill: none; stroke: currentColor; stroke-width: 2.5; stroke-linecap: round; stroke-linejoin: round; }
  /* PDF on air: − % + (the % = whole page) and the layout button (tap = next layout), one slim row. */
  .pz { display: grid; grid-template-columns: 3fr 2fr; gap: 6px; }
  .zoom { display: grid; grid-template-columns: 1fr 1.3fr 1fr; border: 1px solid var(--control-border); border-radius: 12px; overflow: hidden; }
  .zoom button { height: 48px; border: 0; border-radius: 0; font-size: 1.3rem; font-weight: 700; }
  .zoom button + button { border-left: 1px solid var(--control-border); }
  .zoom .pct { font-size: 0.95rem; font-variant-numeric: tabular-nums; }
  .zoom button:disabled { opacity: 0.4; }
  .fit { height: 50px; border-radius: 12px; display: flex; align-items: center; justify-content: center; gap: 6px; font-weight: 600; }
  nav { flex: none; display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); height: 64px; background: var(--panel); border-top: 1px solid var(--border); }
  nav button { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 3px; border: 0; border-radius: 0; border-top: 3px solid transparent; background: transparent; font-weight: 600; font-size: 0.95rem; color: var(--muted); }
  nav button :global(.icon) { width: 1.4em; height: 1.4em; }
  nav button.cur { border-top-color: var(--accent); color: var(--accent-ink); font-weight: 700; }
  .theme { display: flex; align-items: center; gap: 6px; }
  /* 16px text: iOS zooms the page into smaller form fields. */
  .theme select { max-width: 8.5rem; min-height: 40px; padding: 0 6px; font-size: 16px; border: 1px solid var(--border); border-radius: 10px; background: var(--panel); }
  .layout { position: relative; }
  .layout summary { list-style: none; display: flex; padding: 6px; border: 1px solid var(--border); border-radius: 10px; cursor: pointer; }
  .layout summary::-webkit-details-marker { display: none; }
  .layout summary :global(.icon) { width: 1.4em; height: 1.4em; }
  .menu { position: absolute; right: 0; top: calc(100% + 6px); z-index: 10; display: grid; grid-template-columns: auto repeat(3, auto); align-items: center; gap: 8px; padding: 12px; background: var(--panel); border: 1px solid var(--border); border-radius: 12px; box-shadow: 0 6px 20px rgb(0 0 0 / 0.25); white-space: nowrap; }
  .menu span { grid-column: 1; } /* sideways rows have 2 options, the grid has room for 3 */
  .menu button { height: 44px; padding: 0 14px; }
  .menu button.on { background: var(--accent); border-color: var(--accent); }
  /* Live controls as a side column: always when sideways, by choice on a tablet held upright (header layout menu). */
  .colctl main.live { flex-direction: row; }
  .colctl .controls { justify-content: flex-end; width: 140px; min-height: 0; padding: 10px; border-top: 0; border-left: 1px solid var(--border); }
  .colctl .pz { grid-template-columns: 1fr; }
  .colctl .pair { display: contents; }
  .colctl .pair button, .colctl .pair.small button { flex: 1; height: auto; min-height: 0; max-height: 88px; flex-direction: column; gap: 2px; font-size: 0.95rem; }
  .colctl .pair button.primary { flex: 2; max-height: 176px; }
  .colctl .pair.small button:first-child { margin-top: 10px; }
  /* Sideways phone: the column is short, and with the PDF controls on top the buttons would be crushed. */
  @media (max-height: 500px) {
    .colctl .controls { gap: 6px; padding: 6px 10px; }
    .colctl .zoom button, .colctl .fit { height: 36px; }
    .colctl svg { width: 20px; height: 20px; flex: none; }
    .colctl .pair.small button :global(.icon) { display: none; }
    .colctl .pair button, .colctl .pair.small button { flex-direction: row; gap: 6px; line-height: 1.15; white-space: nowrap; }
    .colctl .pair.small button:first-child { margin-top: 0; }
  }
  .vbar { flex: none; padding: 8px 16px 10px; background: var(--panel); border-top: 1px solid var(--border); }
  /* The video's poster as large as the room above its bar allows. */
  .colctl .list:has(.vbar) .scroll { display: flex; flex-direction: column; }
  .colctl .list:has(.vbar) :global(.grid) { flex: 1; min-height: 0; grid-template-columns: 1fr; grid-template-rows: minmax(0, 1fr); }
  .colctl .list:has(.vbar) :global(.page) { min-height: 0; }
  .colctl .list:has(.vbar) :global(.thumb) { flex: 1; min-height: 0; aspect-ratio: auto; }
  /* Short screen: every point goes to the poster (the header already names the video). */
  @media (max-height: 500px) {
    .vbar { padding: 4px 16px 6px; }
    .colctl .list:has(.vbar) .scroll { padding-block: 6px; }
    .colctl .list:has(.vbar) :global(.tags) { display: none; }
  }
  .ctl-left main.live { flex-direction: row-reverse; }
  .ctl-left .controls { border-left: 0; border-right: 1px solid var(--border); }
  /* Phone or tablet held sideways: tabs in a left rail, live controls stacked on the right. PC windows (fine pointer) are spared. */
  @media (orientation: landscape) and (pointer: coarse) {
    .app { display: grid; grid-template-columns: 76px minmax(0, 1fr); grid-template-rows: auto minmax(0, 1fr); }
    header { grid-area: 1 / 2; padding: 6px 16px; }
    .titles { flex-direction: row; align-items: baseline; gap: 10px; }
    .titles b { min-width: 0; }
    .titles small { min-width: 0; flex-shrink: 10; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
    main { grid-area: 2 / 2; min-width: 0; }
    nav { grid-area: 1 / 1 / 3 / 2; grid-template-columns: 1fr; height: auto; min-height: 0; border-top: 0; border-right: 1px solid var(--border); }
    nav button { border-top: 0; border-left: 3px solid transparent; border-right: 3px solid transparent; padding: 0; font-size: 0.8rem; }
    nav button.cur { border-left-color: var(--accent); }
    /* Each column can sit on either side (per device, from the header's layout menu). */
    .rail-right { grid-template-columns: minmax(0, 1fr) 76px; }
    .rail-right header, .rail-right main { grid-column: 1; }
    .rail-right nav { grid-column: 2; border-right: 0; border-left: 1px solid var(--border); }
  }
</style>
