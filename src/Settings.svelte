<script>
  import Icon from './Icon.svelte';
  import { t, tError, locale, plural, choice, setLang } from './i18n.js';
  import { api, post, live, syncText } from './live.svelte.js';
  import Screen from './Screen.svelte';
  import Import from './Import.svelte';
  import { untrack } from 'svelte';

  // Settings screen. Every change is saved at once (no Save button to forget) and what is on air follows.
  let { onclose = () => {} } = $props();

  let s = $state(null); // the whole settings object, as the core keeps it
  let monitors = $state([]);
  let machine = $state(''); // this PC's id in the sync folder (the log shows other PCs by its first 4 characters)
  let books = $state([]);
  let tab = $state('themes'); // themes | defaults | output | sync | import | general
  let cur = $state(''); // theme being edited
  let status = $state(''); // '', 'saving', 'saved', or an error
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

  // Debounced save.
  let timer;
  function save() {
    status = 'saving';
    clearTimeout(timer);
    timer = setTimeout(async () => {
      const [snap, from] = [$state.snapshot(s), base];
      base = snap;
      const r = await post('/api/settings', { settings: snap, base: from });
      if (r.error) {
        status = r.error;
        return adopt((await api('/api/settings')).settings); // show what is really saved
      }
      status = 'saved';
    }, 300);
  }

  // Sync brought in changes (the core bumps `library`): show them, unless this screen has edits not saved yet.
  const unsaved = () => status === 'saving' || JSON.stringify($state.snapshot(s)) !== JSON.stringify(base);
  $effect(() => {
    live.library;
    untrack(async () => {
      if (!s) return;
      const r = await api('/api/settings');
      if (!unsaved() && JSON.stringify(r.settings) !== JSON.stringify(base)) adopt(r.settings);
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
  // Themes saved before the text effects existed lack those fields until the core fills them in; read with a fallback.
  const FALLBACK = { weight: 'bold', italic: false, uppercase: false, outline: 0, outline_color: '#000000', shadow_color: '#000000', shadow_opacity: 75, shadow_blur: 15, shadow_distance: 4, align: 'center', valign: 'middle', line_height: 100, letter_spacing: 0, band: false, band_color: '#000000', band_opacity: 50 };
  const v = (k) => theme[k] ?? FALLBACK[k];
  const set = (k, val) => ((theme[k] = val), save());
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
    tryTimer = setTimeout(() => (trying = false), (theme.transition_ms ?? 400) + 100);
  }

  const newId = () => 't' + Date.now().toString(36);
  function addTheme(from) {
    const th = { ...(from ?? s.themes.find((x) => x.id === s.default_theme)), id: newId(), name: from ? t('{name} (copia)', { name: from.name }) : t('Nuovo tema') };
    if (!from) Object.assign(th, { bg_image: '', blur: 0, brightness: 100, tint_strength: 0 });
    s.themes.push(th);
    cur = th.id;
    save();
  }
  function removeTheme() {
    s.themes = s.themes.filter((t) => t.id !== cur);
    cur = s.themes[0].id;
    confirmDelete = false;
    save();
  }

  let uploadError = $state('');
  async function upload(e, field) {
    const file = e.currentTarget.files?.[0];
    e.currentTarget.value = '';
    if (!file) return;
    uploadError = '';
    const r = await post('/api/assets', file);
    if (r.error) return (uploadError = r.error);
    theme[field] = r.hash;
    save();
  }

  const usage = (id) =>
    [id === s.default_theme && t('predefinito'), id === s.bible_theme && t('Bibbia'), ...Object.entries(s.book_themes).filter(([, v]) => v === id).map(([k]) => k)]
      .filter(Boolean)
      .join(', ');

  // The folder dialog opens on this PC's screen (the core shows it), so it also works from a packaged build.
  let syncError = $state('');
  async function pickFolder() {
    syncError = '';
    const r = await post('/api/sync/pick', {});
    if (r.error) syncError = r.error;
  }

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

  function setBook(name, id) {
    if (id) s.book_themes[name] = id;
    else delete s.book_themes[name];
    save();
  }

  // Ctrl 1…6 picks a tab, Ctrl ← / → steps through them (not in a field, where Ctrl ← → jumps by word).
  const TABS = ['themes', 'defaults', 'output', 'sync', 'import', 'general'];
  function onkey(e) {
    const ctrl = e.ctrlKey || e.metaKey;
    if (e.key === 'Escape' || (ctrl && e.key === ',')) return e.preventDefault(), onclose();
    if (!ctrl) return;
    const n = TABS[+e.key - 1];
    if (n) return e.preventDefault(), (tab = n);
    if (['INPUT', 'SELECT', 'TEXTAREA'].includes(e.target.tagName)) return;
    const step = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
    if (step) e.preventDefault(), (tab = TABS[(TABS.indexOf(tab) + step + TABS.length) % TABS.length]);
  }
</script>

<svelte:window onkeydown={onkey} />

<div class="overlay" role="dialog" aria-modal="true" aria-label={t('Impostazioni')}>
  <header>
    <b>{t('Impostazioni')}</b>
    <div class="tabs">
      <button class:primary={tab === 'themes'} onclick={() => (tab = 'themes')}><Icon name="palette" />{t('Temi')}<small>Ctrl 1</small></button>
      <button class:primary={tab === 'defaults'} onclick={() => (tab = 'defaults')}><Icon name="list" />{t('Tema per contenuto')}<small>Ctrl 2</small></button>
      <button class:primary={tab === 'output'} onclick={() => (tab = 'output')}><Icon name="monitor" />{t('Schermo')}<small>Ctrl 3</small></button>
      <button class:primary={tab === 'sync'} onclick={() => (tab = 'sync')}><Icon name="refresh" />{t('Sincronizzazione')}<small>Ctrl 4</small></button>
      <button class:primary={tab === 'import'} onclick={() => (tab = 'import')}><Icon name="download" />{t('Importa')}<small>Ctrl 5</small></button>
      <button class:primary={tab === 'general'} onclick={() => (tab = 'general')}><Icon name="gear" />{t('Generale')}<small>Ctrl 6</small></button>
    </div>
    <span class="grow"></span>
    <span class="status" class:err={status && status !== 'saving' && status !== 'saved'}>
      {status === 'saving' ? t('Salvataggio…') : status === 'saved' ? t('Salvato') : status}
    </span>
    <button class="close" onclick={onclose}><Icon name="x" />{t('Chiudi')}</button>
  </header>

  {#if !s}
    <p class="empty">{t('Caricamento…')}</p>
  {:else if tab === 'themes'}
    <div class="themes">
      <aside>
        {#each s.themes as th (th.id)}
          <button class="item" class:cur={th.id === cur} onclick={() => ((cur = th.id), (confirmDelete = false), (versions = null))}>
            <span class="mini"><Screen theme={th} /></span>
            <span class="meta"><b>{th.name}</b><small>{usage(th.id)}</small></span>
          </button>
        {/each}
        <button onclick={() => addTheme()}><Icon name="plus" />{t('Nuovo tema')}</button>
        <button class="plain" aria-expanded={!!deleted} onclick={showDeleted}><Icon name="trash" />{t('Temi eliminati')}</button>
        {#if deleted}
          {#each deleted as d (d.theme.id)}
            <div class="item gone">
              <span class="mini"><Screen theme={d.theme} text={t('Testo')} /></span>
              <span class="meta"><b>{d.theme.name}</b><small>{when(d.hlc)}</small></span>
              <button onclick={() => restore(d.theme.id, d.hlc)}><Icon name="undo" />{t('Ripristina')}</button>
            </div>
          {:else}
            <p class="hint">{t('Nessun tema eliminato.')}</p>
          {/each}
        {/if}
      </aside>

      {#if theme}
        <div class="editor">
          <div class="previews">
            <div class="pv"><div class="preview"><Screen {theme} text={SAMPLES[demo]} reference={t('12. Canto di prova (Raccolta)')} animate={trying} /></div><span class="cap">{t('Testo')}</span></div>
            <div class="pv small"><div class="preview"><Screen {theme} logo /></div><span class="cap">{t('Logo')}</span></div>
          </div>

          <div class="form">
            <label class="wide">{t('Nome')}<input bind:value={theme.name} oninput={save} /></label>

            <fieldset>
              <legend>{t('Testo')}</legend>
              <label>{t('Carattere')}
                <select bind:value={theme.font} onchange={save}>
                  <option value="sans">{t('Senza grazie')}</option>
                  <option value="serif">{t('Con grazie')}</option>
                  <option value="condensed">{t('Stretto')}</option>
                </select>
              </label>
              <label>{t('Spessore')}
                <select value={v('weight')} onchange={(e) => set('weight', e.currentTarget.value)}>
                  <option value="light">{t('Sottile')}</option>
                  <option value="normal">{t('Normale')}</option>
                  <option value="bold">{t('Grassetto')}</option>
                </select>
              </label>
              <label>{t('Grandezza')} {theme.size}%<input type="range" min="50" max="200" step="5" bind:value={theme.size} oninput={save} /></label>
              <label class="row">{t('Colore')}<input type="color" bind:value={theme.color} oninput={save} /></label>
              <label class="row"><input type="checkbox" checked={v('italic')} onchange={(e) => set('italic', e.currentTarget.checked)} />{t('Corsivo')}</label>
              <label class="row"><input type="checkbox" checked={v('uppercase')} onchange={(e) => set('uppercase', e.currentTarget.checked)} />{t('TUTTO MAIUSCOLO')}</label>
            </fieldset>

            <fieldset>
              <legend>{t('Contorno e ombra')}</legend>
              <label>{t('Contorno')} {v('outline') ? v('outline') : t('nessuno')}<input type="range" min="0" max="15" value={v('outline')} oninput={(e) => set('outline', +e.currentTarget.value)} /></label>
              {#if v('outline')}<label class="row">{t('Colore contorno')}<input type="color" value={v('outline_color')} oninput={(e) => set('outline_color', e.currentTarget.value)} /></label>{/if}
              <label class="row"><input type="checkbox" bind:checked={theme.shadow} onchange={save} />{t('Ombra dietro il testo')}</label>
              {#if theme.shadow}
                <label class="row">{t('Colore ombra')}<input type="color" value={v('shadow_color')} oninput={(e) => set('shadow_color', e.currentTarget.value)} /></label>
                <label>{t('Intensità ombra')} {v('shadow_opacity')}%<input type="range" min="0" max="100" step="5" value={v('shadow_opacity')} oninput={(e) => set('shadow_opacity', +e.currentTarget.value)} /></label>
                <label>{t('Sfumatura ombra')} {v('shadow_blur')}<input type="range" min="0" max="50" value={v('shadow_blur')} oninput={(e) => set('shadow_blur', +e.currentTarget.value)} /></label>
                <label>{t('Distanza ombra')} {v('shadow_distance')}<input type="range" min="0" max="30" value={v('shadow_distance')} oninput={(e) => set('shadow_distance', +e.currentTarget.value)} /></label>
              {/if}
            </fieldset>

            <fieldset>
              <legend>{t('Disposizione')}</legend>
              <label>{t('Allineamento')}
                <select value={v('align')} onchange={(e) => set('align', e.currentTarget.value)}>
                  <option value="center">{t('Al centro')}</option>
                  <option value="left">{t('A sinistra')}</option>
                  <option value="right">{t('A destra')}</option>
                </select>
              </label>
              <label>{t('Posizione verticale')}
                <select value={v('valign')} onchange={(e) => set('valign', e.currentTarget.value)}>
                  <option value="middle">{t('Al centro')}</option>
                  <option value="top">{t('In alto')}</option>
                  <option value="bottom">{t('In basso')}</option>
                </select>
              </label>
              <label>{t('Interlinea')} {v('line_height')}%<input type="range" min="70" max="200" step="5" value={v('line_height')} oninput={(e) => set('line_height', +e.currentTarget.value)} /></label>
              <label>{t('Spaziatura lettere')} {v('letter_spacing')}<input type="range" min="-5" max="30" value={v('letter_spacing')} oninput={(e) => set('letter_spacing', +e.currentTarget.value)} /></label>
              <label class="row"><input type="checkbox" checked={v('band')} onchange={(e) => set('band', e.currentTarget.checked)} />{t('Fascia dietro il testo')}</label>
              {#if v('band')}
                <label class="row">{t('Colore fascia')}<input type="color" value={v('band_color')} oninput={(e) => set('band_color', e.currentTarget.value)} /></label>
                <label>{t('Opacità fascia')} {v('band_opacity')}%<input type="range" min="0" max="100" step="5" value={v('band_opacity')} oninput={(e) => set('band_opacity', +e.currentTarget.value)} /></label>
              {/if}
            </fieldset>

            <fieldset>
              <legend>{t('Riferimento')}</legend>
              <label class="row"><input type="checkbox" checked={theme.ref_show ?? true} onchange={(e) => ((theme.ref_show = e.currentTarget.checked), save())} />{t('Mostra il riferimento')}</label>
              <p class="hint sub">{t('Il versetto, oppure numero, titolo e raccolta del canto.')}</p>
              {#if theme.ref_show ?? true}
                <label>{t('Posizione')}
                  <select value={theme.ref_position ?? 'bottom'} onchange={(e) => ((theme.ref_position = e.currentTarget.value), save())}>
                    <option value="bottom">{t('In basso')}</option>
                    <option value="top">{t('In alto')}</option>
                  </select>
                </label>
                <label>{t('Allineamento')}
                  <select value={theme.ref_align ?? 'center'} onchange={(e) => ((theme.ref_align = e.currentTarget.value), save())}>
                    <option value="center">{t('Al centro')}</option>
                    <option value="left">{t('A sinistra')}</option>
                    <option value="right">{t('A destra')}</option>
                  </select>
                </label>
                <label>{t('Grandezza')} {theme.ref_size ?? 100}%<input type="range" min="50" max="200" step="5" value={theme.ref_size ?? 100} oninput={(e) => ((theme.ref_size = +e.currentTarget.value), save())} /></label>
              {/if}
            </fieldset>

            <fieldset>
              <legend>{t('Transizione')}</legend>
              <label>{t('Cambio diapositiva')}
                <select value={theme.transition ?? 'fade'} onchange={(e) => ((theme.transition = e.currentTarget.value), save())}>
                  <option value="fade">{t('Dissolvenza')}</option>
                  <option value="rise">{t('Dissolvenza dal basso')}</option>
                  <option value="none">{t('Nessuna (stacco netto)')}</option>
                </select>
              </label>
              {#if (theme.transition ?? 'fade') !== 'none'}
                <label>{t('Durata')} {((theme.transition_ms ?? 400) / 1000).toLocaleString(locale, { minimumFractionDigits: 2, maximumFractionDigits: 2 })} s<input type="range" min="100" max="2000" step="50" value={theme.transition_ms ?? 400} oninput={(e) => ((theme.transition_ms = +e.currentTarget.value), save())} /></label>
              {/if}
              <button onclick={tryTransition}><Icon name="play" />{t("Prova nell'anteprima")}</button>
            </fieldset>

            <fieldset>
              <legend>{t('Sfondo')}</legend>
              <label class="row">{t('Colore')}<input type="color" bind:value={theme.bg_color} oninput={save} /></label>
              <div class="row">
                <label class="file"><Icon name="image" />{t(theme.bg_image ? 'Cambia immagine' : 'Scegli immagine')}<input type="file" accept="image/png,image/jpeg,image/webp,image/gif" onchange={(e) => upload(e, 'bg_image')} /></label>
                {#if theme.bg_image}<button onclick={() => ((theme.bg_image = ''), save())}><Icon name="x" />{t('Togli immagine')}</button>{/if}
              </div>
              {#if theme.bg_image}
                <label>{t('Sfocatura')} {theme.blur}<input type="range" min="0" max="40" bind:value={theme.blur} oninput={save} /></label>
                <label>{t('Luminosità')} {theme.brightness}%<input type="range" min="20" max="200" step="5" bind:value={theme.brightness} oninput={save} /></label>
              {/if}
              <label class="row">{t('Velatura')}<input type="color" bind:value={theme.tint} oninput={save} /></label>
              <label>{t('Intensità velatura')} {theme.tint_strength}%<input type="range" min="0" max="100" step="5" bind:value={theme.tint_strength} oninput={save} /></label>
            </fieldset>

            <fieldset>
              <legend>{t('Logo (pulsante Logo)')}</legend>
              <div class="row">
                <label class="file"><Icon name="image" />{t(theme.logo ? 'Cambia logo' : 'Scegli logo')}<input type="file" accept="image/png,image/jpeg,image/webp,image/gif" onchange={(e) => upload(e, 'logo')} /></label>
                {#if theme.logo}<button onclick={() => ((theme.logo = ''), save())}><Icon name="x" />{t('Togli logo')}</button>{/if}
              </div>
            </fieldset>
            {#if uploadError}<p class="error">{uploadError}</p>{/if}

            <div class="row wide">
              <button onclick={() => addTheme(theme)}><Icon name="copy" />{t('Duplica')}</button>
              {#if s.themes.length > 1}
                {#if confirmDelete}
                  <span>{t('Eliminare «{name}»?', { name: theme.name })}</span>
                  <button class="on" onclick={removeTheme}><Icon name="trash" />{t('Sì, elimina')}</button>
                  <button onclick={() => (confirmDelete = false)}>{t('No')}</button>
                {:else}
                  <button onclick={() => (confirmDelete = true)}><Icon name="trash" />{t('Elimina')}</button>
                {/if}
              {/if}
              <button aria-expanded={!!versions} onclick={showVersions}><Icon name="history" />{t('Cronologia')}</button>
            </div>
            {#if versions}
              <div class="versions wide">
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
          </div>
        </div>
      {/if}
    </div>
  {:else if tab === 'defaults'}
    <div class="page">
      <p class="hint">{t('Quando un canto o un versetto va in onda usa questo tema. Dalla schermata principale puoi cambiarlo al volo.')}</p>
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
        {#each books as b (b.name)}
          <span>{b.name}</span>
          <select value={s.book_themes[b.name] ?? ''} onchange={(e) => setBook(b.name, e.currentTarget.value)}>
            <option value="">{t('Come il predefinito')}</option>
            {#each s.themes as th (th.id)}<option value={th.id}>{th.name}</option>{/each}
          </select>
        {/each}
      </div>
    </div>
  {:else if tab === 'general'}
    <div class="page">
      <!-- Named in both languages: whoever can't read the current one still finds it. -->
      <h3 class="first"><label for="ui-lang">Lingua · Language</label></h3>
      <p class="hint">{t('La lingua dei menu su questo PC. Canti e Bibbia restano nella loro lingua.')}</p>
      <select id="ui-lang" class="lang" value={choice} onchange={(e) => setLang(e.currentTarget.value)}>
        <option value="">{t('Lingua del sistema')}</option>
        <option value="it">Italiano</option>
        <option value="en">English</option>
      </select>
    </div>
  {:else if tab === 'import'}
    <Import />
  {:else if tab === 'sync'}
    <div class="page">
      <p class="hint">
        {t('Canti, Bibbia e temi passano da una cartella condivisa che un altro programma tiene allineata tra i PC (Google Drive per desktop, un NAS, Dropbox, Syncthing…). Scegli la stessa cartella su ogni PC. Lo schermo del proiettore resta una scelta di ogni PC.')}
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
          <button onclick={() => post('/api/sync/now', {})}><Icon name="refresh" />{t('Sincronizza ora')}</button>
          <button onclick={() => post('/api/sync/stop', {})}><Icon name="x" />{t('Smetti di sincronizzare')}</button>
        {/if}
      </div>
      {#if syncError}<p class="error">{syncError}</p>{/if}

      <h3>{t('Registro')}</h3>
      <p class="hint">{t('Cosa ha fatto ogni sincronizzazione da quando il programma è aperto, la più recente in alto.')}</p>
      {#each log as r (r.at)}
        <div class="round">
          <div class="round-head"><b>{new Date(r.at).toLocaleString(locale, { dateStyle: 'medium', timeStyle: 'medium' })}</b><span>{r.error ? t('Errore') : summary(r)}</span></div>
          {#if r.error}<p class="error">{tError(r.error)}</p>{/if}
          {#if r.applied.length}
            <ul>
              {#each r.applied as a (a.hlc)}
                <li class:old={!a.current}>
                  <span class="tag">{tag(a)}</span>
                  <span>{a.label}{#if !a.current}<small> · {t('più vecchia della versione già qui: resta solo nella cronologia')}</small>{/if}</span>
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
        <h3 class="first">{t('Proiettore')}</h3>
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
      <h3>{t("All'avvio")}</h3>
      <p class="hint">{t("Cosa mostra il proiettore all'avvio del programma.")}</p>
      <div class="monitors">
        {#each [['blank', t('Schermo vuoto'), t('Niente sul proiettore finché non mandi qualcosa')], ['logo', t('Logo'), t('Il logo del tema predefinito')], ['theme', t('Sfondo del tema'), t('Lo sfondo del tema predefinito, senza testo')]] as [v, label, info] (v)}
          <label class="mon" class:cur={s.startup_screen === v}>
            <input type="radio" name="start" value={v} bind:group={s.startup_screen} onchange={save} />
            <span><b>{label}</b><small>{info}</small></span>
          </label>
        {/each}
      </div>
    </div>
  {/if}
</div>

<style>
  .overlay { position: fixed; inset: 0; z-index: 10; background: var(--bg); display: flex; flex-direction: column; }
  header { height: 64px; flex: none; display: flex; align-items: center; gap: 20px; padding: 0 20px; background: var(--panel); border-bottom: 1px solid var(--border); }
  header b { font-size: 1.1rem; }
  .tabs { display: flex; gap: 4px; padding: 4px; background: var(--chip); border-radius: 10px; }
  .tabs button { height: 40px; padding: 0 18px; border: 0; background: transparent; font-weight: 600; white-space: nowrap; }
  .tabs button small { margin-left: 6px; opacity: .6; font-weight: 400; }
  /* Six tabs with Italian labels need ~1560px with the key hints: below that drop them (still in the ? sheet) and tighten. */
  @media (max-width: 1560px) { .tabs button small { display: none; } .tabs button { padding: 0 12px; } header { gap: 12px; } }
  /* Below 1250px the icons go too, and below 1050px the padding shrinks, or Chiudi is pushed off screen at the 960px minimum. */
  @media (max-width: 1250px) { .tabs button :global(.icon) { display: none; } }
  @media (max-width: 1050px) { .tabs button { padding: 0 8px; } header { gap: 8px; padding: 0 12px; } }
  .tabs button.primary { background: var(--accent); color: #fff; }
  .grow { flex: 1; }
  .status { color: var(--muted); font-size: 0.9rem; }
  .status.err, .error { color: var(--live-ink); font-weight: 600; }
  .close { height: 44px; padding: 0 20px; font-weight: 700; }
  .lang { width: auto; min-width: 240px; }
  .empty { margin: auto; color: var(--muted); }
  button { min-height: 40px; padding: 0 14px; }

  .themes { flex: 1; min-height: 0; display: grid; grid-template-columns: 280px minmax(0, 1fr); }
  aside { overflow-y: auto; padding: 16px; display: flex; flex-direction: column; gap: 8px; background: var(--panel); border-right: 1px solid var(--border); }
  .item { display: flex; gap: 12px; align-items: center; padding: 8px; text-align: left; }
  .item.cur { border: 2px solid var(--accent); background: var(--accent-soft); padding: 7px; }
  .mini { width: 72px; aspect-ratio: 16 / 9; flex: none; border-radius: 6px; overflow: hidden; outline: 1px solid var(--border); }
  .meta { display: flex; flex-direction: column; min-width: 0; }
  .meta small { color: var(--muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .item .meta { flex: 1; }
  .item.gone, .versions .item { border: 1px solid var(--border); border-radius: 10px; }
  .versions { display: flex; flex-direction: column; gap: 8px; max-height: 420px; overflow-y: auto; }
  .plain { border-color: transparent; background: transparent; color: var(--muted); }
  .item.gone { flex-wrap: wrap; }
  .item.gone button { flex: 1 0 100%; }

  .editor { overflow-y: auto; padding: 20px; display: flex; flex-direction: column; gap: 16px; }
  /* Not a grid: Screen uses size containment, and a grid row sized from its content collapses to 0 under it. */
  .previews { display: flex; gap: 20px; align-items: flex-start; flex: none; }
  .pv { flex: 2 1 0; min-width: 0; display: flex; flex-direction: column; gap: 6px; }
  .pv.small { flex: 1 1 0; }
  .preview { aspect-ratio: 16 / 9; border-radius: 10px; overflow: hidden; outline: 1px solid var(--border); }
  .cap { font-size: 0.75rem; font-weight: 700; letter-spacing: 0.04em; text-transform: uppercase; color: var(--muted); }
  .hint.sub { margin: -6px 0 0; font-size: 0.85rem; }
  .form { display: grid; grid-template-columns: repeat(auto-fit, minmax(260px, 1fr)); gap: 16px; align-items: start; }
  .wide { grid-column: 1 / -1; }
  fieldset { border: 1px solid var(--border); border-radius: 12px; padding: 12px 14px 14px; margin: 0; display: flex; flex-direction: column; gap: 12px; background: var(--panel); }
  legend { font-weight: 700; padding: 0 6px; }
  label { display: flex; flex-direction: column; gap: 6px; font-weight: 500; }
  .row { display: flex; flex-direction: row; align-items: center; gap: 10px; flex-wrap: wrap; }
  input[type='range'] { -webkit-appearance: none; appearance: none; height: 28px; padding: 0; border: 0; background: transparent; }
  input[type='range']::-webkit-slider-runnable-track { height: 6px; border-radius: 3px; background: var(--border); }
  input[type='range']::-webkit-slider-thumb { -webkit-appearance: none; appearance: none; width: 20px; height: 20px; margin-top: -7px; border-radius: 50%; background: var(--accent); border: 2px solid var(--panel); box-shadow: 0 0 0 1px var(--accent); }
  input[type='range']::-moz-range-track { height: 6px; border-radius: 3px; background: var(--border); }
  input[type='range']::-moz-range-thumb { width: 16px; height: 16px; border-radius: 50%; background: var(--accent); border: 2px solid var(--panel); }
  input[type='color'] { width: 56px; height: 40px; padding: 2px; }
  input[type='checkbox'], input[type='radio'] { width: 22px; height: 22px; accent-color: var(--accent); }
  .file { position: relative; display: inline-flex; flex-direction: row; align-items: center; min-height: 40px; padding: 0 14px; border: 1px solid var(--accent); border-radius: 10px; color: var(--accent-ink); font-weight: 600; cursor: pointer; gap: 8px; }
  .file input { position: absolute; inset: 0; opacity: 0; cursor: pointer; }
  .file:focus-within { outline: 3px solid var(--accent); outline-offset: 2px; }

  .page { overflow-y: auto; padding: 24px; }
  .hint { color: var(--muted); margin-top: 0; }
  .actions { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 20px; }
  .path { overflow-wrap: anywhere; }
  h3 { margin: 28px 0 4px; }
  h3.first { margin-top: 0; }
  .h3row h3 { margin: 0; }
  .spin :global(.icon) { animation: spin .6s linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
  @media (prefers-reduced-motion: reduce) { .spin :global(.icon) { animation-duration: 2s; } }
  .id { color: var(--muted); font-family: ui-monospace, monospace; }
  .round { border: 1px solid var(--border); border-radius: 10px; padding: 10px 12px; margin-bottom: 8px; }
  .round-head { display: flex; flex-wrap: wrap; gap: 4px 12px; align-items: baseline; }
  .round-head span { color: var(--muted); }
  .round ul { list-style: none; margin: 8px 0 0; padding: 0; display: flex; flex-direction: column; gap: 4px; }
  .round li { display: flex; gap: 10px; align-items: baseline; }
  .round li > span:nth-child(2) { flex: 1; min-width: 0; }
  .round li.old { color: var(--muted); }
  .round small { color: var(--muted); }
  .tag { flex: none; font-size: 0.8rem; font-weight: 600; padding: 1px 8px; border-radius: 6px; background: var(--chip); }
  .round .error { margin: 6px 0 0; }
  .grid { display: grid; grid-template-columns: minmax(0, max-content) minmax(0, 420px); gap: 10px 32px; align-items: center; }
  .monitors { display: flex; flex-direction: column; gap: 10px; }
  .mon { flex-direction: row; align-items: center; gap: 14px; padding: 14px; border: 1px solid var(--control-border); border-radius: 12px; background: var(--panel); cursor: pointer; }
  .mon.cur { border: 2px solid var(--accent); background: var(--accent-soft); padding: 13px; }
  .mon span { display: flex; flex-direction: column; }
  .mon small { color: var(--muted); }
</style>
