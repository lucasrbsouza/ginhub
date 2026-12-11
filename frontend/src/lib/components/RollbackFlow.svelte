<script lang="ts">
  import { api } from '../api/client';
  import type { Operation, RollbackPlan } from '../api/types';
  import Modal from '../ds/Modal.svelte';
  import Button from '../ds/Button.svelte';
  import Skeleton from '../ds/Skeleton.svelte';
  import ErrorState from '../ds/ErrorState.svelte';
  import Callout from '../ds/Callout.svelte';
  import Progress from '../ds/Progress.svelte';
  import PathText from './PathText.svelte';
  import UnitHead from './UnitHead.svelte';
  import DateValue from './DateValue.svelte';
  import { live } from '../state/live.svelte';
  import { toasts } from '../state/toasts.svelte';
  import { t } from '../i18n/index.svelte';
  import { errorMessage } from '../utils/errors';
  import { serverText } from '../utils/server-text';

  interface Props {
    open?: boolean;
    operationId: string;
    ondone?: () => void;
  }
  let { open = $bindable(false), operationId, ondone }: Props = $props();

  let plan = $state<RollbackPlan | null>(null);
  let error = $state<unknown>(null);
  let busy = $state(false);
  let runningId = $state<string | null>(null);
  let result = $state<Operation | null>(null);
  let wasOpen = false;

  async function load() {
    plan = null;
    error = null;
    result = null;
    runningId = null;
    try {
      plan = await api.get<RollbackPlan>(`/operations/${operationId}/rollback`);
    } catch (e) {
      error = e;
    }
  }

  $effect(() => {
    if (open && !wasOpen) load();
    wasOpen = open;
  });

  const running = $derived(runningId ? (live.ops[runningId] ?? null) : null);

  async function poll(id: string) {
    for (let i = 0; i < 120; i++) {
      const op = await api.get<Operation>(`/operations/${id}`).catch(() => null);
      if (op && op.status !== 'pending' && op.status !== 'running') return op;
      await new Promise((r) => setTimeout(r, 800));
    }
    return null;
  }

  async function confirm() {
    busy = true;
    try {
      const r = await api.post<{ operation_id: string }>(`/operations/${operationId}/rollback`, { confirm: true });
      runningId = r.operation_id;
      result = await poll(r.operation_id);
      if (result?.status === 'succeeded') toasts.success(t('rollback.done'));
      else if (result) toasts.error(t('rollback.failed'), serverText(result.error));
      live.inventory++;
      live.operations++;
      ondone?.();
    } catch (e) {
      toasts.error(t('rollback.failed'), errorMessage(e));
    } finally {
      busy = false;
    }
  }
</script>

<Modal bind:open title={t('rollback.title')} description={t('rollback.description')} size="md" dismissible={!busy}>
  {#if error}
    <ErrorState {error} title={t('rollback.unavailable')} />
  {:else if !plan}
    <Skeleton lines={3} />
  {:else if result}
    {#if result.status === 'succeeded'}
      <Callout tone="ok" title={t('rollback.done')}>{t('rollback.done_body')}</Callout>
    {:else}
      <Callout tone="danger" title={t('rollback.failed')}>{serverText(result.error)}</Callout>
    {/if}
  {:else if runningId}
    <Progress value={running?.progress ?? null} label={t('rollback.running')} />
  {:else}
    <div class="stack">
      {#if plan.operation.tool && plan.operation.scope}
        <UnitHead
          name={plan.operation.integration_name ?? '—'}
          tool={plan.operation.tool}
          scope={plan.operation.scope}
          project={plan.operation.project_name}
        />
      {/if}
      <dl class="facts">
        <dt>{t('rollback.operation')}</dt>
        <dd>{t(`operations.kinds.${plan.operation.kind}`)} <DateValue iso={plan.operation.created_at} /></dd>
        <dt>{t('rollback.backup_from')}</dt>
        <dd><DateValue iso={plan.backup_created_at} mode="absolute" /></dd>
        <dt>{t('rollback.path')}</dt>
        <dd><PathText path={plan.original_path} /></dd>
      </dl>
      {#if plan.removes_path}
        <Callout tone="warn">{t('rollback.removes_path')}</Callout>
      {:else if plan.restores_content}
        <p>{t('rollback.restores', { count: plan.file_count })}</p>
      {/if}
      {#if plan.config_files.length}
        <p class="small">{t('rollback.config_files')}</p>
        <ul class="small">
          {#each plan.config_files as f (f)}<li><PathText path={f} /></li>{/each}
        </ul>
      {/if}
      <Callout tone="info">{t('rollback.only_this')}</Callout>
    </div>
  {/if}
  {#snippet footer()}
    {#if plan && !result && !runningId}
      <Button variant="ghost" onclick={() => (open = false)}>{t('common.cancel')}</Button>
      <Button variant="primary" loading={busy} onclick={confirm}>{t('rollback.confirm')}</Button>
    {:else}
      <Button onclick={() => (open = false)} disabled={busy}>{t('common.close')}</Button>
    {/if}
  {/snippet}
</Modal>

<style>
  .facts {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 6px var(--s-4);
    margin: 0;
    font-size: var(--text-sm);
  }
  dt {
    color: var(--c-muted);
  }
  dd {
    margin: 0;
    min-width: 0;
  }
  .small {
    font-size: var(--text-xs);
  }
</style>
