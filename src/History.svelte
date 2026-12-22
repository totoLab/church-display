<script>
  import Icon from './Icon.svelte';
  import Scope from './Scope.svelte';
  import ChangeDiff from './ChangeDiff.svelte';
  import { t, locale, lang } from './i18n.js';
  import { api, post, live } from './live.svelte.js';
  import { bookColor } from './bookColor.js';
  import { untrack } from 'svelte';

  // Settings → Cronologia: what changed in the last 30 days, here and on the other PCs, one row per item. «Riporta
  // com'era» puts one item back, as a new change; the full history of a song or theme stays in its editor.
  let { themes, defaultTheme } = $props();

  let rows = $state(null);
  let error = $state('');
  let filter = $state('all');
  let ask = $state(''); // the row asking before it deletes something
  let busy = $state(false);

  const FILTERS = [['all', t('Tutto')], ['songs', t('Canti')], ['themes', t('Temi')], ['colors', t('Colori')], ['logos', t('Loghi')]];
  // Per kind: its filter, its icon, and what each action is called.
  const KINDS = {
    song: { in: 'songs', icon: 'music', new: t('Canto nuovo'), edit: t('Canto modificato'), deleted: t('Canto eliminato') },
    theme: { in: 'themes', icon: 'palette', new: t('Tema nuovo'), edit: t('Tema modificato'), deleted: t('Tema eliminato') },
    logo: { in: 'logos', icon: 'image', new: t('Logo nuovo'), edit: t('Logo modificato'), deleted: t('Logo eliminato') },
    default_theme: { in: 'themes', icon: 'list', name: t('Tutto il resto (predefinito)') },
    bible_theme: { in: 'themes', icon: 'list', name: t('Bibbia') },
    pdf_theme: { in: 'themes', icon: 'list', name: t('File') },
    book_theme: { in: 'themes', icon: 'list' },
    book_color: { in: 'colors', icon: 'palette' },
  };
  const MANY = { new: '{n} canti nuovi', edit: '{n} canti modificati', deleted: '{n} canti eliminati' }; // i18n-keys
  const key = (r) => `${r.kind} ${r.id} ${r.hlc}`;
  const themeName = (id) => (id ? (themes.find((x) => x.id === id)?.name ?? t('un tema eliminato')) : t('Come il predefinito'));

  // The rows shown, split by day.
  let days = $derived.by(() => {
    const day = (ms) => new Date(ms).toDateString();
    const [today, yesterday] = [new Date(), new Date()];
    yesterday.setDate(yesterday.getDate() - 1);
    const out = [];
    for (const r of rows ?? []) {
      if (filter !== 'all' && KINDS[r.kind].in !== filter) continue;
      const d = day(r.at);
      if (out.at(-1)?.d !== d) out.push({ d, name: d === day(today) ? t('Oggi') : d === day(yesterday) ? t('Ieri') : new Date(r.at).toLocaleDateString(locale, { dateStyle: 'full' }), rows: [] });
      out.at(-1).rows.push(r);
    }
    return out;
  });

  async function load() {
    const r = await api('/api/changes');
    if (r.error) return (error = r.error);
    rows = r;
  }
  // Anything changed, here or by sync.
  $effect(() => {
    live.library;
    untrack(load);
  });

  // A click on a song, theme or logo shows what changed in it, one at a time (the other rows already say it all).
  let shown = $state(null); // { key, before, after }
  const opens = (r) => r.count === 1 && ['song', 'theme', 'logo'].includes(r.kind);
  async function toggle(r) {
    if (shown?.key === key(r)) return (shown = null);
    const { kind, id, hlc, to } = r;
    const d = await api(`/api/changes/diff?${new URLSearchParams({ kind, id, hlc, to })}`);
    error = d.error ?? '';
    shown = d.error ? null : { key: key(r), before: d.before, after: d.after };
    if (d.error) load();
  }

  const UNDO = lang === 'en' ? 'Undo' : 'Annulla'; // not t(): there «Annulla» is «Cancel»
  let toast = $state(null); // the last change put back, for «Annulla»
  let toastTimer;
  $effect(() => () => clearTimeout(toastTimer));
  async function revert({ kind, id, hlc, to }, redo = false) {
    if (busy) return;
    busy = true;
    const r = await post('/api/changes/revert', { kind, id, hlc, to }).finally(() => (busy = false));
    ask = '';
    clearTimeout(toastTimer);
    toast = r.error || redo ? null : { kind, id, hlc: r.hlc, to: hlc };
    if (toast) toastTimer = setTimeout(() => (toast = null), 8000);
    error = r.error ?? '';
    if (r.error) load();
  }
</script>

