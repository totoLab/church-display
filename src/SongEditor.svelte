<script>
  import Icon from './Icon.svelte';
  import { t, locale } from './i18n.js';
  import { untrack } from 'svelte';
  import { api, post, send, live } from './live.svelte.js';
  import BookPicker from './BookPicker.svelte';
  import Screen from './Screen.svelte';
  import { prefs } from './prefs.svelte.js';

  // Song editor + history, shown in the operator's middle column (the song list stays visible on the left).
  // `id` = '' for a new song, in songbook `book` (or a new songbook if `newBook`).
  // Saving is explicit: every save is a new entry in the song's history (and, later, in sync). A PC can turn on
  // autosave (Settings → Generale): then it also saves by itself a moment after typing stops.
  // `dirty` tells the operator whether opening another song needs a confirmation; `pending` = it asked for one.
  let {
    id = '', book = '', newBook = false, pending = false, dirty = $bindable(false),
    onclose = () => {}, onsaved = () => {}, ondiscard = () => {}, onkeep = () => {},
  } = $props();

  const blank = (b) => ({ id: '', title: '', book: b, number: null, sections: [{ label: 'S1', text: '' }] });
  let song = $state(null);
  let saved = $state(''); // last saved version, to spot unsaved changes
  let history = $state([]);
  let deleted = $state(false);
  let books = $state([]);
  let tab = $state('edit'); // edit | history
  let pick = $state(0); // history entry shown on the right
  let status = $state(''); // '', 'saving', 'saved', 'restored', a notice, or an error
  let notice = ''; // status to show once the next song is open (after a copy)
  let ask = $state(''); // '', 'delete', 'close': inline confirmations
  let autoNum = $state(false); // new song: keep the number on "next free" until the user types one
  let startNew = $state(false);
  let copyBook = $state('');
  let areas = $state([]);

  const loadBooks = () => api('/api/songbooks').then((b) => (books = b));
  $effect(() => {
    live.library;
    untrack(loadBooks);
  });

  // Open whatever the operator picked. After a save the id changes to the one just saved: nothing to reload.
  $effect(() => {
    const [i, b, nb] = [id, book, newBook];
    untrack(() => open(i, b, nb));
  });
  function open(i, b, nb) {
    if (i && song?.id === i) return;
    tab = 'edit';
    ask = '';
    status = notice;
    notice = '';
    startNew = nb;
    copyBook = '';
    if (i) return load(i);
    song = blank(nb ? '' : b);
    saved = JSON.stringify(song);
    history = [];
    deleted = false;
    autoNum = true;
  }

  let server = ''; // the song as the core last gave this editor (load or own save): anything else came from elsewhere
  async function load(sid) {
    const r = await api(`/api/songs/${encodeURIComponent(sid)}`);
    if (r.error) return (status = r.error);
    server = JSON.stringify(r.song ?? null);
    history = r.history;
    deleted = !r.song;
    // A deleted song opens on its last version, ready to be restored.
    const cur = { ...(r.song ?? r.history.find((h) => h.song)?.song) };
    cur.number ||= null; // unnumbered: empty field, not "0"
    song = structuredClone(cur);
    saved = JSON.stringify(cur);
    autoNum = false;
    pick = 0;
  }

  // Changed or deleted elsewhere (sync, a restore, another window): reload it; with edits not saved yet, say so instead
  // (saving then puts this version in its place; the other one stays in history).
  $effect(() => {
    live.library;
    untrack(async () => {
      const sid = song?.id;
      if (!sid || status === 'saving') return;
      const r = await api(`/api/songs/${encodeURIComponent(sid)}`);
      if (r.error || song?.id !== sid || status === 'saving' || JSON.stringify(r.song ?? null) === server) return;
      if (isDirty) status = t(ELSEWHERE);
      else load(sid);
    });
  });

  // A new song only counts as changed once something is typed (the auto-filled number and songbook don't count).
  let isDirty = $derived(
    !!song && !deleted && (song.id ? JSON.stringify(song) !== saved : !!(song.title.trim() || song.sections.some((s) => s.text.trim()))),
  );
  $effect(() => {
    dirty = isDirty;
    if (isDirty && (status === 'saved' || status === 'restored')) status = '';
  });

  // ---- song numbers: next free one in the songbook, and clashes ----
  let others = $state([]); // songs in the chosen songbook
  $effect(() => {
    const b = song?.book?.trim();
    live.library;
    if (!b) return void (others = []);
    const t = setTimeout(() => api('/api/songs', { book: b, limit: 2000 }).then((r) => song?.book?.trim() === b && (others = r)), 150);
    return () => clearTimeout(t);
  });
  const nextFree = (list, self) => Math.max(0, ...list.filter((s) => s.id !== self).map((s) => s.number)) + 1;
  let next = $derived(nextFree(others, song?.id));
  let clash = $derived(song?.number ? others.find((s) => s.id !== song.id && s.number === Number(song.number)) : null);
  $effect(() => {
    if (autoNum && song && !song.id) song.number = next;
  });

  const clean = () => ({ ...$state.snapshot(song), number: Math.max(0, Math.floor(Number(song.number) || 0)) });

  async function save() {
    if (!song || deleted || !isDirty || status === 'saving') return;
    status = 'saving';
    const r = await post('/api/songs', clean());
    if (r.error) return (status = r.error);
    if (!song.id) song.id = r.id; // so `open` sees it is already loaded
    startNew = false;
    await load(r.id);
    status = 'saved';
    onsaved(r.id);
  }

  // ---- autosave ----
  // Unlike save() it doesn't reload the song afterwards: the text being typed keeps its cursor. It waits for a title
  // and a songbook, so a half-filled new song isn't flagged with an error.
  let inflight = Promise.resolve();
  let failedAt = ''; // the version a save was refused for: not retried until something changes
  const ready = () => !!(song.title.trim() && song.book?.trim());
  $effect(() => {
    if (!prefs.songAutosave || !isDirty || !ready() || status === 'saving') return;
    if (JSON.stringify(song) === failedAt) return; // (also what restarts the wait on every edit)
    const timer = setTimeout(autosave, 2000);
    return () => clearTimeout(timer);
  });
  function autosave() {
    if (!song || deleted || !isDirty || status === 'saving') return inflight;
    return (inflight = (async () => {
      const snap = $state.snapshot(song);
      status = 'saving';
      const r = await post('/api/songs', clean());
      if (r.error) return void ((failedAt = JSON.stringify(snap)), (status = r.error));
      song.id = snap.id = r.id;
      server = JSON.stringify(r);
      saved = JSON.stringify(snap); // what was typed meanwhile still counts as a change
      autoNum = startNew = false;
      api(`/api/songs/${encodeURIComponent(r.id)}`).then((h) => h.history && song?.id === r.id && (history = h.history));
      status = 'saved';
      onsaved(r.id);
    })());
  }
  // With autosave on, leaving or opening another song saves instead of asking. False if it couldn't.
  async function flush() {
    await inflight;
    if (isDirty && ready()) await autosave();
    return !isDirty;
  }
  $effect(() => {
    if (pending && prefs.songAutosave) untrack(flush).then((ok) => ok && ondiscard());
  });

  const COPIED = 'Copia creata in «{book}»: ora stai modificando la copia'; // i18n-keys
  const ELSEWHERE = 'Questo canto è stato cambiato altrove. Salvando, la tua versione prende il suo posto (quella resta nella cronologia).'; // i18n-keys
  async function copyTo() {
    const b = copyBook.trim();
    if (!b) return;
    const list = await api('/api/songs', { book: b, limit: 2000 });
    const r = await post('/api/songs', { ...clean(), id: '', book: b, number: nextFree(list, '') });
    if (r.error) return (status = r.error);
    notice = t(COPIED, { book: b });
    onsaved(r.id);
  }

  async function remove() {
    ask = '';
    const r = await post(`/api/songs/${encodeURIComponent(song.id)}/delete`, {});
    if (r.error) return (status = r.error);
    await load(song.id);
    status = '';
  }

  async function restore(hlc) {
    const r = await post(`/api/songs/${encodeURIComponent(song.id)}/restore`, { hlc });
    if (r.error) return (status = r.error);
    await load(song.id);
    tab = 'edit';
    status = 'restored';
  }

  async function close() {
    if (isDirty && prefs.songAutosave && ask !== 'close' && (await flush())) return onclose();
    if (isDirty && ask !== 'close') return (ask = 'close');
    onclose();
  }

  // ---- sections ----
  const nextVerse = () => 'S' + (song.sections.filter((s) => /^S\d+$/.test(s.label)).length + 1);
  function add(label, at = song.sections.length, text = '') {
    song.sections.splice(at, 0, { label, text });
    setTimeout(() => areas[at]?.focus());
  }
  function move(i, d) {
    const [s] = song.sections.splice(i, 1);
    song.sections.splice(i + d, 0, s);
  }
  const rows = (t) => Math.max(3, t.split('\n').length + 1);

  // ---- paste the whole song: a blank line starts a new slide ----
  let pasting = $state(false);
  let pasted = $state('');
  // A block whose first line is just a heading ("Rit.", "Coro", "2.", "Strofa 2"...) uses it as the label.
  const CHORUS = /^(rit(ornello)?|coro|chorus|refrain)\s*[.:]?$/i;
  const VERSE = /^((strofa|verse)\s*)?\d+\s*[.:)]?$/i;
  function split(text) {
    let n = 0;
    return text.replace(/\r\n?/g, '\n').split(/\n\s*\n/).map((b) => b.split('\n').map((l) => l.trim())).map((lines) => {
      while (lines.length && !lines[0]) lines.shift();
      const head = lines[0] ?? '';
      if (lines.length > 1 && CHORUS.test(head)) return { label: 'Rit.', text: lines.slice(1).join('\n').trim() };
      if (lines.length > 1 && VERSE.test(head)) lines.shift();
      return { label: 'S' + ++n, text: lines.join('\n').trim() };
    }).filter((x) => x.text);
  }
  let parts = $derived(split(pasted));
  let empty = $derived(song?.sections.every((x) => !x.text.trim()));
  function usePasted(append) {
    if (!parts.length) return;
    if (append) {
      // Keep numbering on from the verses already there.
      let n = song.sections.filter((x) => /^S\d+$/.test(x.label)).length;
      song.sections.push(...parts.map((x) => ({ ...x, label: x.label === 'Rit.' ? x.label : 'S' + ++n })));
    } else song.sections = parts;
    pasting = false;
    pasted = '';
  }

  // ---- slides too long for the screen ----
  // Each slide is drawn on a hidden miniature of the projector with the theme on air; the projector shrinks long
  // text to fit, so a slide whose text ends up small (or doesn't fit at all) gets a warning.
  let fits = $state([]);
  const tooSmall = (f) => f < 5.5 * ((live.theme?.size ?? 100) / 100); // cqh: about 60px on a 1080 screen
  // Split at the blank line nearest the middle, or else at the middle line.
  function halve(i) {
    const lines = song.sections[i].text.split('\n');
    const mid = lines.length / 2;
    const blanks = lines.map((l, j) => (l.trim() ? -1 : j)).filter((j) => j > 0);
    const at = blanks.length ? blanks.reduce((a, b) => (Math.abs(b - mid) < Math.abs(a - mid) ? b : a)) : Math.ceil(mid);
    const [a, b] = [lines.slice(0, at), lines.slice(at)].map((x) => x.join('\n').trim());
    song.sections[i].text = a;
    song.sections.splice(i + 1, 0, { label: song.sections[i].label, text: b });
  }

  // ---- history ----
  const when = (hlc) => new Date(Number(hlc.slice(0, 13))).toLocaleString(locale, { dateStyle: 'medium', timeStyle: 'short' });
  let shown = $derived(history[pick]);

  function onkey(e) {
    if (e.defaultPrevented) return; // a search box or the help sheet already used it
    if (e.key === 'Escape') {
      if (pending) return onkeep();
      if (ask) return (ask = ''); // Esc on a confirmation means "no / Resta", never "discard"
      return close();
    }
    if ((e.ctrlKey || e.metaKey) && e.key === 's') {
      e.preventDefault();
      save();
    }
  }
  const messages = { saving: t('Salvataggio…'), saved: t('Salvato'), restored: t('Versione ripristinata') };
  let isError = $derived(status && !messages[status] && !status.startsWith(t(COPIED).split('{book}')[0]));
