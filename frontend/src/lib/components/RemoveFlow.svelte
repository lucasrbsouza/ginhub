<script lang="ts">
  import { api } from '../api/client';
  import type { Batch, RemovalPlan } from '../api/types';
  import PlanFlow from './PlanFlow.svelte';
  import UnitHead from './UnitHead.svelte';
  import ConfigChanges from './ConfigChanges.svelte';
  import CommandList from './CommandList.svelte';
  import ToolChip from './ToolChip.svelte';
  import Callout from '../ds/Callout.svelte';
  import Badge from '../ds/Badge.svelte';
  import { i18n, t } from '../i18n/index.svelte';
  import { bytes } from '../utils/format';
  import { serverText } from '../utils/server-text';

  interface Props {
    open?: boolean;
    installationIds: string[];
    ondone?: (b: Batch) => void;
  }
  let { open = $bindable(false), installationIds, ondone }: Props = $props();
</script>

<PlanFlow
  bind:open
  title={t('remove.title', { count: installationIds.length })}
  description={t('remove.description')}
  confirmLabel={t('remove.confirm')}
  tone="danger"
  acknowledge={t('remove.acknowledge')}
  doneTitle={t('remove.done')}
  load={() => api.post<RemovalPlan>('/remove/plan', { installation_ids: installationIds })}
  execute={(p) =>
    api.post<{ batch_id: string }>('/remove/execute', { plan_id: p.plan_id, confirm: true }).then((r) => r.batch_id)}
  {ondone}
>
  {#snippet review(plan: RemovalPlan)}
    <div class="stack">
      {#if plan.blocked}<Callout tone="warn">{t('plan.some_blocked', { count: plan.blocked })}</Callout>{/if}
      <ol class="units">
        {#each plan.units as u (u.key)}
          <li class="unit">
            <UnitHead name={u.name} tool={u.tool} scope={u.scope} project={u.project_name} path={u.path}>
              {#snippet extra()}
                {#if u.managed_by_hub}<Badge tone="accent">{t('inventory.managed')}</Badge>{/if}
                {#if u.locally_modified}<Badge tone="warn">{t('inventory.locally_modified')}</Badge>{/if}
              {/snippet}
            </UnitHead>
            {#if u.blocked}
              <Callout tone="danger" title={t('plan.blocked')}>{serverText(u.blocked)}</Callout>
            {:else if u.mechanism === 'command'}
              <CommandList commands={u.commands} reason={u.reason} />
            {:else if u.mechanism === 'unsupported'}
              <Callout tone="warn" title={t('plan.unsupported')}>{serverText(u.reason)}</Callout>
            {:else}
              <p class="detail">
                {#if u.paths.length}
                  {t('remove.deletes', { count: u.file_count, size: bytes(u.total_bytes, i18n.locale) })}
                {:else}
                  {t('remove.config_only')}
                {/if}
                {t('remove.backup_note')}
              </p>
              <ConfigChanges changes={u.config_changes} />
              {#if u.also_affected.length}
                <Callout tone="warn" title={t('remove.shared_title')}>
                  <p>{t('remove.shared_body')}</p>
                  <ul>
                    {#each u.also_affected as a (a.id)}<li><ToolChip tool={a.tool} /></li>{/each}
                  </ul>
                </Callout>
              {/if}
            {/if}
          </li>
        {/each}
      </ol>
    </div>
  {/snippet}
</PlanFlow>

<style>
  .units {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--s-3);
  }
  .unit {
    display: flex;
    flex-direction: column;
    gap: var(--s-3);
    padding: var(--s-4);
    border: 1px solid var(--c-line);
    border-radius: var(--radius-md);
  }
  .detail {
    font-size: var(--text-sm);
    color: var(--c-ink-2);
  }
</style>
