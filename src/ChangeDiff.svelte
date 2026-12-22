<script module>
  // Lines of `a` and `b` as { op: ' ' | '-' | '+', line }, from their longest common subsequence.
  // ponytail: O(n·m) table, fine for songs (hundreds of lines at most).
  export function diffLines(a, b) {
    const len = Array.from({ length: a.length + 1 }, () => new Array(b.length + 1).fill(0));
    for (let i = a.length - 1; i >= 0; i--)
      for (let j = b.length - 1; j >= 0; j--) len[i][j] = a[i] === b[j] ? len[i + 1][j + 1] + 1 : Math.max(len[i + 1][j], len[i][j + 1]);
    const out = [];
    let i = 0, j = 0;
    while (i < a.length || j < b.length) {
      if (i < a.length && j < b.length && a[i] === b[j]) out.push({ op: ' ', line: a[i] }), i++, j++;
      else if (i < a.length && (j === b.length || len[i + 1][j] >= len[i][j + 1])) out.push({ op: '-', line: a[i++] });
      else out.push({ op: '+', line: b[j++] });
    }
    return out;
  }
</script>

<script>
  import Screen, { DEFAULT } from './Screen.svelte';
  import { t } from './i18n.js';
  import { assetUrl } from './live.svelte.js';

  // A row of Cronologia opened: the item before and after the change (null = not there). Songs line by line, themes and
  // logos as they look on screen plus the settings that changed.
  let { kind, before, after, defaultTheme } = $props();

  const yes = (v) => (v ? t('sì') : t('no'));
  const pct = (v) => `${v}%`;
  const one = (o) => (v) => o[v] ?? v;
  const H = { center: t('Al centro'), left: t('A sinistra'), right: t('A destra') };
  const V = { middle: t('Al centro'), top: t('In alto'), bottom: t('In basso') };
  const ref = (s) => `${t('Riferimento')}: ${s}`;
  // Every setting, in the editor's order and with its labels: [label, how to write the value ('color' and 'image' are drawn)].
  const FIELDS = {
    song: { title: [t('Titolo')], number: [t('Numero')], book: [t('Raccolta')] },
    theme: {
      name: [t('Nome')], font: [t('Carattere'), one({ sans: t('Senza grazie'), serif: t('Con grazie'), condensed: t('Stretto') })],
      weight: [t('Spessore'), one({ light: t('Sottile'), normal: t('Normale'), bold: t('Grassetto') })], size: [t('Grandezza'), pct],
      color: [`${t('Testo')}: ${t('Colore')}`, 'color'], italic: [t('Corsivo'), yes], uppercase: [t('TUTTO MAIUSCOLO'), yes],
      outline: [t('Contorno')], outline_color: [t('Colore contorno'), 'color'], shadow: [t('Ombra dietro il testo'), yes],
      shadow_color: [t('Colore ombra'), 'color'], shadow_opacity: [t('Intensità ombra'), pct], shadow_blur: [t('Sfumatura ombra')], shadow_distance: [t('Distanza ombra')],
      align: [t('Allineamento'), one(H)], valign: [t('Posizione verticale'), one(V)], line_height: [t('Interlinea'), pct], letter_spacing: [t('Spaziatura lettere')],
      band: [t('Fascia dietro il testo'), yes], band_color: [t('Colore fascia'), 'color'], band_opacity: [t('Opacità fascia'), pct],
      bg_color: [`${t('Sfondo')}: ${t('Colore')}`, 'color'], bg_image: [`${t('Sfondo')}: ${t('immagine')}`, 'image'], blur: [t('Sfocatura')], brightness: [t('Luminosità'), pct],
      tint: [t('Velatura'), 'color'], tint_strength: [t('Intensità velatura'), pct],
      ref_show: [t('Mostra il riferimento'), yes], ref_position: [ref(t('Posizione')), one(V)], ref_align: [ref(t('Allineamento')), one(H)], ref_size: [ref(t('Grandezza')), pct],
      transition: [t('Cambio diapositiva'), one({ fade: t('Dissolvenza'), rise: t('Dissolvenza dal basso'), none: t('Nessuna (stacco netto)') })], transition_ms: [t('Durata'), (v) => `${v / 1000} s`],
    },
    logo: { name: [t('Nome')], image: [t('immagine'), 'image'], full: [t('A schermo intero'), yes], plain: [t('Sfondo del tema predefinito (invece del nero)'), (v) => yes(!v)] },
  };
  // Themes saved before a setting existed lack it: they had its default.
  const val = (x, k) => x[k] ?? (kind === 'theme' ? DEFAULT[k] : undefined);
  let fields = $derived(before && after ? Object.entries(FIELDS[kind]).filter(([k]) => val(before, k) !== val(after, k)) : []);
  // Section labels are lines too; \u0000 tells them from lyrics.
  const lines = (s) => (s?.sections ?? []).flatMap((x) => ['\u0000' + x.label, ...x.text.split('\n')]);
  let lyrics = $derived(kind === 'song' ? diffLines(lines(before), lines(after)) : []);
