<script lang="ts">
  import type { Snippet } from 'svelte';
  import { Download, ArrowUpCircle, Trash2, Power, PowerOff, Undo2, Wrench } from '@lucide/svelte';
  import type { Operation } from '../api/types';
  import Badge from '../ds/Badge.svelte';
  import ToolChip from './ToolChip.svelte';
  import ScopeTag from './ScopeTag.svelte';
  import DateValue from './DateValue.svelte';
  import { t } from '../i18n/index.svelte';
  import { serverText } from '../utils/server-text';
  import { shortSha } from '../utils/format';

  let {
    operation: op,
    compact = false,
    actions,
  }: { operation: Operation; compact?: boolean; actions?: Snippet } = $props();
  const icons = {
    install: Download,
    update: ArrowUpCircle,
    remove: Trash2,
    enable: Power,
    disable: PowerOff,
    rollback: Undo2,
    tool_update: Wrench,
  };
  const Icon = $derived(icons[op.kind] ?? Download);
  const tone = $derived(
    op.status === 'succeeded'
      ? 'ok'
      : op.status === 'failed' || op.status === 'interrupted'
        ? 'danger'
        : op.status === 'running' || op.status === 'pending'
          ? 'accent'
          : 'neutral',
  );
</script>

<div class="or" class:compact>
  <span class="icon" aria-hidden="true"><Icon size={17} /></span>
  <div class="main">
    <div class="line">
      <span class="what"><strong>{t(`operations.kinds.${op.kind}`)}</strong> {op.integration_name ?? ''}</span>
      <Badge tone={tone as 'ok' | 'danger' | 'accent' | 'neutral'}>{t(`operations.status.${op.status}`)}</Badge>
    </div>
    <div class="meta">
      <DateValue iso={op.finished_at ?? op.created_at} />
      {#if op.tool}<ToolChip tool={op.tool} compact />{/if}
      {#if !compact && op.scope}<ScopeTag scope={op.scope} project={op.project_name} />{/if}
      {#if !compact && (op.from_version || op.to_version)}
        <span class="mono vers">{shortSha(op.from_version) || '—'} → {shortSha(op.to_version) || '—'}</span>
      {/if}
      {#if op.backup_restored_at}<span>{t('history.restored')}</span>{/if}
    </div>
    {#if op.error && !compact}<p class="err">{serverText(op.error)}</p>{/if}
  </div>
  {#if actions}<div class="actions">{@render actions()}</div>{/if}
</div>

<style>
  .or {
    display: flex;
    gap: var(--s-3);
    padding: var(--s-3) var(--s-5);
    align-items: flex-start;
  }
  .icon {
    margin-top: 2px;
    color: var(--c-muted);
    flex: none;
  }
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .line {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--s-2);
    flex-wrap: wrap;
  }
  .what {
    font-size: var(--text-sm);
    overflow-wrap: anywhere;
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    gap: 4px var(--s-3);
    align-items: center;
    font-size: var(--text-xs);
    color: var(--c-muted);
  }
  .meta :global(.scope) {
    font-size: var(--text-xs);
  }
  .vers {
    font-size: 0.75rem;
  }
  .err {
    font-size: var(--text-xs);
    color: var(--c-danger);
    overflow-wrap: anywhere;
  }
  .actions {
    flex: none;
    display: flex;
    gap: var(--s-1);
  }
  @media (max-width: 640px) {
    .or {
      padding: var(--s-3) var(--s-4);
    }
  }
</style>
