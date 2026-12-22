<script>
  // Who a setting applies to, as icons; the words are the tooltip and what a screen reader says.
  import Icon from './Icon.svelte';
  import { t } from './i18n.js';

  let { who } = $props();

  const SCOPES = {
    pc: ['Solo questo PC', ['monitor']],
    phones: ['Questo PC e i suoi telefoni', ['monitor', 'phone']],
    sync: ['Tutti i PC sincronizzati', ['cloud']],
  };
  const [label, icons] = $derived(SCOPES[who]);
</script>

<small class="scope" role="img" aria-label={t(label)} title={t(label)}>{#each icons as name (name)}<Icon {name} />{/each}</small>
