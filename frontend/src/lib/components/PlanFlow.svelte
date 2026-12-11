<script lang="ts" generics="P extends { plan_id: string; executable: number }">
  /** Two-step operation flow: load a plan (preview), review it, confirm,
   * then follow the execution batch until it finishes. */
  import type { Snippet } from 'svelte';
  import Modal from '../ds/Modal.svelte';
  import Button from '../ds/Button.svelte';
  import Checkbox from '../ds/Checkbox.svelte';
  import Skeleton from '../ds/Skeleton.svelte';
  import ErrorState from '../ds/ErrorState.svelte';
  import BatchProgress from './BatchProgress.svelte';
  import type { Batch, Operation } from '../api/types';
  import { t } from '../i18n/index.svelte';
  import { errorMessage } from '../utils/errors';
  import { toasts } from '../state/toasts.svelte';
  import { live } from '../state/live.svelte';

  interface Props {
    open?: boolean;
    title: string;
    description?: string;
    confirmLabel: string;
    tone?: 'primary' | 'danger';
    acknowledge?: string | null;
    size?: 'md' | 'lg' | 'xl';
    load: () => Promise<P>;
    execute: (plan: P) => Promise<string>;
    review: Snippet<[P, () => void]>;
    doneTitle: string;
    ondone?: (batch: Batch) => void;
    /** Approve a command an operation is waiting for; `restart` loads a new plan. */
    approve?: (op: Operation, restart: () => void) => void;
  }

  let {
    open = $bindable(false),
    title,
    description,
    confirmLabel,
    tone = 'primary',
    acknowledge = null,
    size = 'lg',
    load,
    execute,
    review,
    doneTitle,
    ondone,
    approve,
  }: Props = $props();

  let phase = $state<'loading' | 'review' | 'running' | 'done' | 'error'>('loading');
  let plan = $state<P | null>(null);
  let error = $state<unknown>(null);
  let ack = $state(false);
  let busy = $state(false);
  let batchId = $state<string | null>(null);
  let lastOpen = false;

  async function fetchPlan() {
    phase = 'loading';
    error = null;
    ack = false;
    try {
      plan = await load();
      phase = 'review';
    } catch (e) {
      error = e;
      phase = 'error';
    }
  }

  $effect(() => {
    if (open && !lastOpen) {
      batchId = null;
      fetchPlan();
    }
    lastOpen = open;
  });

  async function confirm() {
    if (!plan) return;
    busy = true;
    try {
      batchId = await execute(plan);
      phase = 'running';
    } catch (e) {
      toasts.error(t('flow.start_failed'), errorMessage(e));
      // The plan is single use; load a fresh one.
      await fetchPlan();
    } finally {
      busy = false;
    }
  }

  function finished(batch: Batch) {
    phase = 'done';
    live.inventory++;
    if (batch.failed || batch.interrupted)
      toasts.error(
        doneTitle,
        t('batch.done_summary', {
          succeeded: batch.succeeded,
          failed: batch.failed + batch.interrupted,
          skipped: batch.skipped,
        }),
      );
    else
      toasts.success(
        doneTitle,
        t('batch.done_summary', { succeeded: batch.succeeded, failed: 0, skipped: batch.skipped }),
      );
    ondone?.(batch);
  }
</script>

<Modal bind:open {title} {description} {size} dismissible={!busy}>
  {#if phase === 'loading'}
    <div class="stack" aria-busy="true">
      <p class="muted">{t('flow.preparing')}</p>
      <Skeleton lines={4} />
    </div>
  {:else if phase === 'error'}
    <ErrorState {error} title={t('flow.plan_failed')} onretry={fetchPlan} />
  {:else if phase === 'review' && plan}
    {@render review(plan, fetchPlan)}
    {#if acknowledge && plan.executable > 0}
      <div class="ack"><Checkbox bind:checked={ack} label={acknowledge} /></div>
    {/if}
  {:else if (phase === 'running' || phase === 'done') && batchId}
    <BatchProgress
      {batchId}
      ondone={finished}
      onapprove={approve
        ? (op) => {
            batchId = null;
            approve(op, fetchPlan);
          }
        : undefined}
    />
  {/if}

  {#snippet footer()}
    {#if phase === 'review' && plan}
      <Button variant="ghost" onclick={() => (open = false)}>{t('common.cancel')}</Button>
      <Button
        variant={tone === 'danger' ? 'danger' : 'primary'}
        loading={busy}
        disabled={plan.executable === 0 || (!!acknowledge && !ack)}
        onclick={confirm}
      >
        {confirmLabel}{plan.executable > 1 ? ` (${plan.executable})` : ''}
      </Button>
    {:else if phase === 'running'}
      <span class="muted small">{t('flow.background_hint')}</span>
      <Button variant="ghost" onclick={() => (open = false)}>{t('flow.hide')}</Button>
    {:else}
      <Button variant="secondary" onclick={() => (open = false)}>{t('common.close')}</Button>
    {/if}
  {/snippet}
</Modal>

<style>
  .ack {
    margin-top: var(--s-5);
    padding-top: var(--s-4);
    border-top: 1px solid var(--c-line);
  }
  .small {
    font-size: var(--text-xs);
    margin-right: auto;
  }
</style>
