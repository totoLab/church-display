<script>
  import { t, plural } from './i18n.js';
  import Icon from './Icon.svelte';
  import { live, syncText, syncShown, awayPrompt } from './live.svelte.js';
  // Sync and phone indicators, in the operator header and in Settings (which covers it).
</script>

<!-- Own box with its own gap: placed straight in a header, the spacing came from that header's gap and differed between the operator and Settings. -->
<span class="live">
{#if live.sync.state === 'away'}
  <button class="status paused" title={syncText(live.sync)} onclick={() => (awayPrompt.later = false)}><span class="sync err"><Icon name="cloud-off" /></span>{t('Sincronizzazione in pausa')}</button>
{:else if live.sync.folder}
  <span class="status" title={syncText(live.sync)}><span class="sync" class:spin={live.sync.state !== 'error' && (syncShown.progress != null || !live.sync.last)} class:err={live.sync.state === 'error'}><Icon name={live.sync.state === 'error' ? 'cloud-off' : syncShown.progress != null || !live.sync.last ? 'cloud-sync' : 'cloud-check'} /></span>{syncShown.progress != null ? t('Sincronizzo… {n}%', { n: syncShown.progress }) : live.sync.state === 'error' ? t('Non sincronizzato') : live.sync.last ? t('Sincronizzato') : t('Sincronizzo…')}</span>
{/if}
{#if live.connected && live.remote_off}
<span class="status remote-off" title={t('Impostazioni → Generale → Telecomando')}><i class="dot off"></i>{t('Telecomando disattivato')}</span>
{:else}
<span class="status" title={live.connected ? plural(live.phones, '{n} telefono connesso come telecomando', '{n} telefoni connessi come telecomando') : t('Il core non risponde')}><i class="dot" class:ok={live.connected}></i>{live.connected ? plural(live.phones, '{n} telefono', '{n} telefoni') : t('non connesso')}</span>
{/if}
</span>

<style>
  .live { display: flex; align-items: center; gap: 20px; min-width: 0; }
  .status { display: flex; align-items: center; gap: 8px; color: var(--muted); font-size: 0.9rem; min-width: 0; white-space: nowrap; }
  .paused { background: none; border: 0; padding: 0; cursor: pointer; color: var(--live); font: inherit; font-size: 0.9rem; }
  .dot { flex: none; width: 10px; height: 10px; border-radius: 50%; background: var(--live); }
  .dot.ok { background: var(--ok); }
  /* Off on purpose, not a fault: hollow grey, not the red of «non connesso». */
  .dot.off { background: none; border: 2px solid var(--muted); box-sizing: border-box; }
  .sync { display: flex; color: var(--ok); }
  .sync.err { color: var(--live); }
  /* Only the arrows turn (every path but the cloud outline, the 3rd), around their own centre. */
  .sync.spin { color: var(--muted); }
  .sync.spin :global(path:not(:nth-child(3))) { transform-box: view-box; transform-origin: 12px 16px; animation: spin 1s linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
  @media (prefers-reduced-motion: reduce) { .sync.spin :global(path) { animation-duration: 3s; } }
</style>
