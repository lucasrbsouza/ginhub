<script lang="ts">
  import { i18n, t } from '../i18n/index.svelte';

  interface Props {
    iso: string | null | undefined;
    confidence?: 'proven' | 'estimated' | 'unknown' | null;
    source?: string | null;
    mode?: 'relative' | 'absolute' | 'date';
  }
  let { iso, confidence = null, source = null, mode = 'relative' }: Props = $props();
  const absolute = $derived(i18n.dateTime(iso));
  const shown = $derived(mode === 'relative' ? i18n.relative(iso) : mode === 'date' ? i18n.date(iso) : absolute);
  const tip = $derived(
    [absolute, confidence ? t(`dates.confidence.${confidence}`) : null, source].filter(Boolean).join('\n'),
  );
</script>

{#if !iso || confidence === 'unknown'}
  <span class="unknown">{t('dates.unknown')}</span>
{:else}
  <time datetime={iso} title={tip}>
    {shown}{#if confidence === 'estimated'}<span class="est"> {t('dates.estimated_suffix')}</span>{/if}
  </time>
{/if}

<style>
  time {
    white-space: nowrap;
  }
  .est {
    color: var(--c-warn);
    font-size: 0.92em;
  }
  .unknown {
    color: var(--c-muted);
    font-style: italic;
  }
</style>
