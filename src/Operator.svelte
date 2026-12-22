<script>
  import Icon from './Icon.svelte';
  import LiveStatus from './LiveStatus.svelte';
  import { t, plural } from './i18n.js';
  import qrcode from 'qrcode-generator';
  import { tick, untrack } from 'svelte';
  import { live, send, assetUrl, api, post, liveKey, isMod, awayPrompt, loadPreview, reloadPreview, leftPreview, showPreview, isOnAir, backText, livePdf, pdfFrame, pdfPannable, pdfZoom, pdfZoomIn, pdfZoomOut, pdfReset, pdfFit, pdfTrim, progress } from './live.svelte.js';
  import VideoBar from './VideoBar.svelte';
  import { panned } from './pdfmath.js';
  import DocsPanel from './DocsPanel.svelte';
  import SongsPanel from './SongsPanel.svelte';
  import BiblePanel from './BiblePanel.svelte';
  import SlideList from './SlideList.svelte';
  import Screen from './Screen.svelte';
  import Settings from './Settings.svelte';
  import SongEditor from './SongEditor.svelte';

  let tab = $state('songs'); // songs | bible | docs
  const TABS = ['songs', 'bible', 'docs'];
  let docsPanel = $state();
  // Reopened after a reload started from Settings (language change); Settings reads and clears the tab.
  let settingsOpen = $state(hasReopen());
  function hasReopen() {
    try { return !!sessionStorage.getItem('churchdisplay-reopen'); } catch { return false; }
  }
  let newMenu = $state();
  // Song editor in the middle column: { id, book, newBook } while open ('' id = new song).
  let editing = $state(null);
  let editorDirty = $state(false);
  let pending = $state(null); // song the operator asked to open while the editor has unsaved changes
  function edit(id, book = '', newBook = false) {
    if (editing && id && id === editing.id) return; // already open
    const next = { id, book, newBook };
    if (editing && editorDirty) return (pending = next);
    pending = null;
    editing = next;
  }

  // Preview (Settings → Generale, per PC): a song, verse or PDF picked on the left opens here first, off air.
  // { kind, title, subtitle, slides, index, song_id, book, chapter, hash }, or null = the middle column shows what is on air.
  let preview = $state(null);
  let previewSeq = 0;
  let recenter = $state(0); // bumped to remount the slide list, which centres the slide on air
  async function openPreview(params) {
    const mine = ++previewSeq;
    const r = await loadPreview(params);
    if (mine !== previewSeq) return;
    preview = r;
    // A clicked song or verse button keeps focus; let Enter go to "Manda in onda" instead of clicking it again.
    if (document.activeElement?.tagName === 'BUTTON') document.activeElement.blur();
  }
  const previewSong = (id) => openPreview({ song: id });
  const previewVerse = (book, chapter, verse) => openPreview({ book, chapter, verse });
  /** Double click on a song with preview on: straight on air; drops any preview still loading from the two clicks. */
  function songLive(id) {
    previewSeq++;
    preview = null;
    send({ cmd: 'show_song', id });
  }
  /** Double click on a verse with preview on: straight on air, like songLive. */
  function verseLive(book, chapter, verse) {
    previewSeq++;
    preview = null;
    send({ cmd: 'show_verse', book, chapter, verse });
  }
  /** Back to what is on air (Esc, «… in onda»); undoes a Bible switch made for the preview. */
  function closePreview() {
    leftPreview();
    preview = null;
  }
  const previewDoc = (hash) => openPreview({ doc: hash });
  /** Double click on a document with preview on: straight on air, like songLive. */
  function docLive(hash) {
    previewSeq++;
    preview = null;
    send({ cmd: 'show_doc', hash });
  }
  /** A previewed document that was deleted has nothing left to show. */
  const docsLoaded = (docs) => preview?.hash && !docs.some((d) => d.hash === preview.hash) && (preview = null);
  /** Put the preview on air at slide `i` (default: the one picked), then follow it in the on-air list. */
  function goLive(i = preview.index) {
    going = preview;
    showPreview(preview, i);
  }
  // Going live keeps the preview up until the core says it is on air, so the same list stays (no jump, no flash of the old one).
  let going = $state.raw(null);
  $effect(() => {
    if (preview && going === preview && isOnAir(preview)) preview = null;
  });
  $effect(() => {
    if (!live.preview) preview = null;
  });
  // The library changed (here, a phone, sync, a restore): a song or chapter in preview follows (another Bible made active, a
  // song edited) or closes (deleted), so a click puts on air what is shown. A pick made meanwhile wins.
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

  // Themes for the live picker; reloaded when Settings closes and when sync brings in theme changes.
  let themes = $state([]);
  const loadThemes = () => api('/api/settings').then((r) => (themes = r.settings?.themes ?? []));
  $effect(() => {
    live.library;
    loadThemes();
  });

  // Column widths, draggable and remembered. One left width for both tabs, so switching tab moves nothing
  // (wide enough for the Bible pickers; older installs kept one per tab: take the Bible one).
  const defaults = { left: 520, right: 380 };
  let widths = $state(stored());
  function stored() {
    let w = {};
    try { w = JSON.parse(localStorage.getItem('churchdisplay-widths') ?? '{}'); } catch {}
    return { left: w.left ?? w.bible ?? defaults.left, right: w.right ?? defaults.right };
  }
  function save() {
    try { localStorage.setItem('churchdisplay-widths', JSON.stringify(widths)); } catch {}
  }
  const MIN = 260;
  /** Resize `key` by `dir` × the pointer/keyboard delta, always leaving the middle column ≥ 340px. */
  function resize(key, dir, from, delta) {
    const other = key === 'right' ? widths.left : widths.right;
    const max = Math.max(MIN, Math.min(760, window.innerWidth - other - 12 - 340));
    widths[key] = Math.min(max, Math.max(MIN, from + dir * delta));
  }
  function drag(key, dir) {
    return (e) => {
      const el = e.currentTarget;
      el.setPointerCapture(e.pointerId);
      const x0 = e.clientX;
      const w0 = widths[key];
      const move = (ev) => resize(key, dir, w0, ev.clientX - x0);
      const up = () => {
        el.removeEventListener('pointermove', move);
        el.removeEventListener('pointerup', up);
        save();
      };
      el.addEventListener('pointermove', move);
      el.addEventListener('pointerup', up);
    };
  }
  function nudge(key, dir) {
    return (e) => {
      const d = { ArrowLeft: -16, ArrowRight: 16 }[e.key];
      if (!d) return;
      e.preventDefault();
      e.stopPropagation();
      resize(key, dir, widths[key], d);
      save();
    };
  }
  // The core pushes its LAN IP (and any change of it) with the live state.
  const remoteUrl = $derived(live.ip ? `http://${live.ip}:${location.port || 7777}/#/remote` : '');
  const qr = $derived.by(() => {
    if (!remoteUrl) return '';
    const code = qrcode(0, 'M');
    code.addData(remoteUrl);
    code.make();
    return code.createSvgTag({ cellSize: 4, margin: 0, scalable: true });
  });

  // Search box of the tab showing: focused, text selected so typing replaces it, and a short flash to spot it.
  function focusSearch() {
    const el = [...document.querySelectorAll('[data-search]')].find((x) => x.offsetParent); // the hidden tab has one too
    if (!el) return;
    el.focus();
    el.select();
    el.classList.remove('flash');
    void el.offsetWidth; // restart the animation on a second Alt K
    el.classList.add('flash');
    el.addEventListener('animationend', () => el.classList.remove('flash'), { once: true });
  }
  function showTab(t) {
    tab = t;
    tick().then(focusSearch);
  }

  // Every shortcut is listed in the help sheet (? key) below; keep the two in step.
  let help = $state(false);
  function onkey(e) {
    if (settingsOpen) return; // the overlay handles its own keys
    if (help) {
      if (e.key === 'Escape' || e.key === '?') (help = false), e.preventDefault(); // before the editor sees Esc
      return;
    }
    const mod = isMod(e);
    if (mod && e.key === ',') return e.preventDefault(), (settingsOpen = true);
    if (mod && e.key.toLowerCase() === 'k') return e.preventDefault(), focusSearch();
    if (mod && ['1', '2', '3'].includes(e.key)) return e.preventDefault(), showTab(TABS[e.key - 1]);
    if (mod && e.key.toLowerCase() === 'o') return e.preventDefault(), (tab = 'docs'), docsPanel?.pick();
    // Alt ← / → : previous / next tab. Not in the editor's fields (Option ← → jumps by word on a Mac).
    const typing = ['TEXTAREA', 'SELECT'].includes(e.target.tagName) || (e.target.tagName === 'INPUT' && !e.target.matches('[data-search]'));
    if (mod && !typing && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) {
      e.preventDefault();
      const i = TABS.indexOf(tab) + (e.key === 'ArrowLeft' ? -1 : 1);
      return showTab(TABS[Math.min(TABS.length - 1, Math.max(0, i))]);
    }
    const editId = preview ? preview.song_id : live.kind === 'song' && live.song_id;
    if (mod && e.key.toLowerCase() === 'e' && editId) {
      e.preventDefault();
      if (tab !== 'songs') tab = 'songs';
      return edit(editId);
    }
    // In a search box, Page Up/Down still change the slide (they do nothing useful in a one-line box).
    if (e.target.matches?.('[data-search]') && (e.key === 'PageUp' || e.key === 'PageDown')) return liveKey(e);
    if (['INPUT', 'SELECT', 'TEXTAREA'].includes(e.target.tagName)) return;
    if (e.key === '?' || e.key === 'F1') return e.preventDefault(), (help = true);
    // Preview open (editor closed): Enter puts the picked slide on air, Esc closes it. Not on a focused button, where Enter clicks it.
    if (preview && !editing && !mod && e.target.tagName !== 'BUTTON' && e.target.tagName !== 'SUMMARY') {
      if (e.key === 'Enter') return e.preventDefault(), goLive();
      if (e.key === 'Escape') return e.preventDefault(), closePreview();
    }
    // Esc with nothing to close: scroll the list back to the slide on air (the button above the title).
    if (e.key === 'Escape' && !preview && !editing && live.title) return e.preventDefault(), recenter++;
    liveKey(e);
  }

  // Key names (Pag↓, Spazio, Invio…) and descriptions both go through t().
  const KEYS = [
    [t('In onda'), [
      [t('→  ↓  Pag↓  Spazio'), t('diapositiva successiva')],
      [t('←  ↑  Pag↑'), t('diapositiva precedente')],
      [t('Inizio  Fine'), t('prima / ultima diapositiva')],
      ['1  …  9', t('strofa 1 … 9 del canto')],
      ['R', t('ritornello (il prossimo)')],
      [t('B  oppure  .'), t('schermo vuoto (di nuovo: lo toglie)')],
      ['L', t('logo (di nuovo: lo toglie)')],
      ['Esc', t('porta la lista alla diapositiva in onda (se non c\'è altro da chiudere)')],
    ]],
    ['PDF', [
      ['+  /  -', t('ingrandisci / riduci')],
      ['0', t('pagina intera')],
      ['F', t('cambia adattamento: adatta, riempi, larghezza')],
      ['M', t('ritaglia i margini bianchi (di nuovo: li rimette)')],
      [t('Maiusc + frecce'), t('sposta la pagina ingrandita')],
      ['Alt O', t('apri un PDF o un video')],
    ]],
    ['Video', [
      [t('Spazio'), t('riproduci / pausa')],
      ['←  /  →', t('indietro / avanti di 5 secondi')],
      [t('Inizio'), t('torna al principio')],
    ]],
    [t('Cercare'), [
      ['Alt K', t('vai alla casella di ricerca')],
      ['Alt ←  /  Alt →', t('scheda precedente / successiva: Canti, Bibbia, File (anche Alt 1 … 3)')],
      ['↓  ↑', t('nei risultati: scegli il canto o il versetto')],
      [t('Invio'), t('mostra il canto scelto o il versetto scritto')],
    ]],
    [t('Anteprima'), [
      [t('Invio'), t("manda in onda l'anteprima")],
      ['Esc', t("chiudi l'anteprima")],
      ['Esc', t('svuota la ricerca ed esci dalla casella')],
    ]],
    [t('Canti'), [
      ['Alt E', t('modifica il canto in onda (o in anteprima)')],
      ['Alt S', t("nell'editor: salva")],
      ['Esc', t("nell'editor: chiudi (o «Resta» se chiede conferma)")],
    ]],
    [t('Altro'), [['Alt ,', t('impostazioni (Esc o di nuovo Alt , per chiudere)')], ['Alt ←  /  Alt →', t('nelle impostazioni: scheda precedente / successiva (anche Alt 1 … 8)')], ['Alt S', t('nelle impostazioni: salva (se il salvataggio automatico è spento)')], [t('?  oppure  F1'), t('questo elenco')]]],
  ];

  // Keys in KEYS are separated by two spaces; these words go between the chips, not in them.
  const JOIN = [t('oppure'), '/', '…'];

  const pages = (p) => `PDF · ${plural(p.slides.length, '{n} pagina', '{n} pagine')}`;
  let slide = $derived(live.slides[live.index]);
  let activeLogo = $derived(live.logos.find((l) => l.id === live.active_logo));
  let logoMenu = $state(false);
  let logoBox = $state();
  async function pickLogo(id) {
    logoMenu = false;
    await post('/api/logo', { active: id });
  }
  let pdf = $derived(livePdf());
  let pannable = $derived(!!pdf && pdfPannable());

  // Dragging a file over the window opens the File tab, which takes the drop (events from the core).
  const ondrag = (e) => e.detail && !settingsOpen && (tab = 'docs');

  // The preview of a PDF on air: drag moves the page, the wheel zooms about the pointer, a double click shows the
  // whole page again. Moves are sent at most once a frame.
  let dragging = $state(false);
  let queued = null;
  const sendSoon = (fn) => {
    if (!queued) requestAnimationFrame(() => (queued(), (queued = null)));
    queued = fn;
  };
  function grab(e) {
    if (!pannable || e.button !== 0 || e.target.closest('button')) return;
    const el = e.currentTarget, start = pdfFrame.current, x0 = e.clientX, y0 = e.clientY;
    el.setPointerCapture(e.pointerId);
    dragging = true;
    const move = (ev) => sendSoon(() => send({ cmd: 'pdf_view', ...panned(start, ev.clientX - x0, ev.clientY - y0) }));
    const up = () => {
      dragging = false;
      el.removeEventListener('pointermove', move);
      el.removeEventListener('pointerup', up);
      el.removeEventListener('pointercancel', up);
    };
    el.addEventListener('pointermove', move);
    el.addEventListener('pointerup', up);
    el.addEventListener('pointercancel', up);
  }
  // Not an onwheel attribute: the listener must be able to preventDefault (no page scroll while zooming).
  function wheel(el) {
    const on = (e) => {
      if (!pdf) return;
      e.preventDefault();
      const r = el.getBoundingClientRect();
      const k = Math.exp(-Math.max(-100, Math.min(100, e.deltaY)) / 400); // a notch ≈ ×1.28
      sendSoon(() => pdfZoom(k, e.clientX - r.left, e.clientY - r.top));
    };
    el.addEventListener('wheel', on, { passive: false });
    return () => el.removeEventListener('wheel', on);
  }
  const FIT_NAMES = [['fit', t('Adatta')], ['fill', t('Riempi')], ['width', t('Larghezza')]];

  let awayError = $state('');
  let awayBusy = $state(false);
  let awayConfirm = $state(false); // "discard" asks once more, in the dialog
  async function answerAway(keep) {
    if (!keep && !awayConfirm) return void (awayConfirm = true);
    [awayError, awayBusy, awayConfirm] = ['', true, false];
    awayError = (await post('/api/sync/away', { keep })).error ?? '';
    awayBusy = false;
  }
