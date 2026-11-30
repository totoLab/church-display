<script>
  import Icon from './Icon.svelte';
  import { t } from './i18n.js';
  // Songbook picker: the existing songbooks, or "+ Nuova raccolta…" to type a new name.
  // A songbook exists as soon as one song is saved in it.
  let { value = $bindable(''), books = [], startNew = false, label = t('Raccolta') } = $props();
  const NEW = '\u0001new';
  // Only the initial value matters: after that the user toggles it.
  // svelte-ignore state_referenced_locally
  let typing = $state(startNew);
  let input = $state();
  $effect(() => {
    if (typing) input?.focus();
  });

  function pick(e) {
    if (e.currentTarget.value === NEW) {
      typing = true;
      value = '';
    } else value = e.currentTarget.value;
  }
</script>

{#if typing}
  <div class="row">
    <input bind:this={input} bind:value aria-label={t('Nome della nuova raccolta')} placeholder={t('Nome della nuova raccolta')} />
    {#if books.length}<button onclick={() => ((typing = false), (value = books[0].name))}><Icon name="list" />{t('Elenco')}</button>{/if}
  </div>
{:else}
  <select {value} onchange={pick} aria-label={label}>
    {#if !value}<option value="" disabled>{t('Scegli una raccolta')}</option>{/if}
    {#each books as b (b.name)}<option value={b.name}>{b.name}</option>{/each}
    {#if value && !books.some((b) => b.name === value)}<option {value}>{value}</option>{/if}
    <option value={NEW}>{t('+ Nuova raccolta…')}</option>
  </select>
{/if}

<style>
  .row { display: flex; gap: 8px; }
  .row button { flex: none; min-height: 44px; padding: 0 14px; font-weight: 600; }
  select { height: 48px; }
</style>
