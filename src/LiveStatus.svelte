<script>
  import { t, plural } from './i18n.js';
  import { live, syncText } from './live.svelte.js';
  // Sync and phone indicators, in the operator header and in Settings (which covers it).
</script>

<!-- Own box with its own gap: placed straight in a header, the spacing came from that header's gap and differed between the operator and Settings. -->
<span class="live">
{#if live.sync.folder}
  <span class="status" title={syncText(live.sync)}><i class="dot" class:ok={live.sync.state === 'ok'}></i>{live.sync.progress != null ? t('Sincronizzo… {n}%', { n: live.sync.progress }) : live.sync.state === 'error' ? t('Non sincronizzato') : live.sync.last ? t('Sincronizzato') : t('Sincronizzo…')}</span>
{/if}
<span class="status" title={live.connected ? plural(live.phones, '{n} telefono connesso come telecomando', '{n} telefoni connessi come telecomando') : t('Il core non risponde')}><i class="dot" class:ok={live.connected}></i>{live.connected ? plural(live.phones, '{n} telefono', '{n} telefoni') : t('non connesso')}</span>
</span>

<style>
  .live { display: flex; align-items: center; gap: 20px; min-width: 0; }
  .status { display: flex; align-items: center; gap: 8px; color: var(--muted); font-size: 0.9rem; min-width: 0; white-space: nowrap; }
  .dot { flex: none; width: 10px; height: 10px; border-radius: 50%; background: var(--live); }
  .dot.ok { background: var(--ok); }
</style>
