<script>
  // Who a setting applies to, as icons; the words are the tooltip and what a screen reader says.
  import Icon from './Icon.svelte';
  import { t } from './i18n.js';

  let { who } = $props();

  const SCOPES = {
    pc: [t('Solo questo PC'), ['monitor']],
    phones: [t('Questo PC e i suoi telefoni'), ['monitor', 'phone']],
    sync: [t('Tutti i PC sincronizzati'), ['cloud']],
  };
  const [label, icons] = $derived(SCOPES[who]);
</script>

<small class="scope" role="img" aria-label={label} title={label}>{#each icons as name (name)}<Icon {name} />{/each}</small>
