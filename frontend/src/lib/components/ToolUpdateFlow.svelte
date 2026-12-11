<script lang="ts">
  /** Updating an AI tool itself with its official update command. */
  import { ExternalLink } from '@lucide/svelte';
  import { api } from '../api/client';
  import type { Batch, ToolId, ToolUpdatePlan } from '../api/types';
  import PlanFlow from './PlanFlow.svelte';
  import HostCommandNotice from './HostCommandNotice.svelte';
  import ToolChip from './ToolChip.svelte';
  import Callout from '../ds/Callout.svelte';
  import CodeBlock from '../ds/CodeBlock.svelte';
  import { t } from '../i18n/index.svelte';
  import { serverText } from '../utils/server-text';
  import { safeHref } from '../utils/markdown';

  interface Props {
    open?: boolean;
    tool: ToolId;
    name: string;
    ondone?: (b: Batch) => void;
  }
  let { open = $bindable(false), tool, name, ondone }: Props = $props();
</script>

<PlanFlow
  bind:open
  title={t('tool_update.title', { tool: name })}
  description={t('tool_update.description')}
  confirmLabel={t('tool_update.confirm')}
  doneTitle={t('tool_update.done', { tool: name })}
  load={() => api.post<ToolUpdatePlan>(`/tools/${tool}/update/plan`, {})}
  execute={(p) =>
    api
      .post<{ batch_id: string }>('/tools/update/execute', { plan_id: p.plan_id, confirm: true })
      .then((r) => r.batch_id)}
  {ondone}
>
  {#snippet review(plan: ToolUpdatePlan)}
    <div class="stack">
      <div class="head">
        <ToolChip tool={plan.tool} />
        <span class="versions">
          <span class="muted">{t('update.from')}</span>
          <span class="mono">{plan.installed_version ?? t('common.unknown')}</span>
          <span aria-hidden="true">→</span>
          <span class="muted">{t('update.to')}</span>
          <span class="mono">{plan.latest_version ?? t('common.unknown')}</span>
        </span>
      </div>
      {#if plan.update_available === false}
        <Callout tone="info">{t('tool_update.already_current')}</Callout>
      {/if}

      {#if plan.reason}
        <Callout tone="warn" title={t('tool_update.not_supported')}>
          <p>{serverText(plan.reason)}</p>
        </Callout>
        {#if plan.manual_command}<CodeBlock code={plan.manual_command} wrap label={t('tool_update.manual')} />{/if}
      {:else if plan.command}
        <HostCommandNotice
          commands={[plan.command]}
          runnable={plan.runnable}
          via={plan.run_via}
          runnerReason={plan.runner_reason}
        />
        {#if plan.runnable}<p class="small muted">{t('tool_update.restart_note')}</p>{/if}
      {/if}

      <div class="links">
        {#if plan.release_notes_url && safeHref(plan.release_notes_url)}<a
            href={safeHref(plan.release_notes_url)}
            target="_blank"
            rel="noopener noreferrer"
          >
            {t('tools.release_notes')}
            <ExternalLink size={13} aria-hidden="true" />
          </a>{/if}
        {#if safeHref(plan.docs_url)}<a href={safeHref(plan.docs_url)} target="_blank" rel="noopener noreferrer">
            {t('tools.official_docs')}
            <ExternalLink size={13} aria-hidden="true" />
          </a>{/if}
      </div>
    </div>
  {/snippet}
</PlanFlow>

<style>
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--s-3);
  }
  .versions {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    font-size: var(--text-sm);
  }
  .links {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s-4);
    font-size: var(--text-sm);
  }
  .links a {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .small {
    font-size: var(--text-xs);
  }
</style>
