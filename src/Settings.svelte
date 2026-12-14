<script>
  import Icon from './Icon.svelte';
  import Scope from './Scope.svelte';
  import { bookColor } from './bookColor.js';
  import LiveStatus from './LiveStatus.svelte';
  import { t, tError, locale, plural, choice, setLang } from './i18n.js';
  import { api, post, live, syncText, syncShown, syncNow, assetUrl, isMod } from './live.svelte.js';
  import { prefs, setPref } from './prefs.svelte.js';
  import Screen, { DEFAULT } from './Screen.svelte';
  import Import from './Import.svelte';
  import History from './History.svelte';
  import { fitImage } from './image.js';
  import { untrack } from 'svelte';

  // Settings screen. Every change is saved at once (no Save button to forget) and what is on air follows, unless this
  // PC turned autosave off (Generale): then changes wait for Salva (Alt S) and leaving asks first.
  let { onclose = () => {} } = $props();

  let s = $state(null); // the whole settings object, as the core keeps it
  let monitors = $state([]);
  let machine = $state(''); // this PC's id in the sync folder (the log shows other PCs by its first 4 characters)
  let books = $state([]);
  // A language change reloads the app: it leaves the open tab in sessionStorage so we come back to it (see Operator).
  const REOPEN = 'churchdisplay-reopen';
  // Opens on the last tab used on this PC (Generale the first time).
  const LAST_TAB = 'churchdisplay-settings-tab';
  // The nav, in order: id, icon, label (a language change reloads the app, so the labels are read once).
  const NAV = [['general', 'gear', t('Generale')], ['themes', 'palette', t('Temi')], ['defaults', 'list', t('Tema per contenuto')], ['logos', 'image', t('Loghi')], ['output', 'monitor', t('Schermo')], ['sync', 'refresh', t('Sincronizza')], ['import', 'download', t('Importa')], ['backups', 'archive', t('Backup')], ['history', 'history', t('Cronologia')]];
  const TABS = NAV.map(([id]) => id);
  let tab = $state([take(REOPEN), (() => { try { return localStorage.getItem(LAST_TAB); } catch { return null; } })()].find((t) => TABS.includes(t)) || TABS[0]);
  $effect(() => { try { localStorage.setItem(LAST_TAB, tab); } catch {} });
  function take(key) {
    try { const v = sessionStorage.getItem(key); sessionStorage.removeItem(key); return v; } catch { return null; }
  }
  let cur = $state(''); // theme being edited
  let status = $state(''); // '', 'unsaved' (autosave off), 'saving', 'saved', or an error
  let confirmDelete = $state(false);

  // What the core had when this screen last loaded or saved. Saves send it along, so the core applies only what was
  // changed here and keeps what sync brought in meanwhile.
  let base = null;
  function adopt(settings) {
    s = settings;
    base = $state.snapshot(s);
    if (!s.themes.some((t) => t.id === cur)) cur = s.default_theme;
  }
  api('/api/settings').then((r) => {
    monitors = r.monitors;
    machine = r.machine;
    adopt(r.settings);
  });
  api('/api/songbooks').then((b) => (books = b));
  // Only the list: re-adopting the settings here would drop edits not yet saved.
  // The spin lasts at least 0.6 s: the answer is near-instant and a flicker reads as "nothing happened".
  let refreshing = $state(false);
  async function refreshMonitors() {
    refreshing = true;
    const [r] = await Promise.all([api('/api/settings'), new Promise((ok) => setTimeout(ok, 600))]).finally(() => (refreshing = false));
    monitors = r.monitors;
  }

  // Every change calls save(): debounced, or with autosave off just marked as waiting for Salva.
  let timer;
  let fromTab = ''; // the tab of the last change
  let failedTab = $state(''); // the tab whose save failed: its nav entry gets the red dot
  function save() {
    fromTab = tab;
    clearTimeout(timer);
    if (!prefs.settingsAutosave) return void (status = 'unsaved');
    status = 'saving';
    timer = setTimeout(commit, 300);
  }
  async function commit() {
    clearTimeout(timer);
    status = 'saving';
    const [snap, from] = [$state.snapshot(s), base];
    base = snap;
    const r = await post('/api/settings', { settings: snap, base: from });
    if (r.error) {
      status = r.error;
      failedTab = fromTab;
      adopt((await api('/api/settings')).settings); // show what is really saved
      return false;
    }
    status = 'saved';
    failedTab = '';
    return true;
  }
  // Salva / Alt S. Also run before anything that would lose changes still waiting (leaving, a language reload).
  const saveNow = () => (status === 'unsaved' ? commit() : Promise.resolve(true));
  async function discard() {
    adopt((await api('/api/settings')).settings);
    status = '';
    askLeave = false;
  }
  // Leaving with changes not saved asks Salva ed esci / Esci senza salvare / Resta.
  let askLeave = $state(false);
  function leave() {
    if (status === 'unsaved') return void (askLeave = true);
    onclose();
  }
  function setAutosave(on) {
    setPref('settingsAutosave', on);
    if (on) saveNow(); // nothing should stay waiting for a button that is gone
  }

  // Sync brought in changes (the core bumps `library`): show them, unless this screen has edits not saved yet.
  const unsaved = () => status === 'saving' || status === 'unsaved' || JSON.stringify($state.snapshot(s)) !== JSON.stringify(base);
  $effect(() => {
    live.library;
    untrack(async () => {
      if (!s) return;
      const r = await api('/api/settings');
      if (!unsaved() && JSON.stringify(r.settings) !== JSON.stringify(base)) adopt(r.settings);
      // Lists fetched once would go stale, and «Ripristina» on one restores over what changed meanwhile.
      if (versions) versions = (await api(`/api/themes/${encodeURIComponent(cur)}/history`)).filter((v) => v.theme);
      if (deleted) deleted = await api('/api/themes/deleted');
      books = await api('/api/songbooks');
    });
  });

  // ---- history: every saved version of a theme, and deleted themes, can be brought back (as a new version) ----
  let versions = $state(null); // versions of the current theme while "Cronologia" is open
  let deleted = $state(null); // deleted themes while that list is open
  const when = (hlc) => new Date(Number(hlc.slice(0, 13))).toLocaleString(locale, { dateStyle: 'medium', timeStyle: 'medium' });
  async function showVersions() {
    versions = versions ? null : (await api(`/api/themes/${encodeURIComponent(cur)}/history`)).filter((v) => v.theme);
  }
  async function showDeleted() {
    deleted = deleted ? null : await api('/api/themes/deleted');
  }
  async function restore(id, hlc) {
    clearTimeout(timer); // the restored version replaces whatever was still waiting to be saved
    const r = await post(`/api/themes/${encodeURIComponent(id)}/restore`, { hlc });
    if (r.error) return (status = r.error);
    adopt(r);
    cur = id;
    versions = deleted = null;
    status = t('Versione ripristinata');
  }

  let theme = $derived(s?.themes.find((t) => t.id === cur));
  // A message that isn't the saving indicator or a success is an error: it turns red and marks the tab.
  let failed = $derived(!!status && !['unsaved', 'saving', 'saved', t('Versione ripristinata')].includes(status));
  // Themes saved before the text effects existed lack those fields until the core fills them in; read with a fallback.
  const v = (k) => theme[k] ?? DEFAULT[k];
  const set = (k, val) => ((theme[k] = val), save());
  // The theme editor's sub-tabs, and what each one's "Ripristina predefiniti" puts back. Images stay: a reset
  // shouldn't throw away a picture someone chose.
  let sub = $state('text');
  const GROUPS = {
    text: ['font', 'weight', 'size', 'color', 'italic', 'uppercase'],
    shadow: ['outline', 'outline_color', 'shadow', 'shadow_color', 'shadow_opacity', 'shadow_blur', 'shadow_distance'],
    layout: ['align', 'valign', 'line_height', 'letter_spacing', 'band', 'band_color', 'band_opacity'],
    bg: ['bg_color', 'blur', 'brightness', 'tint', 'tint_strength'],
    ref: ['ref_show', 'ref_position', 'ref_align', 'ref_size'],
    transition: ['transition', 'transition_ms'],
  };
  function resetGroup() {
    for (const k of GROUPS[sub]) theme[k] = DEFAULT[k];
    save();
  }
  // Colours already used by any theme: offered in the colour picker (Chromium shows them as swatches).
  const COLORS = ['color', 'outline_color', 'shadow_color', 'band_color', 'bg_color', 'tint'];
  let recent = $derived(s ? [...new Set(s.themes.flatMap((th) => COLORS.map((k) => th[k]).filter(Boolean)))].slice(0, 16) : []);
  function setHex(e, k) {
    const x = '#' + e.currentTarget.value.trim().replace(/^#/, '');
    if (/^#[0-9a-f]{6}$/i.test(x)) set(k, x.toLowerCase());
    e.currentTarget.value = v(k);
  }
  function setNum(e, k, min, max, scale) {
    const n = Math.round(Math.min(max, Math.max(min, +e.currentTarget.value * scale)));
    if (e.currentTarget.value !== '' && Number.isFinite(n)) set(k, n);
    e.currentTarget.value = v(k) / scale;
  }
  // Preview column width, draggable like the operator's columns and remembered on this PC. null = the default.
  const PV_KEY = 'churchdisplay-settings-preview';
  let pvw = $state((() => { try { return +localStorage.getItem(PV_KEY) || null; } catch { return null; } })());
  const keepPvw = () => { try { localStorage.setItem(PV_KEY, pvw); } catch {} };
  // Between 300px and whatever leaves the editor 420px.
  function resizePv(split, w) {
    pvw = Math.round(Math.max(300, Math.min(w, split.parentElement.clientWidth - 6 - 420)));
  }
  function dragPv(e) {
    const el = e.currentTarget;
    el.setPointerCapture(e.pointerId);
    const x0 = e.clientX, w0 = el.nextElementSibling.offsetWidth;
    const move = (ev) => resizePv(el, w0 - (ev.clientX - x0));
    const up = () => (el.removeEventListener('pointermove', move), el.removeEventListener('pointerup', up), keepPvw());
    el.addEventListener('pointermove', move);
    el.addEventListener('pointerup', up);
  }
  function nudgePv(e) {
    const d = { ArrowLeft: 16, ArrowRight: -16 }[e.key];
    if (!d) return;
    e.preventDefault();
    e.stopPropagation();
    resizePv(e.currentTarget, e.currentTarget.nextElementSibling.offsetWidth + d);
    keepPvw();
  }
  let menuOpen = $state(false); // the theme's Azioni menu
  let pv = $state('text'); // preview sample: text | logo | ref
  let big = $state(false); // preview filling the window
  const SAMPLES = [t('Testo di prova sullo schermo\nseconda riga, per vedere il tema'), t("Un'altra diapositiva\nper provare la transizione")];
  let demo = $state(0); // "Prova" flips the preview between two slides, so the transition can be seen
  // The preview animates only while "Prova" plays. Its transitions are global (the projector needs that), so an always-
  // animated preview would fade out first whenever the tab or Settings closes, holding the old tab on screen.
  let trying = $state(false);
  let tryTimer;
  function tryTransition() {
    trying = true;
    demo = 1 - demo;
    clearTimeout(tryTimer);
    tryTimer = setTimeout(() => (trying = false), v('transition_ms') + 100);
  }

  const newId = () => 't' + Date.now().toString(36);
  function addTheme(from) {
    const th = { ...(from ?? s.themes.find((x) => x.id === s.default_theme)), id: newId(), name: from ? t('{name} (copia)', { name: from.name }) : t('Nuovo tema') };
    if (!from) Object.assign(th, { bg_image: '', blur: 0, brightness: 100, tint_strength: 0 });
    s.themes.push(th);
    cur = th.id;
    save();
  }
  // Deleting shows a toast with Ripristina for a few seconds; the theme also stays in Temi eliminati.
  let toast = $state(null);
  let toastTimer;
  function removeTheme() {
    toast = { theme: $state.snapshot(theme), at: s.themes.indexOf(theme) };
    s.themes = s.themes.filter((t) => t.id !== cur);
    cur = s.themes[0].id;
    confirmDelete = false;
    save();
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => (toast = null), 8000);
  }
  async function undoDelete() {
    const { theme: th, at } = toast;
    toast = null;
    // Not saved yet: just put it back. Otherwise bring it back from the history like Temi eliminati does.
    // ponytail: 'saving' also covers a POST already in flight; putting it back still works (the next save diffs it
    // in as an addition), it just leaves a delete + re-add in the history. Track the in-flight request if that matters.
    if (status === 'saving' || status === 'unsaved') return s.themes.splice(at, 0, th), (cur = th.id), save();
    const d = (await api('/api/themes/deleted')).find((x) => x.theme.id === th.id);
    if (d) restore(d.theme.id, d.hlc);
  }

  let uploadError = $state('');
  async function upload(e, field) {
    const file = e.currentTarget.files?.[0];
    e.currentTarget.value = '';
    if (!file) return;
    uploadError = '';
    const r = await post('/api/assets', await fitImage(file));
    if (r.error) return (uploadError = r.error);
    theme[field] = r.hash;
    save();
  }

  async function addLogo(e) {
    const file = e.currentTarget.files?.[0];
    e.currentTarget.value = '';
    if (!file) return;
    uploadError = '';
    const r = await post('/api/assets', await fitImage(file));
    if (r.error) return (uploadError = r.error);
    const l = { id: `l${Date.now()}`, name: file.name.replace(/\.[^.]+$/, ''), image: r.hash, full: false, plain: true };
    s.logos.push(l);
    curLogo = l.id;
    save();
  }
  async function changeLogoImage(e) {
    const file = e.currentTarget.files?.[0];
    e.currentTarget.value = '';
    if (!file || !activeLogo) return;
    uploadError = '';
    const r = await post('/api/assets', file);
    if (r.error) return (uploadError = r.error);
    activeLogo.image = r.hash;
    save();
  }
  // Settings only edits the list; which logo is active is picked live, from the Logo button (operator window or phone).
  let curLogo = $state('');
  let activeLogo = $derived(s?.logos.find((l) => l.id === curLogo) ?? s?.logos[0]);
  let defaultTheme = $derived(s?.themes.find((x) => x.id === s.default_theme));
  // Never touches the logo in use (picked from the operator or a phone, maybe since this screen opened): deleting it
  // leaves the Logo button on black or the background until the list has it again, as when sync removes it.
  function removeLogo(id) {
    s.logos = s.logos.filter((l) => l.id !== id);
    save();
  }

  const usage = (id) =>
    [id === s.default_theme && t('predefinito'), id === s.bible_theme && t('Bibbia'), id === s.pdf_theme && t('File'), ...Object.entries(s.book_themes).filter(([, v]) => v === id).map(([k]) => k)]
      .filter(Boolean)
      .join(', ');

  // The folder dialog opens on this PC's screen (the core shows it), so it also works from a packaged build.
  let syncError = $state('');
  async function pickFolder() {
    syncError = '';
    const r = await post('/api/sync/pick', {});
    if (r.error) syncError = r.error;
  }

  // Backups: this PC's local copies of the library; restoring saves one's content as new edits (and syncs).
  let askUpdate = $state(false);
  let updateError = $state('');
  let checking = $state(false);
  let checkResult = $state('');
  async function checkUpdate() {
    checking = true;
    checkResult = '';
    const r = await post('/api/update/check', {});
    checkResult = r.error ?? (r.found ? '' : t('Hai già l’ultima versione.'));
    checking = false;
  }
  async function installUpdate() {
    updateError = '';
    if (!(await saveNow())) return; // the restart would drop edits still waiting
    updateError = (await post('/api/update/install', {})).error ?? '';
  }

  let bk = $state({ keep: 10, dir: '', list: [] });
  let bkError = $state('');
  let bkDone = $state('');
  let askRestore = $state('');
  $effect(() => {
    if (tab !== 'backups') return;
    live.sync.busy; // reload when a backup (also the daily one) finishes
    api('/api/backups').then((b) => (bk = b));
  });
  async function bkCall(url, body) {
    bkError = bkDone = '';
    const r = await post(url, body);
    if (r.error) bkError = tError(r.error);
    return r;
  }
  let logMsg = $state('');
  async function copyLog() {
    const l = await api('/api/log');
    try {
      await navigator.clipboard.writeText(l.text || '');
      logMsg = l.text ? t('Registro copiato: incollalo in un messaggio.') : t('Il registro è vuoto.');
    } catch {
      logMsg = t('Non riesco a copiare. Il file è in: {dir}', { dir: l.dir });
    }
  }
  async function openLog() {
    const r = await post('/api/log/open', {});
    logMsg = r.error ? tError(r.error) : '';
  }
  async function backupNow() {
    const r = await bkCall('/api/backups', {});
    if (!r.error) bk = r;
  }
  async function setKeep(e) {
    const r = await bkCall('/api/backups/keep', { n: Math.round(+e.currentTarget.value) || 10 });
    if (!r.error) bk = r;
  }
  async function restoreBackup(name) {
    askRestore = '';
    const r = await bkCall(`/api/backups/${encodeURIComponent(name)}/restore`, {});
    if (!r.error) bkDone = t('Backup ripristinato: {songs} canti, {themes} temi, {bibles} Bibbie cambiati.', r);
    api('/api/backups').then((b) => (bk = b));
  }
  const KINDS = { auto: 'Automatico', manual: 'Manuale', restore: 'Prima di un ripristino', update: 'Prima di un aggiornamento' }; // i18n-keys
  const stamp = (at) => new Date(at.slice(0, 10) + 'T' + at.slice(11, 13) + ':' + at.slice(13, 15) + ':' + at.slice(15, 17)).toLocaleString(locale, { dateStyle: 'medium', timeStyle: 'short' });
  const mb = (n) => (n / 1048576).toLocaleString(locale, { maximumFractionDigits: 1 }) + ' MB';

  // Sync log: what each round sent and brought in since the app started. Reloaded after every round.
  let log = $state([]);
  $effect(() => {
    if (tab !== 'sync') return;
    live.sync.last, live.sync.message;
    api('/api/sync/log').then((l) => (log = l));
  });
  // Whole phrases, not "Canto" + "nuovo": the word order and agreement differ between languages.
  const TAGS = {
    'song new': 'Canto nuovo', 'song edit': 'Canto modificato', 'song deleted': 'Canto eliminato', // i18n-keys
    'theme new': 'Tema nuovo', 'theme edit': 'Tema modificato', 'theme deleted': 'Tema eliminato', // i18n-keys
    'bibles deleted': 'Bibbia eliminata', bibles: 'Bibbia salvata', bible: 'Bibbia in uso', defaults: 'Modificato', // i18n-keys
  };
  const tag = (a) => t(TAGS[`${a.kind} ${a.action}`] ?? TAGS[a.kind] ?? `${a.kind} ${a.action}`);
  const summary = (r) =>
    [r.applied.length + r.more && plural(r.applied.length + r.more, '{n} modifica ricevuta', '{n} modifiche ricevute'), r.pushed && plural(r.pushed, '{n} inviata', '{n} inviate')]
      .filter(Boolean)
      .join(' · ');

  function setBookColor(name, c) {
    if (c) s.book_colors[name] = c;
    else delete s.book_colors[name];
    save();
  }

  function setBook(name, id) {
    if (id) s.book_themes[name] = id;
    else delete s.book_themes[name];
    save();
  }

  // Alt 1…9 picks a tab, Alt ← / → steps through them (not in a field, where Option ← → jumps by word on a Mac).
  function onkey(e) {
    const mod = isMod(e);
    if (e.key === 'Escape' && (big || menuOpen || confirmDelete || askLeave)) return e.preventDefault(), (big = menuOpen = confirmDelete = askLeave = false);
    if (e.key === 'Escape' || (mod && e.key === ',')) return e.preventDefault(), leave();
    if (!mod) return;
    if (e.key === 's') return e.preventDefault(), saveNow();
    const n = TABS[+e.key - 1];
    if (n) return e.preventDefault(), (tab = n);
    if (['INPUT', 'SELECT', 'TEXTAREA'].includes(e.target.tagName)) return;
    const step = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
    if (step) e.preventDefault(), (tab = TABS[(TABS.indexOf(tab) + step + TABS.length) % TABS.length]);
  }
</script>

<!-- Capture: runs before the song editor underneath, which then sees defaultPrevented and leaves Esc / Alt S alone. -->
<svelte:window onkeydowncapture={onkey} onpointerdown={(e) => menuOpen && !e.target.closest('.menu') && (menuOpen = false)} />

{#snippet slider(label, k, min, max, step, unit = '', scale = 1)}
  <div class="f">
    <label for="f-{k}">{label}</label>
    <input type="range" aria-label={label} {min} {max} {step} value={v(k)} oninput={(e) => set(k, +e.currentTarget.value)} />
    <span class="num"><input id="f-{k}" type="number" min={min / scale} max={max / scale} step={step / scale} value={v(k) / scale} onchange={(e) => setNum(e, k, min, max, scale)} />{unit}</span>
  </div>
{/snippet}
{#snippet color(label, k)}
  <div class="f">
    <label for="f-{k}">{label}</label>
    <span class="clr">
      <input id="f-{k}" type="color" list="recent-colors" value={v(k)} oninput={(e) => set(k, e.currentTarget.value)} />
      <input class="hex" aria-label={label} maxlength="7" spellcheck="false" value={v(k)} onchange={(e) => setHex(e, k)} />
    </span>
  </div>
{/snippet}
{#snippet pick(label, k, opts)}
  <div class="f"><label for="f-{k}">{label}</label><select id="f-{k}" value={v(k)} onchange={(e) => set(k, e.currentTarget.value)}>{#each opts as [val, text] (val)}<option value={val}>{text}</option>{/each}</select></div>
{/snippet}
{#snippet check(label, k)}
  <label class="chk"><input type="checkbox" checked={v(k)} onchange={(e) => set(k, e.currentTarget.checked)} />{label}</label>
{/snippet}
{#snippet image(k, choose, change, remove)}
  <div class="img">
    {#if theme[k]}<img src={assetUrl(theme[k])} alt="" />{:else}<span class="noimg"><Icon name="image" /></span>{/if}
    <label class="file"><Icon name="image" />{theme[k] ? change : choose}<input type="file" accept="image/png,image/jpeg,image/webp,image/gif" onchange={(e) => upload(e, k)} /></label>
    {#if theme[k]}<button onclick={() => set(k, '')}><Icon name="x" />{remove}</button>{/if}
  </div>
{/snippet}

<div class="overlay" role="dialog" aria-modal="true" aria-label={t('Impostazioni')}>
  <header>
    <button class="back" aria-label={t('Indietro')} title={t('Indietro') + ' (Esc)'} onclick={leave}><Icon name="arrow-left" /></button>
    <b>{t('Impostazioni')}</b>
    <span class="grow"></span>
    {#if askLeave}
      <span class="status warn">{t('Modifiche non salvate.')}</span>
      <button class="primary" onclick={async () => (await saveNow()) && onclose()}><Icon name="check" />{t('Salva ed esci')}</button>
      <button class="on" onclick={onclose}>{t('Esci senza salvare')}</button>
      <button onclick={() => (askLeave = false)}>{t('Resta')}</button>
    {:else}
      <span class="status" class:err={failed} class:warn={status === 'unsaved'}>
        {status === 'unsaved' ? t('Modifiche non salvate.') : status === 'saving' ? t('Salvataggio…') : status === 'saved' ? t('Salvato') : status}
      </span>
      {#if !prefs.settingsAutosave}
        {#if status === 'unsaved'}<button onclick={discard}><Icon name="undo" />{t('Annulla modifiche')}</button>{/if}
        <button class="primary" disabled={status !== 'unsaved'} onclick={saveNow}><Icon name="check" />{t('Salva')}<small>Alt S</small></button>
      {/if}
    {/if}
    <LiveStatus />
  </header>

  <div class="body">
  <nav>
    {#each NAV as [id, icon, label], i (id)}
      <button class:cur={tab === id} class:dot={failed && failedTab === id} aria-current={tab === id ? 'page' : undefined} onclick={() => (tab = id)}><Icon name={icon} /><span>{label}</span><small>Alt {i + 1}</small></button>
    {/each}
    <small class="app-version">ChurchDisplay {__APP_VERSION__}</small>
    {#if live.update.version}
      <div class="update">
        {#if live.update.progress != null}
          <span>{t('Scarico la {v}… {n}%', { v: live.update.version, n: live.update.progress })}</span>
          <progress max="100" value={live.update.progress}></progress>
        {:else if askUpdate}
          <p>{t('L’app si riavvia e lo schermo si spegne per qualche secondo. Non farlo durante il culto.')}</p>
          {#if live.update.notes}<p class="notes">{live.update.notes}</p>{/if}
          <button class="primary" disabled={!!live.sync.busy} onclick={installUpdate}><Icon name="download" />{t('Aggiorna e riavvia')}</button>
          <button onclick={() => (askUpdate = false)}>{t('No')}</button>
        {:else}
          <span>{t('Disponibile la {v}', { v: live.update.version })}</span>
          <button class="primary" onclick={() => (askUpdate = true)}><Icon name="download" />{t('Aggiorna e riavvia')}</button>
        {/if}
        {#if updateError}<p class="error">{updateError}</p>{/if}
      </div>
    {/if}
  </nav>

  <div class="content">
  {#if !s}
    <p class="empty">{t('Caricamento…')}</p>
  {:else if tab === 'themes'}
    <datalist id="recent-colors">{#each recent as c (c)}<option value={c}></option>{/each}</datalist>
    <div class="themes" style:grid-template-columns="minmax(420px, 1fr) 6px {pvw ? `minmax(300px, ${pvw}px)` : 'clamp(340px, 28vw, 460px)'}">
      <div class="main">
        <h3 class="first">{t('Temi')}<Scope who="sync" /></h3>
        <div class="strip">
          {#each s.themes as th (th.id)}
            <button class="card" class:cur={th.id === cur} aria-pressed={th.id === cur} onclick={() => ((cur = th.id), (confirmDelete = false), (versions = null))}>
              <span class="mini"><Screen theme={th} /></span>
              <b>{th.name}</b><small>{usage(th.id) || '\u00a0'}</small>
            </button>
          {/each}
          <button class="card add" onclick={() => addTheme()}><Icon name="plus" />{t('Nuovo tema')}</button>
          <button class="plain" aria-expanded={!!deleted} onclick={showDeleted}><Icon name="trash" />{t('Temi eliminati')}</button>
        </div>
        {#if deleted}
          <div class="strip">
            {#each deleted as d (d.theme.id)}
              <div class="card gone">
                <span class="mini"><Screen theme={d.theme} text={t('Testo')} /></span>
                <b>{d.theme.name}</b><small>{when(d.hlc)}</small>
                <button onclick={() => restore(d.theme.id, d.hlc)}><Icon name="undo" />{t('Ripristina')}</button>
              </div>
            {:else}
              <p class="hint">{t('Nessun tema eliminato.')}</p>
            {/each}
          </div>
        {/if}

        {#if theme}
          <div class="namebar">
            <label class="f name"><span>{t('Nome')}</span><input bind:value={theme.name} oninput={save} /></label>
            <details class="menu" bind:open={menuOpen}>
              <summary><Icon name="more" />{t('Azioni')}</summary>
              <div class="pop">
                <button onclick={() => ((menuOpen = false), addTheme(theme))}><Icon name="copy" />{t('Duplica')}</button>
                <button onclick={() => ((menuOpen = false), showVersions())}><Icon name="history" />{t('Cronologia')}</button>
                {#if s.themes.length > 1}
                  <hr />
                  <button class="danger" onclick={() => ((menuOpen = false), (confirmDelete = true))}><Icon name="trash" />{t('Elimina')}</button>
                {/if}
              </div>
            </details>
          </div>
          {#if confirmDelete}
            <div class="row confirm">
              <span>{t('Eliminare «{name}»?', { name: theme.name })}</span>
              <button class="on" onclick={removeTheme}><Icon name="trash" />{t('Sì, elimina')}</button>
              <button onclick={() => (confirmDelete = false)}>{t('No')}</button>
            </div>
          {/if}
          {#if versions}
            <div class="versions">
              <div class="row"><b>{t('Cronologia')}</b><span class="grow"></span><button class="plain" onclick={() => (versions = null)}><Icon name="x" />{t('Chiudi')}</button></div>
              <p class="hint">{t('Ogni modifica salvata, la più recente in alto. Ripristinare crea una nuova versione: la cronologia non si perde.')}</p>
              {#each versions as ver, i (ver.hlc)}
                <div class="item">
                  <span class="mini"><Screen theme={ver.theme} text={t('Testo')} /></span>
                  <span class="meta"><b>{when(ver.hlc)}</b><small>{t(ver.mine ? 'questo PC' : 'altro PC')}{i === 0 ? ' · ' + t('attuale') : ''}</small></span>
                  {#if i > 0}<button onclick={() => restore(cur, ver.hlc)}><Icon name="undo" />{t('Ripristina')}</button>{/if}
                </div>
              {:else}
                <p class="hint">{t('Questo tema non è ancora stato modificato.')}</p>
              {/each}
            </div>
          {/if}

          <div class="tabbar">
          <div class="subtabs" role="tablist">
            {#each [['text', t('Testo')], ['shadow', t('Ombra')], ['layout', t('Disposizione')], ['bg', t('Sfondo')], ['ref', t('Riferimento')], ['transition', t('Transizione')]] as [id, label] (id)}
              <button role="tab" aria-selected={sub === id} class:cur={sub === id} onclick={() => (sub = id)}>{label}</button>
            {/each}
          </div>
          <button class="reset plain" onclick={resetGroup}><Icon name="undo" />{t('Ripristina predefiniti')}</button>
          </div>

          <div class="pane" role="tabpanel">
            {#if sub === 'text'}
              {@render pick(t('Carattere'), 'font', [['sans', t('Senza grazie')], ['serif', t('Con grazie')], ['condensed', t('Stretto')]])}
              {@render pick(t('Spessore'), 'weight', [['light', t('Sottile')], ['normal', t('Normale')], ['bold', t('Grassetto')]])}
              {@render slider(t('Grandezza'), 'size', 50, 200, 5, '%')}
              {@render color(t('Colore'), 'color')}
              <div class="checks">{@render check(t('Corsivo'), 'italic')}{@render check(t('TUTTO MAIUSCOLO'), 'uppercase')}</div>
            {:else if sub === 'shadow'}
              {@render slider(t('Contorno'), 'outline', 0, 15, 1)}
              <fieldset class="dep" disabled={!v('outline')}>{@render color(t('Colore contorno'), 'outline_color')}</fieldset>
              {@render check(t('Ombra dietro il testo'), 'shadow')}
              <fieldset class="dep" disabled={!v('shadow')}>
                {@render color(t('Colore ombra'), 'shadow_color')}
                {@render slider(t('Intensità ombra'), 'shadow_opacity', 0, 100, 5, '%')}
                {@render slider(t('Sfumatura ombra'), 'shadow_blur', 0, 50, 1)}
                {@render slider(t('Distanza ombra'), 'shadow_distance', 0, 30, 1)}
              </fieldset>
            {:else if sub === 'layout'}
              {@render pick(t('Allineamento'), 'align', [['center', t('Al centro')], ['left', t('A sinistra')], ['right', t('A destra')]])}
              {@render pick(t('Posizione verticale'), 'valign', [['middle', t('Al centro')], ['top', t('In alto')], ['bottom', t('In basso')]])}
              {@render slider(t('Interlinea'), 'line_height', 70, 200, 5, '%')}
              {@render slider(t('Spaziatura lettere'), 'letter_spacing', -5, 30, 1)}
              {@render check(t('Fascia dietro il testo'), 'band')}
              <fieldset class="dep" disabled={!v('band')}>
                {@render color(t('Colore fascia'), 'band_color')}
                {@render slider(t('Opacità fascia'), 'band_opacity', 0, 100, 5, '%')}
              </fieldset>
            {:else if sub === 'bg'}
              {@render color(t('Colore'), 'bg_color')}
              {@render image('bg_image', t('Scegli immagine'), t('Cambia immagine'), t('Togli immagine'))}
              <fieldset class="dep" disabled={!theme.bg_image}>
                {@render slider(t('Sfocatura'), 'blur', 0, 40, 1)}
                {@render slider(t('Luminosità'), 'brightness', 20, 200, 5, '%')}
              </fieldset>
              {@render color(t('Velatura'), 'tint')}
              {@render slider(t('Intensità velatura'), 'tint_strength', 0, 100, 5, '%')}
              {#if uploadError}<p class="error">{uploadError}</p>{/if}
            {:else if sub === 'ref'}
              {@render check(t('Mostra il riferimento'), 'ref_show')}
              <p class="hint sub">{t('Il versetto, oppure numero, titolo e raccolta del canto.')}</p>
              <fieldset class="dep" disabled={!v('ref_show')}>
                {@render pick(t('Posizione'), 'ref_position', [['bottom', t('In basso')], ['top', t('In alto')]])}
                {@render pick(t('Allineamento'), 'ref_align', [['center', t('Al centro')], ['left', t('A sinistra')], ['right', t('A destra')]])}
                {@render slider(t('Grandezza'), 'ref_size', 50, 200, 5, '%')}
              </fieldset>
            {:else}
              {@render pick(t('Cambio diapositiva'), 'transition', [['fade', t('Dissolvenza')], ['rise', t('Dissolvenza dal basso')], ['none', t('Nessuna (stacco netto)')]])}
              <fieldset class="dep" disabled={v('transition') === 'none'}>{@render slider(t('Durata'), 'transition_ms', 100, 2000, 50, 's', 1000)}</fieldset>
            {/if}
          </div>
        {/if}
      </div>

      <!-- Focusable separator = the WAI-ARIA window splitter pattern; Svelte's lint doesn't know it. -->
      <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
      <div class="split" role="separator" aria-orientation="vertical" aria-label={t("Ridimensiona l'anteprima")} tabindex="0" onpointerdown={dragPv} onkeydown={nudgePv}></div>
      {#if theme}
        <!-- Its own column (a strip on top when narrow), so it stays in view while the controls change. -->
        <section class="side" class:big>
          <div class="seg" role="group" aria-label={t('Anteprima')}>
            {#each [['text', t('Testo')], ['ref', t('Riferimento')]] as [id, label] (id)}
              <button aria-pressed={pv === id} class:cur={pv === id} onclick={() => (pv = id)}>{label}</button>
            {/each}
          </div>
          <div class="preview"><Screen {theme} text={SAMPLES[demo]} reference={pv === 'ref' ? t('Giovanni 3:16 (Traduzione)') : t('12. Canto di prova (Raccolta)')} animate={trying} /></div>
          <div class="row btns">
            <button class="primary" onclick={tryTransition}><Icon name="play" />{t("Prova nell'anteprima")}</button>
            <button aria-pressed={big} onclick={() => (big = !big)}><Icon name="monitor" />{t(big ? 'Anteprima ridotta' : 'Schermo intero')}</button>
          </div>
        </section>
      {/if}
    </div>
    {#if toast}
      <div class="toast" role="status">
        <span>{t('«{name}» eliminato', { name: toast.theme.name })}</span>
        <button onclick={undoDelete}><Icon name="undo" />{t('Ripristina')}</button>
      </div>
    {/if}
  {:else if tab === 'history'}
    <History themes={s.themes} {defaultTheme} />
  {:else if tab === 'defaults'}
    <div class="page">
      <h3 class="first">{t('Tema per contenuto')}<Scope who="sync" /></h3>
      <p class="hint">{t('Quando un canto, un versetto o un file va in onda usa questo tema. Dalla schermata principale puoi cambiarlo al volo.')}</p>
      <div class="grid">
        <span>{t('Tutto il resto (predefinito)')}</span>
        <select bind:value={s.default_theme} onchange={save}>
          {#each s.themes as th (th.id)}<option value={th.id}>{th.name}</option>{/each}
        </select>
        <span>{t('Bibbia')}</span>
        <select bind:value={s.bible_theme} onchange={save}>
          <option value="">{t('Come il predefinito')}</option>
          {#each s.themes as th (th.id)}<option value={th.id}>{th.name}</option>{/each}
        </select>
        <span>{t('File')}</span>
        <select bind:value={s.pdf_theme} onchange={save}>
          <option value="">{t('Come il predefinito')}</option>
          {#each s.themes as th (th.id)}<option value={th.id}>{th.name}</option>{/each}
        </select>
        {#each books as b (b.name)}
          <span>{b.name}</span>
          <div class="bookrow">
            <select value={s.book_themes[b.name] ?? ''} onchange={(e) => setBook(b.name, e.currentTarget.value)}>
              <option value="">{t('Come il predefinito')}</option>
              {#each s.themes as th (th.id)}<option value={th.id}>{th.name}</option>{/each}
            </select>
            <input type="color" aria-label={t('Colore della raccolta')} title={t('Colore della raccolta')} value={bookColor(b.name, s.book_colors[b.name])} onchange={(e) => setBookColor(b.name, e.currentTarget.value)} />
          </div>
        {/each}
      </div>
    </div>
  {:else if tab === 'logos'}
    <div class="page">
      <h3 class="first">{t('Loghi')}<Scope who="sync" /></h3>
      <p class="hint">{t('Il pulsante Logo mostra il logo in uso, qualunque cosa sia in onda. Quale usare si sceglie dalla schermata principale, con il ▾ sul pulsante Logo.')}</p>
      <div class="lstrip">
        {#each s.logos as l (l.id)}
          <button class="card lcard" class:cur={activeLogo?.id === l.id} aria-pressed={activeLogo?.id === l.id} onclick={() => (curLogo = l.id)}>
            <span class="mini"><Screen logo logoArt={l} logoBg={defaultTheme} /></span>
            <b>{l.name}</b><small>{live.active_logo === l.id ? t('In uso') : '\u00a0'}</small>
          </button>
        {/each}
        <label class="card lcard add"><Icon name="plus" />{t('Aggiungi logo')}<input type="file" accept="image/png,image/jpeg,image/webp,image/gif" onchange={addLogo} /></label>
      </div>
      {#if activeLogo}
        <div class="ledit">
          <label class="lname"><span class="cap">{t('Nome')}</span><input type="text" bind:value={activeLogo.name} onchange={save} /></label>
          <label class="chk"><input type="checkbox" bind:checked={activeLogo.full} onchange={save} />{t('A schermo intero')}</label>
          <label class="chk"><input type="checkbox" checked={!activeLogo.plain} onchange={(e) => ((activeLogo.plain = !e.currentTarget.checked), save())} />{t('Sfondo del tema predefinito (invece del nero)')}</label>
          <label class="file"><Icon name="image" />{t('Cambia immagine')}<input type="file" accept="image/png,image/jpeg,image/webp,image/gif" onchange={changeLogoImage} /></label>
          <span class="grow"></span>
          <button class="danger" onclick={() => removeLogo(activeLogo.id)}><Icon name="trash" />{t('Elimina')}</button>
        </div>
      {/if}
      {#if uploadError}<p class="error">{uploadError}</p>{/if}
    </div>
  {:else if tab === 'general'}
    <div class="page">
      <section class="group">
        <!-- Named in both languages: whoever can't read the current one still finds it. -->
        <h3><Icon name="languages" /><label for="ui-lang">Lingua · Language</label><Scope who="pc" /></h3>
        <div class="items">
        <p class="hint">{t('Canti e Bibbia restano nella loro lingua.')}</p>
        <select id="ui-lang" class="lang" value={choice} onchange={async (e) => { const v = e.currentTarget.value; if (!(await saveNow())) return; try { sessionStorage.setItem(REOPEN, tab); } catch {} setLang(v); }}>
          <option value="">{t('Lingua del sistema')}</option>
          <option value="it">Italiano</option>
          <option value="en">English</option>
        </select>
        </div>
      </section>
      <section class="group">
        <h3><Icon name="phone" />{t('Telecomando')}<Scope who="pc" /></h3>
        <div class="items">
        <label class="chk"><input type="checkbox" bind:checked={s.remote} onchange={save} />{t('I telefoni possono fare da telecomando')}</label>
        <p class="hint sub">{t('Spento: i telefoni collegati si scollegano e nessuno dalla rete Wi‑Fi può aprire il telecomando.')}</p>
        </div>
      </section>
      <section class="group">
        <h3><Icon name="eye" />{t('Anteprima')}<Scope who="phones" /></h3>
        <div class="items">
        <label class="chk"><input type="checkbox" bind:checked={s.preview} onchange={save} />{t('Un clic su un canto, un versetto o un documento lo apre in anteprima, non in onda')}</label>
        <p class="hint sub">{t('Lo vedi nella colonna centrale (sul telefono, nella scheda In onda); lo mandi in onda con un clic su una diapositiva o con Invio. Esc lo chiude.')}</p>
        </div>
      </section>
      <section class="group">
        <h3><Icon name="save" />{t('Salvataggio automatico')}<Scope who="pc" /></h3>
        <div class="items">
        <label class="chk"><input type="checkbox" checked={prefs.settingsAutosave} onchange={(e) => setAutosave(e.currentTarget.checked)} />{t('Impostazioni: salva ogni modifica subito')}</label>
        <p class="hint sub">{t('Spento: le modifiche aspettano «Salva» (Alt S) e il proiettore le mostra solo dopo.')}</p>
        <label class="chk"><input type="checkbox" checked={prefs.songAutosave} onchange={(e) => setPref('songAutosave', e.currentTarget.checked)} />{t('Canti: salva da solo mentre scrivi')}</label>
        <p class="hint sub">{t('Salva un paio di secondi dopo che smetti di scrivere. Ogni salvataggio è una versione nella cronologia del canto.')}</p>
        </div>
      </section>
      <section class="group">
        <h3><Icon name="download" />{t('Aggiornamenti')}<Scope who="pc" /></h3>
        <div class="items">
        <label class="chk"><input type="checkbox" bind:checked={s.update_auto} onchange={save} />{t('Controlla aggiornamenti')}</label>
        <p class="hint sub">{t('Quando c’è una versione nuova compare in basso a sinistra. Si installa solo se lo chiedi.')}</p>
        <div class="actions"><button disabled={checking} onclick={checkUpdate}><Icon name="refresh" />{checking ? t('Controllo in corso…') : t('Controlla ora')}</button></div>
        {#if checkResult}<p class="hint" role="status">{checkResult}</p>{/if}
        </div>
      </section>
      <section class="group">
        <h3><Icon name="log" />{t('Registro')}<Scope who="pc" /></h3>
        <div class="items">
        <p class="hint">{t('Se qualcosa non va, il programma lo annota in un file su questo PC. Copialo e mandalo a chi se ne occupa.')}</p>
        <div class="actions"><button onclick={copyLog}><Icon name="copy" />{t('Copia il registro')}</button><button onclick={openLog}><Icon name="folder-open" />{t('Apri la cartella')}</button></div>
        {#if logMsg}<p class="hint">{logMsg}</p>{/if}
        </div>
      </section>
    </div>
  {:else if tab === 'import'}
    <!-- Import is below, always mounted: picked files and a running download survive a tab change. -->
  {:else if tab === 'backups'}
    <div class="page">
      <h3 class="first">{t('Backup')}<Scope who="pc" /></h3>
      <p class="hint">{t('Una copia della libreria su questo PC (canti, temi, Bibbie), fatta da sola una volta al giorno prima di tutto il resto, anche senza sincronizzazione. Se il backup non riesce, la sincronizzazione non parte. Le copie restano solo qui, mai nella cartella condivisa.')}</p>
      <div class="grid">
        <span>{t('Cartella')}</span>
        <b class="path">{#each bk.dir.split('/') as part, i}{i ? '/' : ''}<wbr />{part}{/each}</b>
        <span><label for="bk-keep">{t('Quanti tenerne')}</label></span>
        <span class="num"><input id="bk-keep" type="number" min="1" max="100" value={bk.keep} onchange={setKeep} /></span>
      </div>
      <div class="actions">
        <button class="primary" disabled={!!live.sync.busy} onclick={backupNow}><Icon name="archive" />{live.sync.busy === 'backup' ? t('Backup in corso…') : t('Fai un backup ora')}</button>
      </div>
      {#if syncShown.progress != null}<p class="hint">{t('Sincronizzazione in corso: aspetta che finisca.')}</p>{/if}
      {#if live.sync.backup_error}<p class="error">{tError(live.sync.backup_error)}</p>{/if}
      {#if bkError}<p class="error">{bkError}</p>{/if}
      {#if bkDone}<p class="hint">{bkDone}</p>{/if}
      <h3>{t('Copie')}</h3>
      {#if live.sync.folder}
        {@const [before, after] = t('Per ripristinare un backup {link}.', { link: '\u0000' }).split('\u0000')}
        <p class="hint">{before}<button class="linklike" onclick={() => (tab = 'sync')}>{t('spegni prima la sincronizzazione')}</button>{after}</p>
      {/if}
      {#each bk.list as b (b.name)}
        <div class="round">
          <div class="round-head bk">
            <b>{stamp(b.at)}</b>
            <span>{t(KINDS[b.kind])} · {mb(b.size)}</span>
            {#if askRestore !== b.name}
              <span class="rbtn" title={live.sync.folder ? t('Per ripristinare, spegni la sincronizzazione') : undefined}>
                <button class="plain" disabled={!!live.sync.busy || !!live.sync.folder} onclick={() => (askRestore = b.name)}><Icon name={live.sync.folder ? 'ban' : 'history'} />{t('Ripristina')}</button>
              </span>
            {/if}
          </div>
          {#if askRestore === b.name}
            <p>{t('Ripristinare il backup del {date}? Canti, temi e Bibbie tornano come erano; le modifiche successive restano nella cronologia. Quando riaccendi la sincronizzazione, il ripristino arriva anche agli altri PC. Prima si fa un backup di adesso.', { date: stamp(b.at) })}</p>
            <div class="actions">
              <button class="primary" onclick={() => restoreBackup(b.name)}><Icon name="history" />{t('Ripristina')}</button>
              <button onclick={() => (askRestore = '')}>{t('No')}</button>
            </div>
          {/if}
        </div>
      {:else}
        <p class="hint">{t('Ancora nessun backup.')}</p>
      {/each}
    </div>
  {:else if tab === 'sync'}
    <div class="page">
      <h3 class="first">{t('Sincronizza')}<Scope who="pc" /></h3>
      <p class="hint">
        {t('Canti, Bibbia e temi passano da una cartella condivisa che un altro programma tiene allineata tra i PC (Google Drive per desktop, un NAS, Dropbox, Syncthing…). Scegli la stessa cartella su ogni PC.')}
      </p>
      <div class="grid">
        <span>{t('Cartella')}</span>
        <b class="path">{live.sync.folder || t('Nessuna')}</b>
        <span>{t('Questo PC')}</span>
        <span><b>PC {machine.slice(0, 4)}</b> <small class="id">{machine}</small></span>
        <span>{t('Stato')}</span>
        <span class:error={live.sync.state === 'error'}>{syncText(live.sync)}</span>
      </div>
      <div class="actions">
        <button class="primary" onclick={pickFolder}><Icon name="folder" />{t(live.sync.folder ? 'Cambia cartella…' : 'Scegli cartella…')}</button>
        {#if live.sync.folder}
          <button disabled={!!live.sync.busy || syncShown.progress != null} onclick={syncNow}><Icon name="refresh" />{t('Sincronizza ora')}</button>
          <button onclick={() => post('/api/sync/stop', {})}><Icon name="x" />{t('Smetti di sincronizzare')}</button>
        {/if}
      </div>
      {#if syncError}<p class="error">{syncError}</p>{/if}
      {#if live.update.version && live.sync.message.startsWith('file di una versione più recente')}
        <div class="actions"><button onclick={() => (askUpdate = true)}><Icon name="download" />{t('Aggiorna e riavvia')}</button></div>
      {/if}

      <h3>{t('Registro')}</h3>
      <p class="hint">{t('Le ultime sincronizzazioni che hanno inviato o ricevuto qualcosa, la più recente in alto.')}</p>
      <div class="row tohistory"><button class="plain" onclick={() => (tab = 'history')}><Icon name="history" />{t('Vedi e annulla in Cronologia')}</button></div>
      {#each log as r (r.at)}
        <div class="round">
          <div class="round-head"><b>{new Date(r.at).toLocaleString(locale, { dateStyle: 'medium', timeStyle: 'medium' })}</b><span>{r.error ? t('Errore') : summary(r)}</span></div>
          {#if r.error}<p class="error">{tError(r.error)}</p>{/if}
          {#if r.applied.length}
            <ul>
              {#each r.applied as a (a.hlc)}
                <li class:old={!a.current}>
                  <span class="tag">{tag(a)}</span>
                  <span>{a.kind === 'defaults' ? t(a.label) : a.label}{#if !a.current}<small> · {t('più vecchia della versione già qui: resta solo nella cronologia')}</small>{/if}</span>
                  <small class="from" title={t('PC che ha fatto la modifica')}>PC {a.machine.slice(0, 4)}</small>
                </li>
              {/each}
            </ul>
          {/if}
          {#if r.more}<p class="hint">{t('… e altre {n}', { n: r.more })}</p>{/if}
        </div>
      {:else}
        <p class="hint">{t('Ancora niente da registrare.')}</p>
      {/each}
    </div>
  {:else}
    <div class="page">
      <div class="row h3row">
        <h3 class="first">{t('Proiettore')}<Scope who="pc" /></h3>
        <button class="plain" class:spin={refreshing} disabled={refreshing} onclick={refreshMonitors}><Icon name="refresh" />{t('Aggiorna schermi')}</button>
      </div>
      <p class="hint">{t('Su quale schermo va il proiettore. Il cambio è immediato.')}</p>
      <div class="monitors">
        <label class="mon" class:cur={!s.output_monitor}>
          <input type="radio" name="mon" value="" bind:group={s.output_monitor} onchange={save} />
          <span><b>{t('Automatico')}</b><small>{t('Il primo schermo diverso da quello di questa finestra')}</small></span>
        </label>
        {#each monitors as m, i (m.name)}
          <label class="mon" class:cur={s.output_monitor === m.name}>
            <input type="radio" name="mon" value={m.name} bind:group={s.output_monitor} onchange={save} />
            <span>
              <b>{t('Schermo {n}', { n: i + 1 })}</b>
              <small>{m.name} · {m.width}×{m.height}{m.operator ? ' · ' + t('questa finestra è qui: il proiettore la coprirebbe') : ''}</small>
            </span>
          </label>
        {/each}
        {#if s.output_monitor && !monitors.some((m) => m.name === s.output_monitor)}
          <p class="hint">{t('«{name}» non è collegato: finché non torna si usa la scelta automatica.', { name: s.output_monitor })}</p>
        {/if}
      </div>
      <h3>{t("All'avvio")}<Scope who="pc" /></h3>
      <p class="hint">{t("Cosa mostra il proiettore all'avvio del programma.")}</p>
      <div class="monitors">
        {#each [['blank', t('Schermo vuoto'), t('Niente sul proiettore finché non mandi qualcosa')], ['logo', t('Logo'), t('Il logo attivo')], ['theme', t('Sfondo del tema'), t('Lo sfondo del tema predefinito, senza testo')]] as [v, label, info] (v)}
          <label class="mon" class:cur={s.startup_screen === v}>
            <input type="radio" name="start" value={v} bind:group={s.startup_screen} onchange={save} />
            <span><b>{label}</b><small>{info}</small></span>
          </label>
        {/each}
      </div>
    </div>
  {/if}
  <div class="importpane" hidden={!s || tab !== 'import'}><Import /></div>
  </div>
  </div>
</div>

<style>
  .overlay { position: fixed; inset: 0; z-index: 10; background: var(--bg); display: flex; flex-direction: column; }
  header { height: 64px; flex: none; display: flex; align-items: center; gap: 16px; padding: 0 20px; background: var(--panel); border-bottom: 1px solid var(--border); }
  header b { font-size: 1.1rem; }
  .body { flex: 1; min-height: 0; display: flex; }
  /* Tabs down the side: six Italian labels never fit across a 960px header, and a column costs only ~200px. */
  nav { flex: none; width: 268px; overflow-y: auto; padding: 12px 8px; display: flex; flex-direction: column; gap: 2px; background: var(--panel); border-right: 1px solid var(--border); }
  .app-version { margin-top: auto; padding: 8px 12px 0; color: var(--muted); font-size: 0.75rem; user-select: text; }
  .update { display: flex; flex-direction: column; gap: 6px; padding: 6px 12px 0; font-size: 0.85rem; }
  .update p { margin: 0; }
  .update .notes { max-height: 120px; overflow-y: auto; white-space: pre-wrap; color: var(--muted); }
  .update button { justify-content: center; }
  .update progress { width: 100%; }
  nav button { position: relative; display: flex; align-items: center; gap: 10px; height: 44px; padding: 0 12px; border: 0; background: transparent; font-weight: 600; text-align: left; white-space: nowrap; }
  nav button span { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  nav button small { opacity: .5; font-weight: 400; font-size: 0.75rem; }
  nav button:hover { background: var(--hover); }
  nav button.cur { background: var(--accent); color: #fff; }
  nav button.dot::after { content: ''; position: absolute; top: 8px; left: 28px; width: 9px; height: 9px; border-radius: 50%; background: var(--live); border: 2px solid var(--panel); }
  .content { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .grow { flex: 1; }
  .status { color: var(--muted); font-size: 0.9rem; }
  .status.warn { color: var(--live-ink); font-weight: 600; }
  header > button:not(.back) { height: 40px; padding: 0 14px; font-weight: 600; display: flex; align-items: center; gap: 8px; }
  header > button small { font-weight: 500; font-size: 0.75rem; opacity: 0.8; }
  header > button:disabled { opacity: 0.45; cursor: default; }
  .status.err, .error { color: var(--live-ink); font-weight: 600; }
  .back { width: 40px; height: 40px; padding: 0; justify-content: center; margin-left: -8px; }
  .lang { width: auto; min-width: 240px; }
  .empty { margin: auto; color: var(--muted); }
  button { min-height: 40px; padding: 0 14px; }

  /* Themes: editor | preview. The preview never scrolls away while a control changes. */
  .themes { flex: 1; min-height: 0; display: grid; }
  .split { cursor: col-resize; touch-action: none; background: var(--border); background-clip: content-box; padding: 0 2px; }
  .split:hover { background-color: var(--control-border); }
  .split:focus-visible, .split:active { background-color: var(--accent); outline: none; }
  .main { min-height: 0; overflow-y: auto; padding: 16px 20px 24px; display: flex; flex-direction: column; gap: 14px; }
  .strip { display: flex; flex-wrap: wrap; gap: 8px; align-items: stretch; flex: none; }
  .card { flex: none; width: 132px; display: flex; flex-direction: column; gap: 2px; padding: 6px; text-align: left; }
  .card b { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .card small { color: var(--muted); font-size: 0.8rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .card.cur { border: 2px solid var(--accent); background: var(--accent-soft); padding: 5px; }
  .card.add { justify-content: center; align-items: center; gap: 6px; border-style: dashed; font-weight: 600; }
  .card.gone { border: 1px solid var(--border); border-radius: 10px; }
  .card.gone button { margin-top: 4px; }
  .strip .plain { flex: none; align-self: center; }
  .mini { display: block; width: 100%; aspect-ratio: 16 / 9; border-radius: 5px; overflow: hidden; outline: 1px solid var(--border); margin-bottom: 4px; }
  .item .mini { width: 64px; flex: none; margin: 0; }
  .item { display: flex; gap: 10px; align-items: center; padding: 6px; border: 1px solid var(--border); border-radius: 10px; }
  .meta { display: flex; flex-direction: column; min-width: 0; flex: 1; }
  .meta small { color: var(--muted); }
  .plain { border-color: transparent; background: transparent; color: var(--muted); }

  .namebar { display: flex; gap: 12px; align-items: center; max-width: 720px; }
  .namebar .f { flex: 1; grid-template-columns: max-content minmax(0, 1fr); }
  .menu { position: relative; }
  .menu summary { list-style: none; display: flex; align-items: center; gap: 8px; height: 40px; padding: 0 14px; border: 1px solid var(--control-border); border-radius: 10px; background: var(--panel); cursor: pointer; font-weight: 600; }
  .menu summary::-webkit-details-marker { display: none; }
  .menu summary:focus-visible { outline: 3px solid var(--accent); outline-offset: 2px; }
  .pop { position: absolute; right: 0; top: calc(100% + 4px); z-index: 5; min-width: 200px; padding: 6px; display: flex; flex-direction: column; gap: 2px; background: var(--panel); border: 1px solid var(--border); border-radius: 10px; box-shadow: 0 8px 24px rgb(0 0 0 / .18); }
  .pop button { display: flex; align-items: center; justify-content: flex-start; gap: 10px; border: 0; background: transparent; text-align: left; }
  .pop button:hover { background: var(--hover); }
  .pop hr { width: 100%; border: 0; border-top: 1px solid var(--border); margin: 4px 0; }
  .pop .danger { color: var(--live-ink); }
  .confirm { padding: 8px 10px; border-radius: 10px; background: var(--live-bg); max-width: 720px; }
  .versions { display: flex; flex-direction: column; gap: 6px; max-width: 720px; max-height: 340px; overflow-y: auto; padding: 10px 12px; border: 1px solid var(--border); border-radius: 12px; background: var(--panel); }
  .versions .hint { margin: 0; }

  .subtabs { display: flex; flex-wrap: wrap; gap: 4px; padding: 4px; background: var(--chip); border-radius: 10px; align-self: flex-start; max-width: 100%; }
  .subtabs button { min-height: 36px; border: 0; background: transparent; font-weight: 600; padding: 0 12px; }
  .tabbar { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; max-width: 780px; }
  .subtabs button:hover { background: var(--hover); }
  .subtabs button.cur { background: var(--panel); color: var(--accent-ink); box-shadow: 0 1px 3px rgb(0 0 0 / .15); }
  .pane { position: relative; max-width: 780px; padding: 14px 16px 16px; display: flex; flex-direction: column; gap: 6px; border: 1px solid var(--border); border-radius: 12px; background: var(--panel); }
  .reset { margin-left: auto; font-size: 0.9rem; padding: 0 8px; }
  .pane h4 { margin: 14px 0 2px; }
  .dep { border: 0; padding: 0; margin: 0; min-width: 0; display: flex; flex-direction: column; gap: 6px; }
  .dep:disabled { opacity: .45; }

  .side { min-height: 0; overflow-y: auto; padding: 16px; display: flex; flex-direction: column; gap: 12px; background: var(--panel); }
  .seg { display: flex; gap: 4px; padding: 4px; background: var(--chip); border-radius: 10px; align-self: flex-start; }
  .seg button { min-height: 34px; border: 0; background: transparent; font-weight: 600; padding: 0 12px; }
  .seg button.cur { background: var(--panel); color: var(--accent-ink); box-shadow: 0 1px 3px rgb(0 0 0 / .15); }
  /* Screen uses size containment: give the box a width and an aspect ratio, never a content-sized grid row. */
  .preview { width: 100%; aspect-ratio: 16 / 9; border-radius: 10px; overflow: hidden; outline: 1px solid var(--border); flex: none; }
  .btns button { flex: 1 1 auto; }
  /* Full-window preview: the bar stays on top so the way back is in sight (Esc also works). */
  .side.big { position: fixed; inset: 0; z-index: 30; background: #000; display: flex; justify-content: center; align-items: center; padding: 16px; }
  .side.big .preview { width: min(100%, calc((100vh - 130px) * 16 / 9)); outline: 0; }
  .side.big .btns { flex: none; }
  .side.big .seg { align-self: center; }
  .side.big .btns button { flex: none; }
  /* Narrow window: the preview is a strip at the top of the editor, and only the editor scrolls. */
  @media (max-width: 1250px) {
    .themes { display: flex; flex-direction: column; }
    .split { display: none; }
    .side:not(.big) { order: -1; flex: none; display: grid; grid-template-columns: 300px max-content; grid-template-areas: 'pv seg' 'pv btns'; align-content: start; gap: 10px 16px; padding: 10px 20px; border-left: 0; border-bottom: 1px solid var(--border); }
    .side:not(.big) .preview { grid-area: pv; }
    .side:not(.big) .seg { grid-area: seg; }
    .side:not(.big) .btns { grid-area: btns; flex-direction: column; align-items: stretch; align-self: start; }
  }

  label { display: flex; flex-direction: column; gap: 6px; font-weight: 500; }
  /* One control per line: label | control | value. */
  .f { display: grid; grid-template-columns: 10rem minmax(0, 1fr) 6.5rem; align-items: center; gap: 12px; min-height: 40px; }
  .f > label, .f > span { font-weight: 500; line-height: 1.15; }
  .f select { grid-column: 2 / -1; height: 38px; }
  .f input:not([type]) { height: 40px; }
  .num { display: flex; align-items: center; gap: 4px; color: var(--muted); font-size: 0.9rem; }
  .num input { width: 4.8rem; height: 36px; padding: 0 6px; border-width: 1px; text-align: right; font-variant-numeric: tabular-nums; }
  .clr { grid-column: 2 / -1; display: flex; gap: 8px; align-items: center; }
  .hex { width: 7rem; height: 36px; padding: 0 8px; border-width: 1px; font-family: ui-monospace, monospace; text-transform: lowercase; }
  .chk { flex-direction: row; align-items: center; gap: 10px; min-height: 40px; }
  .checks { display: flex; flex-wrap: wrap; gap: 0 24px; }
  .img { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; padding: 4px 0; }
  .img img, .noimg { width: 112px; aspect-ratio: 16 / 9; object-fit: cover; border-radius: 6px; outline: 1px solid var(--border); }
  .noimg { display: grid; place-items: center; color: var(--muted); background: var(--chip); }
  .hint.sub { margin: -4px 0 0; font-size: 0.85rem; }
  .row { display: flex; flex-direction: row; align-items: center; gap: 8px; flex-wrap: wrap; }
  input[type='range'] { -webkit-appearance: none; appearance: none; height: 28px; padding: 0; border: 0; background: transparent; }
  input[type='range']::-webkit-slider-runnable-track { height: 6px; border-radius: 3px; background: var(--border); }
  input[type='range']::-webkit-slider-thumb { -webkit-appearance: none; appearance: none; width: 20px; height: 20px; margin-top: -7px; border-radius: 50%; background: var(--accent); border: 2px solid var(--panel); box-shadow: 0 0 0 1px var(--accent); }
  input[type='range']::-moz-range-track { height: 6px; border-radius: 3px; background: var(--border); }
  input[type='range']::-moz-range-thumb { width: 16px; height: 16px; border-radius: 50%; background: var(--accent); border: 2px solid var(--panel); }
  input[type='color'] { width: 56px; height: 36px; padding: 2px; flex: none; }
  input[type='radio'] { width: 22px; height: 22px; accent-color: var(--accent); }
  .file { position: relative; display: inline-flex; flex-direction: row; align-items: center; min-height: 40px; padding: 0 14px; border: 1px solid var(--accent); border-radius: 10px; color: var(--accent-ink); font-weight: 600; cursor: pointer; gap: 8px; }
  .file input { position: absolute; inset: 0; opacity: 0; cursor: pointer; }
  .file:focus-within { outline: 3px solid var(--accent); outline-offset: 2px; }

  .page { overflow-y: auto; padding: 24px; }
  .importpane { flex: 1; min-width: 0; overflow-y: auto; }
  .hint { color: var(--muted); margin-top: 0; }
  .actions { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 20px; }
  .path { overflow-wrap: anywhere; }
  h3 { margin: 28px 0 4px; }
  h3.first { margin-top: 0; }
  .group h3 :global(.scope) { margin-left: 0; }
  /* Generale, like a songbook in the song list: icon + title, its settings hanging from a grey line under it.
     One column; no boxes, tint or blue (user's call). */
  .group + .group { margin-top: 28px; }
  .group h3 { margin: 0; display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
  .group h3 > :global(.icon) { color: var(--muted); }
  .group h3 label { font-weight: inherit; }
  .items { display: flex; flex-direction: column; gap: 6px; margin: 4px 0 0 10px; padding: 6px 0 4px 14px; border-left: 2px solid var(--border); }
  .items .hint { margin: 0; }
  .items .chk + .hint.sub { margin: -8px 0 4px 32px; }
  .items .actions { margin-top: 6px; }
  .items > select { align-self: flex-start; }
  .h3row h3 { margin: 0; }
  .spin :global(.icon) { animation: spin .6s linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
  @media (prefers-reduced-motion: reduce) { .spin :global(.icon) { animation-duration: 2s; } }
  .id { color: var(--muted); font-family: ui-monospace, monospace; }
  .tohistory { margin: -6px 0 8px -14px; }
  .round { border: 1px solid var(--border); border-radius: 10px; padding: 10px 12px; margin-bottom: 8px; }
  .round-head { display: flex; flex-wrap: wrap; gap: 4px 12px; align-items: baseline; }
  .round-head span { color: var(--muted); }
  .round-head.bk { align-items: center; }
  .linklike { display: inline; min-height: 0; padding: 0; border: 0; background: none; color: var(--accent-ink); font: inherit; text-decoration: underline; cursor: pointer; }
  .round-head.bk .rbtn { margin-left: auto; }
  .round-head.bk .plain { min-height: 36px; padding: 0 10px; }
  .round ul { list-style: none; margin: 8px 0 0; padding: 0; display: flex; flex-direction: column; gap: 4px; }
  .round li { display: flex; gap: 10px; align-items: baseline; }
  .round li > span:nth-child(2) { flex: 1; min-width: 0; }
  .round li.old { color: var(--muted); }
  .round small { color: var(--muted); }
  .tag { flex: none; font-size: 0.8rem; font-weight: 600; padding: 1px 8px; border-radius: 6px; background: var(--chip); }
  .round .error { margin: 6px 0 0; }
  .grid { display: grid; grid-template-columns: minmax(0, max-content) minmax(0, 640px); gap: 10px 32px; align-items: center; }
  .monitors { display: flex; flex-direction: column; gap: 10px; }
  .mon { flex-direction: row; align-items: center; gap: 14px; padding: 14px; border: 1px solid var(--control-border); border-radius: 12px; background: var(--panel); cursor: pointer; }
  .mon.cur { border: 2px solid var(--accent); background: var(--accent-soft); padding: 13px; }
  .mon span { display: flex; flex-direction: column; }
  .mon small { color: var(--muted); }
  .lstrip { display: flex; flex-wrap: wrap; gap: 10px; }
  .lcard { width: 176px; }
  .lcard.add { position: relative; min-height: 128px; cursor: pointer; border: 1px dashed var(--control-border); border-radius: 10px; color: var(--accent-ink); flex-direction: row; }
  .lcard.add input { position: absolute; inset: 0; opacity: 0; cursor: pointer; }
  .ledit { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 20px; margin-top: 14px; padding: 12px 14px; border: 1px solid var(--control-border); border-radius: 12px; background: var(--panel); }
  .lname { flex-direction: row; align-items: center; gap: 10px; }
  .lname input { width: 14rem; }
  .ledit .danger { color: var(--live-ink); }
  .bookrow { display: flex; gap: 8px; align-items: center; }
  .bookrow select { flex: 1; min-width: 0; }
  .bookrow input[type='color'] { width: 44px; height: 40px; padding: 2px; flex: none; }
  .bookrow button { min-height: 40px; display: flex; align-items: center; gap: 6px; }
</style>
