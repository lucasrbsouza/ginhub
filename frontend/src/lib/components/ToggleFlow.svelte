<script lang="ts">
  import { api } from '../api/client';
  import type { Batch, TogglePlan } from '../api/types';
  import PlanFlow from './PlanFlow.svelte';
  import UnitHead from './UnitHead.svelte';
  import ConfigChanges from './ConfigChanges.svelte';
  import CommandList from './CommandList.svelte';
  import StatusTag from './StatusTag.svelte';
  import Callout from '../ds/Callout.svelte';
  import { t } from '../i18n/index.svelte';
  import { serverText } from '../utils/server-text';

  interface Props {
    open?: boolean;
    installationIds: string[];
    enable: boolean;
    ondone?: (b: Batch) => void;
  }
  let { open = $bindable(false), installationIds, enable, ondone }: Props = $props();
</script>

<PlanFlow
  bind:open
  title={enable
    ? t('toggle.enable_title', { count: installationIds.length })
    : t('toggle.disable_title', { count: installationIds.length })}
  description={t('toggle.description')}
  confirmLabel={enable ? t('toggle.enable') : t('toggle.disable')}
  doneTitle={enable ? t('toggle.enabled') : t('toggle.disabled')}
  size="md"
  load={() => api.post<TogglePlan>('/toggle/plan', { installation_ids: installationIds, enable })}
  execute={(p) =>
    api.post<{ batch_id: string }>('/toggle/execute', { plan_id: p.plan_id, confirm: true }).then((r) => r.batch_id)}
  {ondone}
>
  {#snippet review(plan: TogglePlan)}
    <ol class="units">
      {#each plan.units as u (u.installation_id)}
        <li class="unit">
          <UnitHead name={u.name} tool={u.tool} scope={u.scope} project={u.project_name} path={u.path}>
            {#snippet extra()}<StatusTag status={u.current_status} />{/snippet}
          </UnitHead>
          {#if u.blocked}
            <Callout tone="danger" title={t('plan.blocked')}>{serverText(u.blocked)}</Callout>
          {:else if u.mechanism === 'command'}
            <CommandList commands={u.commands} reason={u.reason} />
          {:else if u.mechanism === 'unsupported'}
            <Callout tone="warn" title={t('toggle.unsupported')}>{serverText(u.reason)}</Callout>
          {:else}
            <ConfigChanges changes={u.config_changes} />
            {#if u.restart_note}<p class="note">{serverText(u.restart_note)}</p>{/if}
          {/if}
        </li>
      {/each}
    </ol>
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
  .note {
    font-size: var(--text-xs);
    color: var(--c-muted);
  }
</style>