{#snippet value(r, v)}
  {#if r.kind === 'book_color'}<i class="sw" style:background={bookColor(r.id, v)}></i>{:else}{themeName(v)}{/if}
{/snippet}

{#snippet info(r, k)}
  <Icon name={k.icon} />
  <span>
    {#if r.count > 1}
      <b>{t(MANY[r.action], { n: r.count.toLocaleString(locale) })}</b>
    {:else}
      <b>{k.name ?? r.label}</b>
      <span class="what">
        {#if k[r.action]}{k[r.action]}{:else}{r.kind === 'book_color' ? t('Colore') : t('Tema')}: {@render value(r, r.before)} → {@render value(r, r.after)}{/if}
      </span>
    {/if}
    <small>{new Date(r.at).toLocaleTimeString(locale, { timeStyle: 'short' })} · {r.mine ? t('questo PC') : `PC ${r.machine.slice(0, 4)}`}{#if r.count > 1} · {t('per tornare indietro usa un backup')}{/if}</small>
  </span>
{/snippet}

<div class="page">
  <h3>{t('Cronologia')}<Scope who="sync" /></h3>
  <p class="hint">{t('Le modifiche degli ultimi 30 giorni, su questo PC e sugli altri, la più recente in alto.')}</p>
  <div class="filters">
    {#each FILTERS as [id, name] (id)}
      <button class:cur={filter === id} aria-pressed={filter === id} onclick={() => (filter = id)}>{name}</button>
    {/each}
  </div>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  <div class="changes">
    {#each days as { d, name, rows: list } (d)}
      <h4>{name}</h4>
      <ul>
        {#each list as r (key(r))}
          {@const k = KINDS[r.kind]}
          <li>
            {#if opens(r)}
              <button class="open" aria-expanded={shown?.key === key(r)} onclick={() => toggle(r)}>
                <svg class="arrow" aria-hidden="true" viewBox="0 0 24 24" class:turned={shown?.key === key(r)}><path d="M9 18l6-6-6-6" /></svg>
                {@render info(r, k)}
              </button>
            {:else}
              <div class="open">{@render info(r, k)}</div>
            {/if}
            {#if r.count === 1 && ask !== key(r)}
              <button disabled={busy} onclick={() => (r.action === 'new' ? (ask = key(r)) : revert(r))}><Icon name="undo" />{t('Riporta com’era')}</button>
            {/if}
            {#if ask === key(r)}
              <div class="ask">
                <span>{live.sync.folder ? t('Eliminare «{name}» da tutti i PC?', { name: r.label }) : t('Eliminare «{name}»?', { name: r.label })}</span>
                <button class="danger" disabled={busy} onclick={() => revert(r)}><Icon name="trash" />{t('Sì, elimina')}</button>
                <button onclick={() => (ask = '')}>{t('No')}</button>
              </div>
            {/if}
            {#if shown?.key === key(r)}
              <div class="whole"><ChangeDiff kind={r.kind} before={shown.before} after={shown.after} {defaultTheme} /></div>
            {/if}
          </li>
        {/each}
      </ul>
    {:else}
      {#if rows}<p class="hint">{t('Nessuna modifica.')}</p>{/if}
    {/each}
  </div>
</div>
{#if toast}
  <div class="toast" role="status">
    <span>{t('Riportato com’era')}</span>
    <button onclick={() => revert(toast, true)}><Icon name="undo" />{UNDO}</button>
  </div>
{/if}

<style>
  .page { overflow-y: auto; padding: 24px 24px 80px; }
  h3 { margin: 0 0 4px; }
  h4 { margin: 18px 0 0; color: var(--muted); }
  .hint { color: var(--muted); margin: 0 0 12px; }
  .error { color: var(--live-ink); font-weight: 600; }
  button { min-height: 40px; padding: 0 14px; display: inline-flex; align-items: center; gap: 8px; }
  .filters { display: inline-flex; flex-wrap: wrap; gap: 4px; padding: 4px; background: var(--chip); border-radius: 10px; }
  .filters button { min-height: 36px; border: 0; background: transparent; font-weight: 600; padding: 0 12px; }
  .filters button:hover { background: var(--hover); }
  .filters button.cur { background: var(--panel); color: var(--accent-ink); box-shadow: 0 1px 3px rgb(0 0 0 / .15); }
  .changes { max-width: 820px; }
  .changes .hint { margin-top: 18px; }
  ul { list-style: none; margin: 0; padding: 0; }
  li { display: grid; grid-template-columns: minmax(0, 1fr) auto; align-items: center; gap: 4px 12px; min-height: 58px; padding: 8px 0; border-bottom: 1px solid var(--border); }
  .open { display: flex; align-items: center; justify-content: flex-start; gap: 12px; min-height: 44px; padding: 2px 8px 2px 32px; text-align: left; font-weight: 400; border: 0; background: transparent; }
  button.open { padding-left: 4px; }
  button.open:hover { background: var(--hover); }
  .open > :global(.icon) { color: var(--muted); }
  .open > span { min-width: 0; }
  .arrow { width: 16px; height: 16px; flex: none; fill: none; stroke: var(--muted); stroke-width: 2.5; stroke-linecap: round; stroke-linejoin: round; transition: transform 0.15s; }
  .arrow.turned { transform: rotate(90deg); }
  @media (prefers-reduced-motion: reduce) { .arrow { transition: none; } }
  .whole { grid-column: 1 / -1; }
  li b { overflow-wrap: anywhere; }
  .what { margin-left: 6px; }
  small { display: block; color: var(--muted); }
  .sw { display: inline-block; width: 16px; height: 16px; border-radius: 4px; border: 1px solid var(--border); vertical-align: -3px; }
  .ask { grid-column: 1 / -1; display: flex; flex-wrap: wrap; align-items: center; gap: 8px; padding: 8px 10px; border-radius: 10px; background: var(--live-bg); }
  .ask span { flex: 1 1 260px; }
  .danger { color: var(--live-ink); font-weight: 600; }
</style>
