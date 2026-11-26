<script>
  import qrcode from 'qrcode-generator';
  import { live, send, api } from './live.svelte.js';
  import SongsPanel from './SongsPanel.svelte';
  import BiblePanel from './BiblePanel.svelte';
  import SlideList from './SlideList.svelte';
  import Screen from './Screen.svelte';
  import Settings from './Settings.svelte';
  import SongEditor from './SongEditor.svelte';

  let tab = $state('songs'); // songs | bible
  let settingsOpen = $state(false);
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

  // Themes for the live picker; reloaded when Settings closes.
  let themes = $state([]);
  const loadThemes = () => api('/api/settings').then((r) => (themes = r.settings?.themes ?? []));
  loadThemes();

  // Column widths, draggable and remembered. The left column has its own width per tab (the Bible pickers need more room).
  const defaults = { songs: 400, bible: 520, right: 380 };
  let widths = $state({ ...defaults, ...stored() });
  function stored() {
    try { return JSON.parse(localStorage.getItem('churchdisplay-widths') ?? '{}'); } catch { return {}; }
  }
  function save() {
    try { localStorage.setItem('churchdisplay-widths', JSON.stringify(widths)); } catch {}
  }
  const MIN = 260;
  /** Resize `key` by `dir` × the pointer/keyboard delta, always leaving the middle column ≥ 340px. */
  function resize(key, dir, from, delta) {
    const other = key === 'right' ? widths[tab] : widths.right;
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
  let remoteUrl = $state('');
  let qr = $state('');
  api('/api/info').then((i) => {
    remoteUrl = `http://${i.ip}:${location.port || i.port}/#/remote`;
    const code = qrcode(0, 'M');
    code.addData(remoteUrl);
    code.make();
    qr = code.createSvgTag({ cellSize: 4, margin: 0, scalable: true });
  });

  function onkey(e) {
    if (settingsOpen) return; // the overlay handles its own keys
    if ((e.ctrlKey || e.metaKey) && e.key === 'k') {
      document.querySelector('[data-search]')?.focus();
      return e.preventDefault();
    }
    if (['INPUT', 'SELECT', 'TEXTAREA'].includes(e.target.tagName)) return;
    if (['ArrowDown', 'ArrowRight', 'PageDown', ' '].includes(e.key)) send({ cmd: 'next' });
    else if (['ArrowUp', 'ArrowLeft', 'PageUp'].includes(e.key)) send({ cmd: 'prev' });
    else if (e.key === 'b') send({ cmd: 'blank' });
    else if (e.key === 'l') send({ cmd: 'logo' });
    else return;
    e.preventDefault();
  }

  let slide = $derived(live.slides[live.index]);
  let after = $derived(live.slides[live.index + 1]);
</script>

<svelte:window onkeydown={onkey} />

<div class="app">
  <header>
    <b class="brand">ChurchDisplay</b>
    <div class="tabs">
      <button class:primary={tab === 'songs'} onclick={() => (tab = 'songs')}>Canti</button>
      <button class:primary={tab === 'bible'} onclick={() => (tab = 'bible')}>Bibbia</button>
    </div>
    {#if tab === 'songs'}
      <button class="new" onclick={() => edit('')}>+ Nuovo canto</button>
      <button class="new" onclick={() => edit('', '', true)}>+ Nuova raccolta</button>
    {/if}
    <span class="grow"></span>
    <button class="gear" onclick={() => (settingsOpen = true)} aria-label="Impostazioni">
      <svg aria-hidden="true" viewBox="0 0 24 24"><circle cx="12" cy="12" r="3" /><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z" /></svg>
      Impostazioni
    </button>
    <span class="status"><i class="dot" class:ok={live.connected}></i>{live.connected ? `${live.phones} ${live.phones === 1 ? 'telefono' : 'telefoni'} connessi` : 'core non raggiungibile'}</span>
  </header>

  <div class="cols" style="grid-template-columns: {widths[tab]}px 6px minmax(0, 1fr) 6px {widths.right}px">
    <section class="left">
      {#if tab === 'songs'}<SongsPanel onedit={edit} onpick={editing ? (id) => edit(id) : null} current={editing?.id ?? ''} />{:else}<BiblePanel />{/if}
    </section>

    <div class="split" role="separator" aria-orientation="vertical" aria-label="Ridimensiona la colonna sinistra" tabindex="0" onpointerdown={drag(tab, 1)} onkeydown={nudge(tab, 1)}></div>

    <section class="mid">
      {#if editing}
        <SongEditor
          id={editing.id} book={editing.book} newBook={editing.newBook} pending={!!pending} bind:dirty={editorDirty}
          onclose={() => ((editing = null), (pending = null))}
          onsaved={(id) => (editing = { ...editing, id, newBook: false })}
          ondiscard={() => ((editorDirty = false), (editing = pending), (pending = null))}
          onkeep={() => (pending = null)}
        />
      {:else if live.slides.length}
        <div class="head">
          <h1>{live.title}</h1>
          <span>{live.subtitle}</span>
          {#if live.kind === 'song' && live.song_id}
            <span class="grow"></span>
            <button class="edit" onclick={() => edit(live.song_id)}>Modifica canto</button>
          {/if}
        </div>
        <div class="slides scrolls"><SlideList /></div>
        <div class="keys"><span>↑ ↓ diapositiva</span><span>B schermo nero</span><span>L logo</span><span>Ctrl K cerca</span></div>
      {:else}
        <div class="empty">Scegli un canto o un versetto: andrà in onda qui.</div>
      {/if}
    </section>

    <div class="split" role="separator" aria-orientation="vertical" aria-label="Ridimensiona la colonna destra" tabindex="0" onpointerdown={drag('right', -1)} onkeydown={nudge('right', -1)}></div>

    <section class="right">
      <div class="cap air">IN ONDA</div>
      <div class="preview" class:on={!live.blank}>
        <Screen theme={live.theme} text={slide?.text ?? ''} reference={slide?.reference ?? ''} blank={live.blank} logo={live.logo} />
      </div>
      <div class="cap">Successiva</div>
      <div class="preview next"><Screen theme={live.theme} text={after?.text ?? ''} reference={after?.reference ?? ''} /></div>
      <label class="theme">
        <span class="cap">Tema</span>
        <select value={live.theme?.id ?? ''} onchange={(e) => send({ cmd: 'set_theme', id: e.currentTarget.value })}>
          {#each themes as t (t.id)}<option value={t.id}>{t.name}</option>{/each}
        </select>
      </label>
      <div class="btns">
        <button class="dark" class:on={live.blank} onclick={() => send({ cmd: 'blank' })}>Schermo nero<small>B</small></button>
        <button class:on={live.logo} onclick={() => send({ cmd: 'logo' })}>Logo<small>L</small></button>
      </div>
      <span class="grow"></span>
      <div class="remote">
        <div class="qr" role="img" aria-label="Codice QR del telecomando">{@html qr}</div>
        <div>
          <b>Telecomando</b>
          <p>Inquadra con il telefono, stessa rete Wi‑Fi</p>
          <code>{remoteUrl}</code>
        </div>
      </div>
    </section>
  </div>
</div>

{#if settingsOpen}<Settings onclose={() => ((settingsOpen = false), loadThemes())} />{/if}

<style>
  .app { height: 100vh; display: flex; flex-direction: column; }
  header { height: 64px; flex: none; display: flex; align-items: center; gap: 20px; padding: 0 20px; background: var(--panel); border-bottom: 1px solid var(--border); }
  .brand { font-size: 1.1rem; }
  .new { height: 44px; padding: 0 14px; font-weight: 600; white-space: nowrap; color: var(--accent-ink); border-color: var(--accent); }
  .tabs { display: flex; gap: 4px; padding: 4px; background: var(--chip); border-radius: 10px; }
  .tabs button { height: 40px; padding: 0 20px; border: 0; background: transparent; font-weight: 600; }
  .tabs button.primary { background: var(--accent); color: #fff; }
  .grow { flex: 1; }
  .status { display: flex; align-items: center; gap: 8px; color: var(--muted); font-size: 0.9rem; }
  .dot { width: 10px; height: 10px; border-radius: 50%; background: var(--live); }
  .dot.ok { background: var(--ok); }
  .cols { flex: 1; min-height: 0; display: grid; }
  .split { cursor: col-resize; touch-action: none; background: var(--control-border); background-clip: content-box; padding: 0 2px; }
  .split:hover, .split:focus-visible { background-color: var(--accent); outline: none; }
  section { padding: 16px; min-height: 0; display: flex; flex-direction: column; gap: 12px; }
  .left { background: var(--panel); }
  .right { background: var(--panel); overflow-y: auto; }
  .head { display: flex; align-items: baseline; flex-wrap: wrap; gap: 4px 12px; }
  h1 { margin: 0; font-size: 1.5rem; }
  .head span { color: var(--muted); }
  .head .edit { min-height: 40px; padding: 0 14px; font-weight: 600; flex: none; }
  .slides { flex: 1; min-height: 0; overflow-y: auto; padding: 4px 10px 4px 4px; }
  .keys { display: flex; gap: 18px; color: var(--muted); font-size: 0.85rem; }
  .empty { margin: auto; color: var(--muted); font-size: 1.1rem; }
  .cap { font-size: 0.8rem; font-weight: 700; color: var(--muted); letter-spacing: 0.04em; }
  .cap.air { color: var(--live-ink); }
  .preview { aspect-ratio: 16 / 9; flex: none; border-radius: 10px; overflow: hidden; outline: 1px solid var(--border); }
  .preview.on { outline: 3px solid var(--live); }
  .preview.next { width: 60%; }
  .theme { display: flex; flex-direction: column; gap: 6px; }
  .gear { height: 44px; display: flex; align-items: center; gap: 8px; padding: 0 14px; font-weight: 600; }
  .gear svg { width: 20px; height: 20px; fill: none; stroke: currentColor; stroke-width: 2; stroke-linecap: round; stroke-linejoin: round; }
  .btns { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; }
  .btns button { height: 72px; font-size: 1.1rem; font-weight: 700; border-width: 2px; display: flex; flex-direction: column; align-items: center; justify-content: center; }
  .btns small { font-weight: 500; font-size: 0.75rem; opacity: 0.8; }
  .remote { display: flex; gap: 14px; align-items: center; padding: 12px; border: 1px solid var(--border); border-radius: 12px; }
  .qr { width: 96px; flex: none; background: #fff; padding: 6px; border-radius: 6px; }
  .remote p { margin: 4px 0; font-size: 0.8rem; color: var(--muted); }
  code { font-size: 0.75rem; overflow-wrap: anywhere; }
</style>
