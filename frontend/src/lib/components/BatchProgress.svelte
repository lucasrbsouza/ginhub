<script lang="ts">
  import { CircleCheck, CircleX, CircleMinus, Clock, CirclePause } from '@lucide/svelte';
  import { onDestroy } from 'svelte';
  import { api } from '../api/client';
  import type { Batch, CommandRunDetails, Operation } from '../api/types';
  import Progress from '../ds/Progress.svelte';
  import Spinner from '../ds/Spinner.svelte';
  import ToolChip from './ToolChip.svelte';
  import ScopeTag from './ScopeTag.svelte';
  import CommandOutput from './CommandOutput.svelte';
  import { live } from '../state/live.svelte';
  import { t } from '../i18n/index.svelte';
  import { serverText } from '../utils/server-text';

  interface Props {
    batchId: string;
    ondone?: (batch: Batch) => void;
    /** Offered when a failed operation waits for a command approval. */
    onapprove?: (op: Operation) => void;
  }
  let { batchId, ondone, onapprove }: Props = $props();
  const runDetails = (op: Operation) => (op.details ?? {}) as CommandRunDetails;

  let batch = $state<Batch | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let finished = false;

  async function poll() {
    try {
      batch = await api.get<Batch>(`/batches/${batchId}`);
      if (batch.done && !finished) {
        finished = true;
        ondone?.(batch);
        return;
      }
    } catch {
      /* keep polling */
    }
    timer = setTimeout(poll, 1200);
  }

  $effect(() => {
    void batchId;
    finished = false;
    clearTimeout(timer);
    poll();
  });
  onDestroy(() => clearTimeout(timer));

  // Fresher progress from Server-Sent Events.
  const ops = $derived<Operation[]>((batch?.operations ?? []).map((o) => live.ops[o.id] ?? o));
  const overall = $derived(
    ops.length
      ? ops.reduce(
          (s, o) => s + (['succeeded', 'failed', 'skipped', 'interrupted'].includes(o.status) ? 100 : o.progress),
          0,
        ) / ops.length
      : 0,
  );
</script>

<div class="bp" aria-live="polite">
  {#if !batch}
    <div class="row"><Spinner size={16} /> {t('batch.starting')}</div>
  {:else}
    <div class="summary">
      {#if batch.done}
        <p class="headline">
          {t('batch.done_summary', {
            succeeded: batch.succeeded,
            failed: batch.failed + batch.interrupted,
            skipped: batch.skipped,
          })}
        </p>
      {:else}
        <p class="headline">
          {t('batch.running', { done: batch.succeeded + batch.failed + batch.skipped, total: batch.total })}
        </p>
      {/if}
      <Progress
        value={batch.done ? 100 : overall}
        label={t('batch.overall')}
        tone={batch.done && batch.failed ? 'danger' : batch.done ? 'ok' : 'accent'}
      />
    </div>
    <ul class="ops">
      {#each ops as op (op.id)}
        <li class="op st-{op.status}">
          <span class="icon" aria-hidden="true">
            {#if op.status === 'succeeded'}<CircleCheck size={18} />
            {:else if op.status === 'failed'}<CircleX size={18} />
            {:else if op.status === 'skipped'}<CircleMinus size={18} />
            {:else if op.status === 'interrupted'}<CirclePause size={18} />
            {:else if op.status === 'pending'}<Clock size={18} />
            {:else}<Spinner size={16} />{/if}
          </span>
          <div class="main">
            <div class="line">
              <strong>{op.integration_name ?? '—'}</strong>
              {#if op.tool}<ToolChip tool={op.tool} compact />{/if}
              {#if op.scope}<ScopeTag scope={op.scope} project={op.project_name} />{/if}
              <span class="status">{t(`operations.status.${op.status}`)}</span>
            </div>
            {#if op.status === 'running'}
              <Progress
                value={op.progress}
                size="sm"
                label={t('batch.item_progress', { name: op.integration_name ?? '' })}
              />
            {/if}
            {#if op.error}<p class="error">{serverText(op.error)}</p>
            {:else if op.message}<p class="msg">{serverText(op.message)}</p>{/if}
            {#if op.status !== 'running' && (runDetails(op).output !== undefined || runDetails(op).approval)}
              <CommandOutput
                details={runDetails(op)}
                onapprove={onapprove && runDetails(op).approval && batch.done ? () => onapprove(op) : undefined}
              />
            {/if}
          </div>
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .bp {
    display: flex;
    flex-direction: column;
    gap: var(--s-4);
  }
  .summary {
    display: flex;
    flex-direction: column;
    gap: var(--s-2);
  }
  .headline {
    font-weight: var(--weight-semibold);
  }
  .ops {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    border: 1px solid var(--c-line);
    border-radius: var(--radius-md);
  }
  .op {
    display: flex;
    gap: var(--s-3);
    padding: var(--s-3) var(--s-4);
    border-bottom: 1px solid var(--c-line);
  }
  .op:last-child {
    border-bottom: 0;
  }
  .icon {
    flex: none;
    margin-top: 2px;
    color: var(--c-muted);
  }
  .st-succeeded .icon {
    color: var(--c-ok);
  }
  .st-failed .icon,
  .st-interrupted .icon {
    color: var(--c-danger);
  }
  .st-running .icon {
    color: var(--c-accent);
  }
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--s-2) var(--s-3);
  }
  .status {
    margin-left: auto;
    font-size: var(--text-xs);
    color: var(--c-muted);
  }
  .error {
    font-size: var(--text-xs);
    color: var(--c-danger);
    overflow-wrap: anywhere;
  }
  .msg {
    font-size: var(--text-xs);
    color: var(--c-muted);
  }
  .row {
    display: flex;
    align-items: center;
    gap: var(--s-2);
  }
</style>