</script>

<svelte:window onkeydown={onkey} oncd-drag={ondrag} onpointerdown={(e) => (logoMenu &&= !!logoBox?.contains(e.target)) || newMenu && !newMenu.contains(e.target) && newMenu.removeAttribute('open')} />

<div class="app">
  <header>
    <div class="tabs">
      <button class:primary={tab === 'songs'} title="Alt 1" onclick={() => (tab = 'songs')}><Icon name="music" />{t('Canti')}</button>
      <button class:primary={tab === 'bible'} title="Alt 2" onclick={() => (tab = 'bible')}><Icon name="book" />{t('Bibbia')}</button>
      <button class:primary={tab === 'docs'} title="Alt 3" onclick={() => (tab = 'docs')}><Icon name="file" />{t('File')}</button>
    </div>
    {#if tab === 'songs'}
      <!-- One "Nuovo" menu instead of two header buttons; picking an item closes it. -->
      <details class="new" bind:this={newMenu}>
        <summary><Icon name="plus" />{t('Nuovo')}</summary>
        <div class="menu">
          <button onclick={() => (newMenu.removeAttribute('open'), edit(''))}><Icon name="music" />{t('Canto')}</button>
          <button onclick={() => (newMenu.removeAttribute('open'), edit('', '', true))}><Icon name="folder-plus" />{t('Raccolta')}</button>
        </div>
      </details>
    {:else if tab === 'docs'}
      <button class="open" onclick={() => docsPanel.pick()}><Icon name="folder" />{t('Apri file…')}<small>Alt O</small></button>
    {/if}
    <span class="grow"></span>
    <button class="gear" class:news={!!live.update.version} title={live.update.version ? t('Disponibile la {v}', { v: live.update.version }) : undefined} onclick={() => (settingsOpen = true)}><Icon name="gear" />{t('Impostazioni')}<small>Alt ,</small></button>
    <LiveStatus />
  </header>

  <div class="cols" style="grid-template-columns: minmax(200px, {widths.left}px) 6px minmax(340px, 1fr) 6px minmax(200px, {widths.right}px)">
    <section class="left">
      <!-- Both stay mounted, so switching tab keeps each one's search, picks and scroll. -->
      <div class="pane" hidden={tab !== 'songs'}><SongsPanel onedit={edit} onpick={editing ? (id) => edit(id) : null} onpreview={live.preview ? previewSong : null} onlive={songLive} current={editing?.id ?? preview?.song_id ?? ''} /></div>
      <div class="pane" hidden={tab !== 'bible'}><BiblePanel onpreview={live.preview ? previewVerse : null} onlive={verseLive} previewing={!!preview} /></div>
      <div class="pane" hidden={tab !== 'docs'}><DocsPanel bind:this={docsPanel} onshown={() => (previewSeq++, (preview = null))} onpreview={live.preview ? previewDoc : null} onlive={docLive} ondocs={docsLoaded} /></div>
    </section>

    <!-- Focusable separator = the WAI-ARIA window splitter pattern; Svelte's lint doesn't know it. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
    <div class="split" role="separator" aria-orientation="vertical" aria-label={t('Ridimensiona la colonna sinistra')} tabindex="0" onpointerdown={drag('left', 1)} onkeydown={nudge('left', 1)}></div>

    <section class="mid">
      {#if editing}
        <SongEditor
          id={editing.id} book={editing.book} newBook={editing.newBook} pending={!!pending} bind:dirty={editorDirty}
          onclose={() => ((editing = null), (pending = null))}
          onsaved={(id) => (editing = { ...editing, id, newBook: false })}
          ondiscard={() => ((editorDirty = false), (editing = pending), (pending = null))}
          onkeep={() => (pending = null)}
        />
      {:else if preview || live.slides.length}
        <!-- Preview and on air share one slide list, so going live doesn't move it. -->
        <div class="head">
          {#if preview}
            <div class="titles">
              <!-- Back to what is on air (song or chapter) = the same as Esc; just the badge when nothing is on air. -->
              {#if live.slides.length}
                <div class="backrow"><button class="back" title={live.title} onclick={closePreview}><Icon name="target" />{backText()}<small>Esc</small></button></div>
              {:else}
                <span class="badge"><Icon name="eye" />{t('ANTEPRIMA')}</span>
              {/if}
              <h1 title={preview.title}>{preview.title}</h1><span>{preview.kind === 'pdf' ? pages(preview) : preview.subtitle}</span></div>
          {:else}
            <div class="titles">
              <div class="backrow"><button class="back" title={live.title} onclick={() => recenter++}><Icon name="target" />{live.kind === 'pdf' ? t('Pagina in onda') : t('Slide in onda')}<small>Esc</small></button></div>
              <h1 title={live.title}>{live.title}</h1><span>{live.kind === 'pdf' ? pages(live) : live.subtitle}</span></div>
          {/if}
          {#if preview ? preview.kind === 'song' : live.kind === 'song' && live.song_id}
            <button class="edit" onclick={() => edit(preview ? preview.song_id : live.song_id)}><Icon name="pencil" />{t('Modifica')}<small>Alt E</small></button>
          {/if}
        </div>
        {#if !preview}
          <div class="progress" role="progressbar" aria-valuenow={Math.round(progress() * 100)} aria-valuemin="0" aria-valuemax="100"><i style:transform="scaleX({progress()})"></i></div>
        {/if}
        <div class="slides scrolls flush">{#key recenter}<SlideList pop={recenter > 0} item={preview} onpick={preview ? goLive : null} />{/key}</div>
        <div class="keys">
          {#if preview}
            <span>{t('Non è in onda: clic su una diapositiva o')} <kbd>{t('Invio')}</kbd> {t('per mandarla in onda')} · <kbd>Esc</kbd> {t('chiude')}</span>
          {:else if live.kind === 'pdf'}
            <span><kbd>←</kbd> <kbd>→</kbd> {t('pagina')}</span>
            <span><kbd>+</kbd> <kbd>-</kbd> {t('zoom')}</span>
          {:else if live.kind === 'video'}
            <span><kbd>{t('Spazio')}</kbd> {t('riproduci / pausa')}</span>
            <span><kbd>←</kbd> <kbd>→</kbd> {t('5 secondi')}</span>
          {:else}
            <span><kbd>↑</kbd> <kbd>↓</kbd> {t('diapositiva')}</span>
          {/if}
          <button class="all" onclick={() => (help = true)}><Icon name="keyboard" />{t('Tutti i tasti')} <kbd>?</kbd></button>
        </div>
      {:else}
        <div class="empty">{live.preview ? t('Scegli un canto, un versetto o un documento: lo vedrai qui in anteprima, prima di mandarlo in onda.') : t('Scegli un canto, un versetto o un documento: andrà in onda qui.')}</div>
      {/if}
    </section>

    <!-- Focusable separator = the WAI-ARIA window splitter pattern; Svelte's lint doesn't know it. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
    <div class="split" role="separator" aria-orientation="vertical" aria-label={t('Ridimensiona la colonna destra')} tabindex="0" onpointerdown={drag('right', -1)} onkeydown={nudge('right', -1)}></div>

    <section class="right">
      <div class="cap air">{t('IN ONDA')}</div>
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="preview" class:on={!live.blank} class:pan={pannable && !live.blank && !live.logo} class:dragging onpointerdown={grab} ondblclick={(e) => pdf && !e.target.closest('button') && pdfReset()} {@attach wheel}>
        <Screen theme={live.theme} text={slide?.text ?? ''} reference={slide?.reference ?? ''} blank={live.blank} logo={live.logo} logoArt={live.logos.find((l) => l.id === live.active_logo)} logoBg={live.logo_bg} {pdf} video={live.video} report />
        {#if pdf}
          <!-- Map-style zoom on the page itself; the % shows the whole page again. Drag (when zoomed) and wheel work too. -->
          <div class="zoom">
            <button onclick={pdfZoomOut} disabled={pdf.zoom <= 1} title="{t('Riduci')} (-)" aria-label={t('Riduci')}>−</button>
            <button class="pct" onclick={pdfReset} title="{t('Pagina intera')} (0)">{Math.round(pdf.zoom * 100)}%</button>
            <button onclick={pdfZoomIn} disabled={pdf.zoom >= 5} title="{t('Ingrandisci')} (+)" aria-label={t('Ingrandisci')}>+</button>
          </div>
        {/if}
      </div>
      {#if pdf}
        <div class="pdfbar">
          <div class="fits" role="radiogroup" aria-label={t('Adattamento della pagina')}>
            {#each FIT_NAMES as [id, name] (id)}
              <button role="radio" aria-checked={pdf.fit === id} class:primary={pdf.fit === id} title="F" onclick={() => pdfFit(id)}>{name}</button>
            {/each}
          </div>
          <button class="trim" class:on={pdf.trim} aria-pressed={pdf.trim} title="{t('Ritaglia margini')} (M)" onclick={pdfTrim}><Icon name="crop" />{t('Margini')}</button>
        </div>
      {/if}
      <VideoBar keys />
      <label class="theme">
        <span class="cap">{t('Tema')}</span>
        <select value={live.theme?.id ?? ''} onchange={(e) => send({ cmd: 'set_theme', id: e.currentTarget.value })}>
          {#each themes as t (t.id)}<option value={t.id}>{t.name}</option>{/each}
        </select>
      </label>
      <div class="btns">
        <button class:on={live.blank} onclick={() => send({ cmd: 'blank' })}><Icon name="screen-off" />{t('Schermo vuoto')}<small>B</small></button>
        <div class="logobtn" bind:this={logoBox}>
          <button class:on={live.logo} onclick={() => send({ cmd: 'logo' })}>
            {#if activeLogo}<img class="thumb" src={assetUrl(activeLogo.image)} alt="" />{:else}<Icon name="image" />{/if}Logo<small>L</small>
          </button>
          <button class="pick" aria-label={t('Scegli il logo')} title={t('Scegli il logo')} aria-expanded={logoMenu} onclick={() => (logoMenu = !logoMenu)}>▾</button>
          {#if logoMenu}
            <div class="menu">
              {#each live.logos as l (l.id)}
                <button class:on={l.id === live.active_logo} onclick={() => pickLogo(l.id)}><img class="thumb" src={assetUrl(l.image)} alt="" />{l.name}</button>
              {/each}
              <button class:on={!live.active_logo} onclick={() => pickLogo('')}><Icon name="x" />{t('Nessun logo')}</button>
            </div>
          {/if}
        </div>
      </div>
      {#if !live.remote_off}
      <div class="remote">
        <div class="qr" role="img" aria-label={t('Codice QR del telecomando')}>{@html qr}</div>
        <div>
          <b>{t('Telecomando')}</b>
          <p>{t('Inquadra con il telefono, stessa rete Wi‑Fi')}</p>
          <code>{#each remoteUrl.split(/(?<=\/)/) as part, i (i)}{part}<wbr />{/each}</code>
        </div>
      </div>
      {/if}
    </section>
  </div>
</div>

{#if settingsOpen}<Settings onclose={() => ((settingsOpen = false), loadThemes())} />{/if}

{#if live.sync.state === 'away' && !awayPrompt.later}
  <div class="veil">
    <div class="sheet away" role="alertdialog" aria-modal="true" aria-label={t('Questo PC è rimasto offline a lungo')}>
      <div class="sheet-head"><h2>{t('Questo PC è rimasto offline a lungo')}</h2></div>
      <p>{t('Ha modifiche mai inviate. Se le invii, un’altra modifica più recente fatta su un altro PC può essere sostituita dalla tua.')}</p>
      <h3>{plural(live.sync.away.length, '{n} modifica non inviata', '{n} modifiche non inviate')}</h3>
      <ul>
        {#each live.sync.away.slice(0, 30) as a, i (i)}<li>{a.kind === 'defaults' ? t(a.label) : a.label}{a.deleted ? ` (${t('eliminato')})` : ''}</li>{/each}
        {#if live.sync.away.length > 30}<li>{t('… e altre {n}', { n: live.sync.away.length - 30 })}</li>{/if}
      </ul>
      {#if awayError}<p class="error" role="alert">{awayError}</p>{/if}
      <div class="acts">
        <button class="primary" disabled={awayBusy} onclick={() => answerAway(true)}><Icon name="cloud-sync" />{t('Invia le mie modifiche')}</button>
        <button class:danger={awayConfirm} disabled={awayBusy} onclick={() => answerAway(false)}><Icon name="x" />{awayBusy ? t('Un momento…') : awayConfirm ? t('Sì, scarta {n} modifiche', { n: live.sync.away.length }) : t('Scarta e risincronizza')}</button>
        <button disabled={awayBusy} onclick={() => ((awayPrompt.later = true), (awayConfirm = false))}><Icon name="history" />{t('Decidi dopo')}</button>
      </div>
      <p class="hint">{t('Scarta: le modifiche non inviate vanno perse (prima si fa un backup, da Impostazioni → Backup); canti, temi e Bibbie vengono ricaricati dalla cartella. Schermo e documenti restano. Decidi dopo: la sincronizzazione resta in pausa; riapri questa domanda cliccando «Sincronizzazione in pausa» in alto.')}</p>
    </div>
  </div>
{/if}

{#if help}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="veil" onclick={() => (help = false)}>
    <div class="sheet" role="dialog" aria-modal="true" aria-label={t('Tasti rapidi')} tabindex="-1" onclick={(e) => e.stopPropagation()}>
      <div class="sheet-head"><h2>{t('Tasti rapidi')}</h2><button onclick={() => (help = false)}><Icon name="x" />{t('Chiudi')}<small>Esc</small></button></div>
      <div class="groups">
        {#each KEYS as [name, rows] (name)}
          <div class="kgroup">
            <h3>{name}</h3>
            <dl>{#each rows as [k, what] (k + what)}<dt>{#each k.split(/\s{2,}/) as key, i (i)}{#if JOIN.includes(key)}<span class="join">{key}</span>{:else}<kbd>{key}</kbd>{/if}{/each}</dt><dd>{what}</dd>{/each}</dl>
          </div>
        {/each}
      </div>
    </div>
  </div>
{/if}

<style>
  .app { height: 100vh; display: flex; flex-direction: column; }
  header { height: 64px; flex: none; display: flex; align-items: center; gap: 20px; padding: 0 20px; background: var(--panel); border-bottom: 1px solid var(--border); }
  .new { position: relative; }
  .new summary { list-style: none; height: 44px; padding: 0 14px; display: flex; align-items: center; gap: 0.45em; font-weight: 600; white-space: nowrap; color: var(--accent-ink); border: 1px solid var(--accent); border-radius: 10px; cursor: pointer; }
  .new summary::-webkit-details-marker { display: none; }
  .new summary:hover { background: var(--hover); }
  .new summary:focus-visible { outline: 3px solid var(--accent); outline-offset: 2px; }
  .new .menu { position: absolute; top: calc(100% + 6px); left: 0; z-index: 10; display: flex; flex-direction: column; gap: 4px; padding: 6px; min-width: 180px; background: var(--panel); border: 1px solid var(--border); border-radius: 12px; box-shadow: 0 8px 24px rgb(0 0 0 / 0.18); }
  .new .menu button { height: 44px; padding: 0 12px; justify-content: flex-start; font-weight: 600; border: 0; }
  /* Same slot and look as "Nuovo". */
  .open { height: 44px; padding: 0 14px; display: flex; align-items: center; gap: 0.45em; font-weight: 600; white-space: nowrap; color: var(--accent-ink); border-color: var(--accent); }
  .open small { font-weight: 500; font-size: 0.75rem; opacity: 0.8; }
  .tabs { display: flex; gap: 4px; padding: 4px; background: var(--chip); border-radius: 10px; }
  .tabs button { height: 40px; padding: 0 20px; border: 0; background: transparent; font-weight: 600; }
  .tabs button.primary { background: var(--accent); color: #fff; }
  .grow { flex: 1; }
  /* Narrow window: the header must not push the page sideways (the hint is also in the ? sheet). */
  @media (max-width: 1100px) { header { gap: 12px; } .gear small { display: none; } }
  .cols { flex: 1; min-height: 0; display: grid; }
  .split { cursor: col-resize; touch-action: none; background: var(--border); background-clip: content-box; padding: 0 2px; }
  .split:hover { background-color: var(--control-border); }
  .split:focus-visible, .split:active { background-color: var(--accent); outline: none; }
  section { padding: 16px; min-height: 0; display: flex; flex-direction: column; gap: 12px; }
  .left { background: var(--panel); }
  .right { background: var(--panel); overflow-y: auto; }
  /* Title and songbook wrap inside .titles; the edit button stays top right however long the title is. */
  .head { display: flex; align-items: flex-start; gap: 12px; }
  .titles { flex: 1; min-width: 0; display: flex; align-items: baseline; flex-wrap: wrap; gap: 4px 12px; }
  /* Two lines at most: a long title must not eat the slide list (full title on hover). */
  h1 { margin: 0; font-size: 1.5rem; overflow-wrap: anywhere; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; overflow: hidden; }
  .head span { color: var(--muted); }
  .head .edit { min-height: 40px; padding: 0 14px; font-weight: 600; flex: none; }
  section .progress { margin: -8px 0 -7px; }
  .slides { flex: 1; min-height: 0; overflow-y: auto; padding: 4px 6px 4px 4px; margin-left: -4px; }
  .head .edit { display: flex; align-items: center; gap: 8px; }
  .head .edit small, .sheet-head small, .gear small { font-weight: 500; font-size: 0.75rem; opacity: 0.8; }
  /* Own row above the preview's title; quiet, like a breadcrumb. */
  .head .backrow { flex-basis: 100%; }
  .head .back { min-height: 30px; padding: 0 8px; margin-left: -8px; display: inline-flex; align-items: center; gap: 6px; font-size: 0.85rem; font-weight: 600; color: var(--muted); border: 0; background: transparent; }
  .head .back:hover { color: var(--text); background: var(--hover); }
  .head .back small { font-weight: 500; font-size: 0.75rem; opacity: 0.8; }
  .head .badge { align-self: center; display: inline-flex; align-items: center; gap: 6px; padding: 2px 10px; border-radius: 999px; font-size: 0.75rem; font-weight: 700; letter-spacing: 0.04em; background: var(--accent); color: #fff; }
  .keys { display: flex; flex-wrap: wrap; align-items: center; gap: 6px 18px; color: var(--muted); font-size: 0.85rem; }
  kbd { font: inherit; font-weight: 700; font-size: 0.8rem; padding: 1px 6px; border: 1px solid var(--control-border); border-bottom-width: 2px; border-radius: 5px; color: var(--text); background: var(--panel); white-space: nowrap; }
  .keys .all { margin-left: auto; min-height: 32px; padding: 0 10px; font-size: 0.85rem; font-weight: 600; display: flex; align-items: center; gap: 6px; }
  .veil { position: fixed; inset: 0; z-index: 20; background: rgb(0 0 0 / 0.45); display: grid; place-items: center; padding: 24px; }
  .sheet { background: var(--panel); color: var(--text); border-radius: 14px; padding: 20px 24px; max-width: 940px; width: 100%; max-height: 100%; overflow-y: auto; display: flex; flex-direction: column; gap: 16px; }
  .away { max-width: 560px; }
  .away ul { margin: 0; padding-left: 20px; max-height: 30vh; overflow-y: auto; }
  .away h3, .away p { margin: 0; }
  .away .error { color: var(--live-ink); }
  .away .hint { color: var(--muted); font-size: 0.9rem; }
  .away .acts { display: flex; gap: 10px; flex-wrap: wrap; }
  .away .acts .danger { background: var(--live); color: #fff; border-color: var(--live); }
  .away .acts button { min-height: 44px; padding: 0 16px; font-weight: 600; display: flex; align-items: center; gap: 8px; }
  .sheet-head { display: flex; align-items: center; gap: 12px; }
  .sheet-head h2 { margin: 0; flex: 1; font-size: 1.3rem; }
  .sheet-head button { min-height: 44px; padding: 0 16px; font-weight: 600; display: flex; align-items: center; gap: 8px; }
  .groups { display: grid; grid-template-columns: repeat(auto-fit, minmax(300px, 1fr)); gap: 16px 28px; }
  .kgroup { display: flex; flex-direction: column; gap: 8px; }
  h3 { margin: 0; font-size: 0.8rem; letter-spacing: 0.04em; text-transform: uppercase; color: var(--muted); }
  dl { margin: 0; display: grid; grid-template-columns: 10rem 1fr; gap: 8px 14px; align-items: baseline; }
  dt { display: flex; flex-wrap: wrap; align-items: baseline; gap: 4px; }
  .join { color: var(--muted); font-size: 0.8rem; }
  dd { margin: 0; }
  .empty { margin: auto; padding: 0 16px; color: var(--muted); font-size: 1.1rem; text-align: center; }
  .cap { font-size: 0.75rem; font-weight: 700; color: var(--muted); letter-spacing: 0.04em; text-transform: uppercase; }
  .cap.air { color: var(--live-ink); }
  .preview { aspect-ratio: 16 / 9; flex: none; border-radius: 10px; overflow: hidden; outline: 1px solid var(--border); }
  .preview.on { outline: 3px solid var(--live); }
  .preview { position: relative; }
  .preview.pan { cursor: grab; touch-action: none; }
  .preview.pan.dragging { cursor: grabbing; }
  .theme { display: flex; flex-direction: column; gap: 6px; }
  /* Narrow column: Margini drops to its own line rather than squeezing the layout names. */
  .pdfbar { display: flex; flex-wrap: wrap; gap: 8px; }
  .fits { flex: 100 1 auto; display: grid; grid-template-columns: repeat(3, minmax(max-content, 1fr)); gap: 4px; padding: 4px; background: var(--chip); border-radius: 10px; }
  .fits button { border: 0; background: transparent; min-height: 36px; padding: 0 6px; font-weight: 600; }
  .fits button.primary { background: var(--accent); color: #fff; }
  .trim { flex: 1 0 auto; justify-content: center; min-height: 44px; display: flex; align-items: center; gap: 6px; padding: 0 12px; font-weight: 600; }
  .trim.on { background: var(--accent-soft); border-color: var(--accent); color: var(--accent-ink); }
  /* Floating over the preview, bottom right, like a map's zoom. */
  .zoom { position: absolute; right: 8px; bottom: 8px; display: flex; border-radius: 8px; overflow: hidden; box-shadow: 0 1px 4px rgb(0 0 0 / 0.35); }
  .zoom button { border: 0; border-radius: 0; min-width: 34px; height: 32px; padding: 0 6px; background: rgb(255 255 255 / 0.92); color: #111; font-weight: 700; font-size: 1.05rem; cursor: pointer; } /* lint-ok: fixed light chip over the preview in both themes */
  .zoom button + button { border-left: 1px solid rgb(0 0 0 / 0.12); }
  .zoom .pct { font-size: 0.8rem; font-variant-numeric: tabular-nums; min-width: 52px; }
  .zoom button:disabled { color: #999; cursor: default; } /* lint-ok */
  .gear.news::after { content: ''; position: absolute; top: 4px; right: 4px; width: 9px; height: 9px; border-radius: 50%; background: var(--live); }
  .gear { position: relative; height: 44px; display: flex; align-items: center; gap: 8px; padding: 0 14px; font-weight: 600; }
  .btns { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; }
  /* min-height, not height: in a very narrow column a label can still wrap, and the icon and key must fit. */
  .btns button { min-height: 88px; padding: 8px 6px; line-height: 1.15; font-size: 1.1rem; font-weight: 700; border-width: 2px; display: flex; flex-direction: column; align-items: center; justify-content: center; }
  .btns button :global(.icon) { width: 1.5em; height: 1.5em; margin-bottom: 2px; }
  .btns .thumb { width: 3.2em; height: 1.8em; object-fit: contain; background: #000; border-radius: 3px; margin-bottom: 2px; }
  .logobtn { position: relative; display: flex; }
  .logobtn > button:first-child { flex: 1; }
  .logobtn .pick { position: absolute; right: 4px; bottom: 4px; min-height: 0; width: 26px; height: 22px; padding: 0; border-width: 1px; font-size: 0.8rem; font-weight: 400; }
  .logobtn .menu { position: absolute; right: 0; bottom: 100%; z-index: 5; margin-bottom: 4px; min-width: 100%; display: flex; flex-direction: column; gap: 4px; padding: 6px; background: var(--bg); border: 1px solid var(--control-border); border-radius: 10px; box-shadow: 0 4px 16px rgb(0 0 0 / 0.4); }
  .logobtn .menu button { display: flex; flex-direction: row; align-items: center; justify-content: flex-start; gap: 8px; min-height: 40px; padding: 0 10px; font-size: 0.95rem; white-space: nowrap; }
  .logobtn .menu .thumb { width: 3.2em; height: 1.8em; margin: 0; }
  .btns small { font-weight: 500; font-size: 0.75rem; opacity: 0.8; }
  .remote { display: flex; gap: 14px; align-items: center; padding: 12px; border: 1px solid var(--border); border-radius: 12px; }
  .qr { width: 96px; flex: none; background: #fff; padding: 6px; border-radius: 6px; }
  /* The scalable SVG has no intrinsic size: make it fill the white box. */
  .qr :global(svg) { display: block; width: 100%; height: auto; }
  .remote p { margin: 4px 0; font-size: 0.8rem; color: var(--muted); }
  code { font: inherit; font-size: 0.8rem; font-weight: 600; overflow-wrap: break-word; }
</style>
