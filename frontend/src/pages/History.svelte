<script lang="ts">
  import { Undo2, History as HistoryIcon, SearchX, Search, Info } from '@lucide/svelte';
  import { api } from '../lib/api/client';
  import type { Backup, CommandRunDetails, Operation, Paged } from '../lib/api/types';
  import { OPERATION_KINDS, TOOL_IDS } from '../lib/api/types';
  import PageHeader from '../layouts/PageHeader.svelte';
  import Tabs from '../lib/ds/Tabs.svelte';
  import Button from '../lib/ds/Button.svelte';
  import Input from '../lib/ds/Input.svelte';
  import Pagination from '../lib/ds/Pagination.svelte';
  import Skeleton from '../lib/ds/Skeleton.svelte';
  import ErrorState from '../lib/ds/ErrorState.svelte';
  import EmptyState from '../lib/ds/EmptyState.svelte';
  import Modal from '../lib/ds/Modal.svelte';
  import Badge from '../lib/ds/Badge.svelte';
  import CommandOutput from '../lib/components/CommandOutput.svelte';
  import CodeBlock from '../lib/ds/CodeBlock.svelte';
  import FilterBar, { type FilterDef } from '../lib/components/FilterBar.svelte';
  import OperationRow from '../lib/components/OperationRow.svelte';
  import RollbackFlow from '../lib/components/RollbackFlow.svelte';
  import ToolChip from '../lib/components/ToolChip.svelte';
  import ScopeTag from '../lib/components/ScopeTag.svelte';
  import PathText from '../lib/components/PathText.svelte';
  import DateValue from '../lib/components/DateValue.svelte';
  import { Resource } from '../lib/utils/resource.svelte';
  import { router } from '../lib/state/router.svelte';
  import { live } from '../lib/state/live.svelte';
  import { i18n, t } from '../lib/i18n/index.svelte';
  import { debounce, bytes } from '../lib/utils/format';
  import { serverText } from '../lib/utils/server-text';

  const view = $derived(router.query.get('view') ?? 'operations');
  const page = $derived(Number(router.query.get('page') ?? 1) || 1);
  const pageSize = 40;
  const query = $derived.by(() => {
    const q: Record<string, string> = {};
    for (const k of ['kind', 'status', 'tool', 'q']) {
      const v = router.query.get(k);
      if (v) q[k] = v;
    }
    return q;
  });

  const ops = new Resource((s) => api.get<Paged<Operation>>('/operations', { ...query, page, page_size: pageSize }, s));
  const backups = new Resource((s) => api.get<{ items: Backup[] }>('/backups', undefined, s));
  $effect(() => {
    void live.operations;
    void query;
    void page;
    if (view === 'operations') ops.reload();
  });
  $effect(() => {
    void live.operations;
    if (view === 'backups') backups.reload();
  });

  let search = $state(router.query.get('q') ?? '');
  const pushSearch = debounce((v: string) => router.setQuery({ q: v.trim() || null, page: null }), 300);

  let rollbackOp = $state<string | null>(null);
  let rollbackOpen = $state(false);
  let detail = $state<Operation | null>(null);
  let detailOpen = $state(false);

  const filters = $derived<FilterDef[]>([
    {
      key: 'kind',
      label: t('filters.operation'),
      options: OPERATION_KINDS.map((k) => ({
        value: k,
        label: t(`operations.kinds.${k}`),
      })),
    },
    {
      key: 'status',
      label: t('filters.status'),
      options: ['succeeded', 'failed', 'skipped', 'interrupted', 'running', 'pending'].map((k) => ({
        value: k,
        label: t(`operations.status.${k}`),
      })),
    },
    { key: 'tool', label: t('filters.tool'), options: TOOL_IDS.map((id) => ({ value: id, label: t(`tools.${id}`) })) },
  ]);
  const hasFilters = $derived(Object.keys(query).length > 0);
  const canRollback = (op: Operation) =>
    !!op.backup_id &&
    !!op.backup_restorable &&
    !op.backup_restored_at &&
    op.status !== 'running' &&
    op.status !== 'pending';
  const detailsJson = (op: Operation) => (op.details ? JSON.stringify(op.details, null, 2) : '');
</script>

<PageHeader title={t('history.title')} description={t('history.description')} />