</script>

<svelte:window onkeydown={onkey} />

<div class="ed" aria-label={t('Modifica canto')}>
  <div class="top">
    <h1>{t(song?.id ? 'Modifica canto' : 'Nuovo canto')}</h1>
    {#if song?.id}
      <div class="tabs">
        <button class:primary={tab === 'edit'} onclick={() => (tab = 'edit')}><Icon name="text" />{t('Testo')}</button>
        <button class:primary={tab === 'history'} onclick={() => (tab = 'history')}><Icon name="history" />{t('Cronologia')}{#if history.length}<span class="badge">{history.length}</span>{/if}</button>
      </div>
    {/if}
  </div>

  {#if !song}
    <p class="empty">{status || t('Caricamento…')}</p>
  {:else if tab === 'edit'}
    <div class="page scrolls flush">
      {#if deleted}
        <div class="banner">
          <span>{t("Questo canto è stato eliminato. Qui sotto c'è l'ultima versione.")}</span>
          <button class="primary" onclick={() => restore(history.find((h) => h.song).hlc)}><Icon name="undo" />{t('Ripristina il canto')}</button>
        </div>
      {/if}
      <fieldset class="meta" disabled={deleted}>
        <label class="title">{t('Titolo')}<input bind:value={song.title} placeholder={t('Titolo del canto')} /></label>
        <div class="field">
          <span>{t(song.id ? 'Raccolta (cambiala per spostare il canto)' : 'Raccolta')}</span>
          {#key song.id + startNew}<BookPicker bind:value={song.book} {books} {startNew} />{/key}
        </div>
        <label class="num">{t('Numero')}
          <input type="number" min="0" bind:value={song.number} oninput={() => (autoNum = false)} placeholder={t('nessuno')} />
        </label>
      </fieldset>
      {#if song.book?.trim()}
        {#if clash}
          <p class="warn">{t('Il numero {n} in «{book}» è già di «{title}».', { n: song.number, book: song.book, title: clash.title })} <button onclick={() => (song.number = next)}>{t('Usa {n}', { n: next })}</button></p>
        {:else if song.id ? !song.number : Number(song.number) !== next}
          <p class="hint">{t('Primo numero libero in «{book}»: {n}', { book: song.book, n: next })} <button class="link" onclick={() => (song.number = next)}>{t('usa {n}', { n: next })}</button></p>
        {/if}
      {/if}
      <p class="hint">{t('Ogni riquadro è una diapositiva. Il ritornello va ripetuto dove si canta (usa «Copia»).')}</p>

      <fieldset class="sections" disabled={deleted}>
        {#each song.sections as s, i (s)}
          <div class="sec">
            <div class="bar">
              <input class="label" bind:value={s.label} aria-label={t('Etichetta della diapositiva {n}', { n: i + 1 })} placeholder="S{i + 1}" />
              <button aria-label={t('Sposta su')} disabled={i === 0} onclick={() => move(i, -1)}><Icon name="arrow-up" /></button>
              <button aria-label={t('Sposta giù')} disabled={i === song.sections.length - 1} onclick={() => move(i, 1)}><Icon name="arrow-down" /></button>
              <span class="grow"></span>
              <button class="quiet" onclick={() => add(s.label, i + 1, s.text)}><Icon name="copy" />{t('Copia')}</button>
              <button class="quiet" aria-label={t('Togli la diapositiva {n}', { n: i + 1 })} disabled={song.sections.length === 1} onclick={() => song.sections.splice(i, 1)}><Icon name="trash" />{t('Togli')}</button>
            </div>
            <textarea bind:this={areas[i]} bind:value={s.text} rows={rows(s.text)} aria-label={t('Testo della diapositiva {n}', { n: i + 1 })}></textarea>
            {#if s.text.trim() && tooSmall(fits[i] ?? 99)}
              <p class="warn long">
                {t(fits[i] ? 'Troppo lungo: sullo schermo il testo diventa piccolo.' : 'Troppo lungo: non entra nello schermo.')}
                {#if s.text.trim().includes('\n')}<button onclick={() => halve(i)}><Icon name="scissors" />{t('Dividi in due')}</button>{/if}
              </p>
            {/if}
            <div class="measure" aria-hidden="true"><Screen theme={live.theme} text={s.text} reference="—" bind:fit={fits[i]} /></div>
          </div>
        {/each}
        <div class="adds">
          <button onclick={() => add(nextVerse())}><Icon name="plus" />{t('Strofa')}</button>
          <button onclick={() => add('Rit.')}><Icon name="plus" />{t('Ritornello')}</button>
          {#if !pasting}<button onclick={() => (pasting = true)}><Icon name="clipboard" />{t('Incolla tutto il testo')}</button>{/if}
        </div>
        {#if pasting}
          <div class="paste">
            <b>{t('Incolla qui tutto il testo del canto')}</b>
            <span class="hint">{t("Una riga vuota separa una diapositiva dall'altra. Una riga con solo «Rit.» (o «Coro») segna il ritornello.")}</span>
            <textarea bind:value={pasted} rows="10" aria-label={t('Testo intero del canto')} placeholder={t('Prima strofa…\n\nRit.\nRitornello…\n\nSeconda strofa…')}></textarea>
            <div class="row">
              {#if empty}
                <button class="primary" disabled={!parts.length} onclick={() => usePasted(false)}>{t('Crea {n} diapositive', { n: parts.length || '' })}</button>
              {:else}
                <button class="primary" disabled={!parts.length} onclick={() => usePasted(false)}>{t('Sostituisci il testo ({n})', { n: parts.length })}</button>
                <button disabled={!parts.length} onclick={() => usePasted(true)}>{t('Aggiungi in fondo ({n})', { n: parts.length })}</button>
              {/if}
              <button onclick={() => ((pasting = false), (pasted = ''))}>{t('Annulla')}</button>
            </div>
          </div>
        {/if}
      </fieldset>

      {#if song.id && !deleted}
        <div class="more">
          <div class="field">
            <span>{t("Copia in un'altra raccolta")}</span>
            <div class="row">
              <div class="grow">{#key song.id}<BookPicker bind:value={copyBook} books={books.filter((b) => b.name !== song.book)} label={t('Raccolta della copia')} />{/key}</div>
              <button disabled={!copyBook.trim() || isDirty} onclick={copyTo}><Icon name="copy" />{t('Crea copia')}</button>
            </div>
            {#if isDirty}<small class="hint">{t('Salva prima le modifiche.')}</small>{/if}
          </div>
          <div class="row">
            {#if ask === 'delete'}
              <span>{t('Eliminare «{title}»? Si può ripristinare da «Canti eliminati».', { title: song.title })}</span>
              <button class="on" onclick={remove}><Icon name="trash" />{t('Sì, elimina')}</button>
              <button onclick={() => (ask = '')}>{t('No')}</button>
            {:else}
              <button onclick={() => (ask = 'delete')}><Icon name="trash" />{t('Elimina canto')}</button>
            {/if}
          </div>
        </div>
      {/if}
    </div>
  {:else}
    <div class="hist">
      <aside class="scrolls">
        {#each history as h, i (h.hlc)}
          <button class="item" class:cur={i === pick} onclick={() => (pick = i)}>
            <b>{when(h.hlc)}</b>
            <small>{i === 0 ? t('Attuale') + ' · ' : ''}{h.song ? h.song.title : t('Eliminato')} · {t(h.mine ? 'questo PC' : 'altro PC')}</small>
          </button>
        {/each}
      </aside>
      <div class="version scrolls">
        {#if shown}
          <div class="vhead">
            <b>{shown.song ? shown.song.title : t('Canto eliminato')}</b>
            {#if shown.song}<small>{shown.song.book}{shown.song.number ? ` · ${shown.song.number}` : ''}</small>{/if}
          </div>
          {#if pick > 0 && shown.song}
            <button class="primary" onclick={() => restore(shown.hlc)}><Icon name="undo" />{t('Ripristina questa versione')}</button>
            <p class="hint">{t('Ripristinare crea una nuova versione: la cronologia non si perde.')}</p>
          {:else if pick === 0}<p class="hint">{t('Questa è la versione attuale.')}</p>{/if}
          {#each shown.song?.sections ?? [] as s, i (i)}
            <div class="ro"><span class="tag">{s.label}</span><span class="text">{s.text}</span></div>
          {/each}
        {/if}
      </div>
    </div>
  {/if}

  <div class="foot">
    {#if pending || ask === 'close'}
      <span class="warn">{t('Modifiche non salvate.')}</span>
      <span class="grow"></span>
      <button class="on" onclick={pending ? ondiscard : onclose}>{t('Esci senza salvare')}</button>
      <button onclick={pending ? onkeep : () => (ask = '')}>{t('Resta')}</button>
    {:else}
      <span class="status" class:err={isError}>{messages[status] ?? status}</span>
      <!-- Only for the song on air: puts the saved version on screen, staying on the slide already showing (a typo fix
           mid-service). Showing a song is the song list's job, not the editor's. -->
      {#if song?.id && live.kind === 'song' && live.song_id === song.id && !isDirty && !deleted}
        <button title={t('Mette sullo schermo la versione salvata')} onclick={() => send({ cmd: 'show_song', id: song.id, keep: true })}><Icon name="refresh" />{t('Aggiorna')}</button>
      {/if}
      <button onclick={close}><Icon name="x" />{t('Chiudi')}</button>
      {#if !deleted}<button class="primary" disabled={!isDirty || status === 'saving'} onclick={save}><Icon name="check" />{t('Salva')}<small>Ctrl S</small></button>{/if}
    {/if}
  </div>
</div>

<style>
  .ed { flex: 1; min-height: 0; display: flex; flex-direction: column; gap: 12px; container-type: inline-size; }
  .top { display: flex; align-items: center; gap: 16px; flex-wrap: wrap; }
  h1 { margin: 0; font-size: 1.5rem; }
  button:disabled { opacity: 0.45; cursor: default; }
  .tabs { display: flex; gap: 4px; padding: 4px; background: var(--chip); border-radius: 10px; }
  .tabs button { height: 36px; padding: 0 14px; border: 0; background: transparent; font-weight: 600; }
  .tabs button.primary { background: var(--accent); color: #fff; }
  .badge { min-width: 1.5em; padding: 0 0.4em; border-radius: 999px; background: var(--chip); color: var(--muted); font-size: 0.75rem; line-height: 1.5; font-variant-numeric: tabular-nums; }
  .primary .badge { background: rgb(255 255 255 / 0.25); color: #fff; }
  .grow { flex: 1; min-width: 0; }
  .status { flex: 1 1 0; min-width: 0; color: var(--muted); font-size: 0.9rem; }
  .status.err, .warn { color: var(--live-ink); font-weight: 600; }
  .empty { margin: auto; color: var(--muted); }

  .page { flex: 1; min-height: 0; overflow-y: auto; padding: 2px 6px 8px 4px; margin-left: -4px; display: flex; flex-direction: column; gap: 12px; }
  fieldset { border: 0; padding: 0; margin: 0; min-width: 0; }
  .meta { display: grid; grid-template-columns: minmax(0, 1fr) 120px; gap: 12px; }
  .meta .title { grid-column: 1 / -1; }
  .meta input { font-size: 1.05rem; font-weight: 500; }
  label, .field { display: flex; flex-direction: column; gap: 6px; font-weight: 600; font-size: 0.9rem; }
  .hint { color: var(--muted); margin: 0; font-size: 0.9rem; }
  .warn { margin: 0; }
  .warn button, .more button, .banner button, .adds button { min-height: 44px; padding: 0 16px; font-weight: 600; }
  .warn button { margin-left: 8px; min-height: 36px; }
  .hint .link { border: 0; background: none; padding: 0; min-height: 0; color: var(--accent-ink); text-decoration: underline; font-weight: 600; }
  .sections { display: flex; flex-direction: column; gap: 12px; }
  .sec { background: var(--panel); border: 1px solid var(--border); border-radius: 12px; padding: 10px; display: flex; flex-direction: column; gap: 8px; }
  .bar { display: flex; gap: 6px; align-items: center; }
  .bar button { min-height: 36px; padding: 0 12px; }
  /* Copia/Togli appear only on the slide being hovered or edited: the bar repeats on every slide. */
  .sec:not(:hover, :focus-within) .quiet { visibility: hidden; }
  @media (hover: none) { .sec .quiet { visibility: visible; } }
  .label { width: 90px; height: 36px; font-weight: 700; border-width: 1px; border-color: var(--control-border); }
  textarea { font: inherit; font-size: 1.05rem; line-height: 1.45; color: var(--text); background: var(--panel); border: 2px solid var(--control-border); border-radius: 10px; padding: 10px 12px; resize: vertical; width: 100%; }
  textarea:focus-visible { outline: none; border-color: var(--accent); }
  .long { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; font-size: 0.9rem; }
  .long button { margin-left: 0; }
  /* Hidden 16:9 miniature of the projector, only to measure how big the text ends up (all sizes are in cqh). */
  .measure { position: absolute; left: -10000px; top: 0; width: 640px; height: 360px; visibility: hidden; pointer-events: none; }
  .paste { display: flex; flex-direction: column; gap: 8px; padding: 12px; border: 2px dashed var(--control-border); border-radius: 12px; }
  .paste button { min-height: 44px; padding: 0 16px; font-weight: 600; }
  .adds, .row { display: flex; gap: 10px; align-items: center; flex-wrap: wrap; }
  .banner { display: flex; align-items: center; gap: 12px; flex-wrap: wrap; padding: 14px; border-radius: 12px; background: var(--live-bg); color: var(--live-ink); font-weight: 600; }
  .more { display: flex; flex-direction: column; gap: 16px; padding-top: 14px; border-top: 1px solid var(--border); }

  .foot { flex: none; display: flex; align-items: center; gap: 10px; flex-wrap: wrap; padding-top: 12px; border-top: 1px solid var(--border); }
  .foot button { flex: none; min-height: 44px; padding: 0 18px; font-weight: 600; display: flex; align-items: center; gap: 8px; }
  .foot small { font-weight: 500; font-size: 0.75rem; opacity: 0.8; }

  .hist { flex: 1; min-height: 0; display: grid; grid-template-columns: minmax(180px, 240px) minmax(0, 1fr); gap: 12px; }
  aside { overflow-y: auto; display: flex; flex-direction: column; gap: 6px; padding: 2px 10px 2px 2px; }
  .item { display: flex; flex-direction: column; align-items: flex-start; gap: 2px; padding: 10px 12px; text-align: left; }
  .item.cur { border: 2px solid var(--accent); background: var(--accent-soft); padding: 9px 11px; }
  .item small { color: var(--muted); }
  .version { overflow-y: auto; display: flex; flex-direction: column; gap: 10px; padding: 2px 10px 2px 2px; }
  .version > button { align-self: flex-start; min-height: 44px; padding: 0 16px; font-weight: 600; }
  .vhead { display: flex; flex-direction: column; }
  .vhead b { font-size: 1.3rem; }
  .vhead small { color: var(--muted); }
  .ro { display: flex; flex-direction: column; gap: 6px; padding: 12px 14px; background: var(--panel); border: 1px solid var(--border); border-radius: 12px; }
  .tag { align-self: flex-start; font-size: 0.8rem; font-weight: 700; padding: 2px 8px; border-radius: 6px; background: var(--chip); }
  .text { white-space: pre-line; line-height: 1.45; }
  /* Narrow middle column: versions list on top, the chosen version below. */
  @container (max-width: 560px) {
    .hist { grid-template-columns: minmax(0, 1fr); grid-template-rows: auto minmax(0, 1fr); }
    aside { max-height: 180px; }
  }
</style>