</script>

{#snippet text(l)}{#if l.startsWith('\u0000')}<b>{l.slice(1)}</b>{:else}{l || '\u00a0'}{/if}{/snippet}
{#snippet value(how, v)}
  {#if how === 'color'}<i class="sw" style:background={v}></i>{v}
  {:else if how === 'image'}{#if v}<img src={assetUrl(v)} alt="" />{:else}{t('nessuna')}{/if}
  {:else}{how ? how(v) : v}{/if}
{/snippet}

<div class="diff">
  {#if kind !== 'song'}
    <div class="shots">
      {#each [[t('Prima'), before], [t('Dopo'), after]].filter(([, x]) => x) as [name, x] (name)}
        <figure>
          <div class="shot">{#if kind === 'theme'}<Screen theme={x} text={t('Testo')} reference={t('Riferimento')} />{:else}<Screen logo logoArt={x} logoBg={defaultTheme} />{/if}</div>
          <figcaption>{name}</figcaption>
        </figure>
      {/each}
    </div>
  {/if}
  {#if fields.length}
    <dl class="fields">
      {#each fields as [k, [label, how]] (k)}
        <dt>{label}</dt>
        <dd>{@render value(how, val(before, k))} <span aria-hidden="true">→</span> {@render value(how, val(after, k))}</dd>
      {/each}
    </dl>
  {/if}
  {#if kind === 'song'}
    <div class="lines">
      {#each lyrics as { op, line }, i (i)}
        {#if op === '-'}<del>{@render text(line)}</del>{:else if op === '+'}<ins>{@render text(line)}</ins>{:else}<div>{@render text(line)}</div>{/if}
      {/each}
    </div>
  {/if}
</div>

<style>
  .diff { display: flex; flex-direction: column; gap: 12px; padding: 12px 14px; border: 1px solid var(--border); border-radius: 10px; background: var(--panel); }
  .shots { display: flex; flex-wrap: wrap; gap: 12px; }
  figure { margin: 0; width: 240px; max-width: 100%; }
  .shot { width: 100%; aspect-ratio: 16 / 9; border-radius: 8px; overflow: hidden; outline: 1px solid var(--border); }
  figcaption { margin-top: 4px; color: var(--muted); font-size: 0.875rem; }
  .fields { display: grid; grid-template-columns: max-content minmax(0, 1fr); gap: 4px 16px; margin: 0; }
  dt { color: var(--muted); }
  dd { margin: 0; overflow-wrap: anywhere; }
  .sw { display: inline-block; width: 16px; height: 16px; margin-right: 6px; border-radius: 4px; border: 1px solid var(--border); vertical-align: -3px; }
  img { height: 32px; max-width: 72px; object-fit: contain; vertical-align: middle; }
  .lines > * { display: block; padding: 1px 8px 1px 26px; text-indent: -18px; text-decoration: none; overflow-wrap: anywhere; }
  .lines > ::before { content: ''; display: inline-block; width: 18px; text-indent: 0; font-weight: 700; }
  /* A sign as well as a colour, for whoever can't tell red from green. */
  del { background: color-mix(in srgb, var(--live) 16%, transparent); }
  del::before { content: '−' !important; }
  ins { background: color-mix(in srgb, var(--ok) 16%, transparent); }
  ins::before { content: '+' !important; }
</style>