<div class="toolbar">
  <Tabs
    label={t('history.views')}
    idPrefix="hs"
    active={view}
    items={[
      {
        id: 'operations',
        label: t('history.view.operations'),
        count: view === 'operations' ? (ops.data?.total ?? null) : null,
      },
      { id: 'backups', label: t('history.view.backups') },
    ]}
    onchange={(id) => router.setQuery({ view: id === 'operations' ? null : id, page: null }, { push: true })}
  />
  {#if view === 'operations'}
    <div class="row">
      <div class="search">
        <Input
          size="sm"
          type="search"
          icon={Search}
          bind:value={search}
          placeholder={t('history.search')}
          aria-label={t('history.search')}
          oninput={(e) => pushSearch((e.currentTarget as HTMLInputElement).value)}
        />
      </div>
      <FilterBar {filters} />
    </div>
  {/if}
</div>

<div class="results" role="tabpanel" id="hs-panel-{view}" aria-labelledby="hs-{view}">
  {#if view === 'operations'}
    {#if ops.error && !ops.data}
      <div class="pad"><ErrorState error={ops.error} onretry={() => ops.reload()} /></div>
    {:else if !ops.loaded}
      <div class="pad"><Skeleton lines={6} height="20px" /></div>
    {:else if (ops.data?.items.length ?? 0) === 0}
      {#if hasFilters}<EmptyState icon={SearchX} title={t('inventory.no_results')} />
      {:else}<EmptyState icon={HistoryIcon} title={t('history.empty')} body={t('history.empty_body')} />{/if}
    {:else}
      <ul class="list">
        {#each ops.data?.items ?? [] as op (op.id)}
          <li>
            <OperationRow operation={op}>
              {#snippet actions()}
                <Button size="sm" variant="ghost" icon={Info} onclick={() => ((detail = op), (detailOpen = true))}
                  >{t('history.details')}</Button
                >
                {#if canRollback(op)}
                  <Button
                    size="sm"
                    variant="ghost"
                    icon={Undo2}
                    onclick={() => ((rollbackOp = op.id), (rollbackOpen = true))}>{t('history.rollback')}</Button
                  >
                {/if}
              {/snippet}
            </OperationRow>
          </li>
        {/each}
      </ul>
      {#if ops.data && ops.data.total > pageSize}
        <div class="pad-x">
          <Pagination
            page={ops.data.page}
            pageSize={ops.data.page_size}
            total={ops.data.total}
            onchange={(p) => router.setQuery({ page: p > 1 ? String(p) : null }, { push: true })}
          />
        </div>
      {/if}
    {/if}
  {:else if backups.error && !backups.data}
    <div class="pad"><ErrorState error={backups.error} onretry={() => backups.reload()} /></div>
  {:else if !backups.data}
    <div class="pad"><Skeleton lines={5} /></div>
  {:else if backups.data.items.length === 0}
    <EmptyState icon={HistoryIcon} title={t('history.no_backups')} body={t('history.no_backups_body')} />
  {:else}
    <div class="table-wrap">
      <table class="dtable stack-mobile">
        <thead>
          <tr>
            <th scope="col">{t('history.original')}</th>
            <th scope="col">{t('common.tool')}</th>
            <th scope="col">{t('history.size')}</th>
            <th scope="col">{t('history.created')}</th>
            <th scope="col">{t('common.status')}</th>
          </tr>
        </thead>
        <tbody>
          {#each backups.data.items as b (b.id)}
            <tr>
              <td data-label=""
                ><PathText path={b.original_path} />{#if b.config_files.length}<span class="sub"
                    >{t('history.config_files', { count: b.config_files.length })}</span
                  >{/if}</td
              >
              <td data-label={t('common.tool')}
                >{#if b.tool}<ToolChip tool={b.tool} compact />{:else}—{/if}</td
              >
              <td data-label={t('history.size')} class="small"
                >{t('install.files', { count: b.file_count, size: bytes(b.size_bytes, i18n.locale) })}</td
              >
              <td data-label={t('history.created')} class="small"><DateValue iso={b.created_at} /></td>
              <td data-label={t('common.status')}>
                {#if b.restored_at}<Badge tone="neutral">{t('history.restored')}</Badge>
                {:else if b.restorable}<Badge tone="ok">{t('history.restorable')}</Badge>
                {:else}<Badge tone="outline">{t('history.not_restorable')}</Badge>{/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    <p class="note">{t('history.backups_note')}</p>
  {/if}
</div>

{#if rollbackOpen && rollbackOp}<RollbackFlow
    bind:open={rollbackOpen}
    operationId={rollbackOp}
    ondone={() => ops.reload()}
  />{/if}

<Modal
  bind:open={detailOpen}
  variant="drawer"
  size="lg"
  title={detail ? `${t(`operations.kinds.${detail.kind}`)} — ${detail.integration_name ?? ''}` : ''}
>
  {#if detail}
    {@const d = detail}
    <dl class="facts">
      <dt>{t('common.status')}</dt>
      <dd>{t(`operations.status.${d.status}`)}</dd>
      {#if d.tool}<dt>{t('common.tool')}</dt>
        <dd><ToolChip tool={d.tool} /></dd>{/if}
      {#if d.scope}<dt>{t('common.scope')}</dt>
        <dd><ScopeTag scope={d.scope} project={d.project_name} /></dd>{/if}
      {#if d.from_version || d.to_version}<dt>{t('common.version')}</dt>
        <dd class="mono">{d.from_version ?? '—'} → {d.to_version ?? '—'}</dd>{/if}
      <dt>{t('history.created')}</dt>
      <dd>{i18n.dateTime(d.created_at)}</dd>
      {#if d.started_at}<dt>{t('history.started')}</dt>
        <dd>{i18n.dateTime(d.started_at)}</dd>{/if}
      {#if d.finished_at}<dt>{t('history.finished')}</dt>
        <dd>{i18n.dateTime(d.finished_at)}</dd>{/if}
      {#if d.message}<dt>{t('history.message')}</dt>
        <dd>{serverText(d.message)}</dd>{/if}
      {#if d.error}<dt>{t('history.error')}</dt>
        <dd class="err">{serverText(d.error)}</dd>{/if}
      <dt>{t('history.backup')}</dt>
      <dd>
        {#if !d.backup_id}{t('history.no_backup')}
        {:else if d.backup_restored_at}{t('history.restored_at', { when: i18n.dateTime(d.backup_restored_at) })}
        {:else if d.backup_restorable}{t('history.restorable')}
        {:else}{t('history.not_restorable')}{/if}
      </dd>
    </dl>
    {#if d.details && ('output' in d.details || 'approval' in d.details)}
      <h3 class="sub-h">{t('runner.output')}</h3>
      <CommandOutput details={d.details as CommandRunDetails} />
    {/if}
    {#if d.details}
      <h3 class="sub-h">{t('history.technical')}</h3>
      <CodeBlock code={detailsJson(d)} maxHeight="420px" />
    {/if}
  {/if}
  {#snippet footer()}
    {#if detail && canRollback(detail)}
      <Button
        variant="primary"
        icon={Undo2}
        onclick={() => detail && ((detailOpen = false), (rollbackOp = detail.id), (rollbackOpen = true))}
        >{t('history.rollback')}</Button
      >
    {/if}
  {/snippet}
</Modal>

<style>
  .toolbar {
    display: flex;
    flex-direction: column;
    gap: var(--s-4);
    margin-bottom: var(--s-4);
  }
  .row {
    display: flex;
    gap: var(--s-3);
    flex-wrap: wrap;
    align-items: flex-start;
  }
  .search {
    flex: 0 1 300px;
    min-width: 200px;
  }
  .results {
    background: var(--c-surface);
    border: 1px solid var(--c-line);
    border-radius: var(--radius-md);
    overflow: hidden;
  }
  .pad {
    padding: var(--s-5);
  }
  .pad-x {
    padding: 0 var(--s-5);
    border-top: 1px solid var(--c-line);
  }
  .list {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .list > li + li {
    border-top: 1px solid var(--c-line);
  }
  .small {
    font-size: var(--text-xs);
  }
  .note {
    padding: var(--s-3) var(--s-5);
    border-top: 1px solid var(--c-line);
    font-size: var(--text-xs);
    color: var(--c-muted);
  }
  .facts {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: var(--s-2) var(--s-4);
    margin: 0;
    font-size: var(--text-sm);
  }
  .facts dt {
    color: var(--c-muted);
  }
  .facts dd {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .err {
    color: var(--c-danger);
  }
  .sub-h {
    margin: var(--s-5) 0 var(--s-2);
    font-size: var(--text-sm);
  }
</style>
