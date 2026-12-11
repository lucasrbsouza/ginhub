<script lang="ts">
  import { ArrowUpCircle, Pin, CircleAlert, CircleCheck } from '@lucide/svelte';
  import Badge from '../ds/Badge.svelte';
  import type { UpdateInfo } from '../api/types';
  import { t } from '../i18n/index.svelte';
  import { versionLabel } from '../utils/format';

  let { update, compact = false }: { update: UpdateInfo; compact?: boolean } = $props();
  const target = $derived(versionLabel(update.available_version, update.available_commit));
</script>

{#if update.status === 'available'}
  <Badge tone="warn" icon={ArrowUpCircle}>
    {compact || !target ? t('updates.status.available') : t('updates.to_version', { version: target })}
  </Badge>
{:else if update.status === 'pinned_newer'}
  <Badge tone="outline" icon={Pin}>{t('updates.status.pinned_newer')}</Badge>
{:else if update.status === 'error'}
  <span title={update.error ?? undefined}>
    <Badge tone="danger" icon={CircleAlert}>{t('updates.status.error')}</Badge>
  </span>
{:else if update.status === 'up_to_date'}
  {#if !compact}<Badge tone="ok" icon={CircleCheck}>{t('updates.status.up_to_date')}</Badge>{:else}<span
      class="muted small"
    >
      {t('updates.status.up_to_date')}
    </span>{/if}
{:else if update.status === 'not_checkable'}
  <span class="muted small" title={update.error ?? undefined}>{t('updates.status.not_checkable')}</span>
{:else}
  <span class="muted small">{t('updates.status.unknown')}</span>
{/if}

<style>
  .small {
    font-size: var(--text-xs);
  }
</style>
