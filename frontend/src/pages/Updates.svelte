<script lang="ts">
  import { RefreshCw, ArrowUpCircle, CheckCircle2, SearchX, ExternalLink, FileText, Wrench } from '@lucide/svelte';
  import { api } from '../lib/api/client';
  import type { Installation, Job, Paged, Project, ToolInfo } from '../lib/api/types';
  import { TOOL_IDS } from '../lib/api/types';
  import PageHeader from '../layouts/PageHeader.svelte';
  import Tabs from '../lib/ds/Tabs.svelte';
  import Button from '../lib/ds/Button.svelte';
  import Checkbox from '../lib/ds/Checkbox.svelte';
  import Pagination from '../lib/ds/Pagination.svelte';
  import Skeleton from '../lib/ds/Skeleton.svelte';
  import ErrorState from '../lib/ds/ErrorState.svelte';
  import EmptyState from '../lib/ds/EmptyState.svelte';
  import Callout from '../lib/ds/Callout.svelte';
  import Modal from '../lib/ds/Modal.svelte';
  import FilterBar, { type FilterDef } from '../lib/components/FilterBar.svelte';
  import BulkBar from '../lib/components/BulkBar.svelte';
  import ToolChip from '../lib/components/ToolChip.svelte';
  import ScopeTag from '../lib/components/ScopeTag.svelte';
  import VersionText from '../lib/components/VersionText.svelte';
  import DateValue from '../lib/components/DateValue.svelte';
  import UpdateFlow from '../lib/components/UpdateFlow.svelte';
  import UpdateSummaryView from '../lib/components/UpdateSummaryView.svelte';
  import { Resource } from '../lib/utils/resource.svelte';
  import { router } from '../lib/state/router.svelte';
  import { live } from '../lib/state/live.svelte';
  import { toasts } from '../lib/state/toasts.svelte';
  import { i18n, t } from '../lib/i18n/index.svelte';
  import { errorMessage } from '../lib/utils/errors';
  import { serverText } from '../lib/utils/server-text';
  import { repoHref, repoLabel } from '../lib/utils/format';

  const FILTER_KEYS = ['q', 'tool', 'kind', 'scope', 'project_id'];
  const status = $derived(router.query.get('update') ?? 'available');
  const page = $derived(Number(router.query.get('page') ?? 1) || 1);
  const pageSize = 50;
  const filterQuery = $derived.by(() => {
    const q: Record<string, string> = {};
    for (const k of FILTER_KEYS) {
      const v = router.query.get(k);
      if (v) q[k] = v;
    }
    return q;
  });

  const list = new Resource((s) =>
    api.get<Paged<Installation> & { job: Job | null }>(
      '/updates',
      { ...filterQuery, update: status, page, page_size: pageSize },
      s,
    ),
  );
  const projects = new Resource((s) => api.get<{ items: Project[] }>('/projects', undefined, s));
  const tools = new Resource((s) => api.get<{ items: ToolInfo[] }>('/tools', undefined, s));
  const counts = new Resource((s) =>
    Promise.all(
      (['available', 'pinned_newer', 'error'] as const).map((u) =>
        api
          .get<Paged<Installation>>('/updates', { ...filterQuery, update: u, page_size: 1 }, s)
          .then((r) => [u, r.total] as const),
      ),
    ).then((pairs) => Object.fromEntries(pairs) as Record<string, number>),
  );

  $effect(() => {
    void live.inventory;
    void live.jobs;
    void filterQuery;
    void status;
    void page;
    list.reload();
  });
  $effect(() => {
    void live.inventory;
    void filterQuery;
    counts.reload();
  });
  $effect(() => {
    void live.tools;
    tools.reload();
    projects.reload();
  });

  let selected = $state(new Set<string>());
  $effect(() => {
    void filterQuery;
    void status;
    selected = new Set();
  });
  const items = $derived(list.data?.items ?? []);
  const actionable = $derived(status === 'available' || status === 'pinned_newer');
  const allState = $derived(
    items.length === 0
      ? 'none'
      : items.every((i) => selected.has(i.id))
        ? 'all'
        : items.some((i) => selected.has(i.id))
          ? 'some'
          : 'none',
  );
  function toggle(id: string, on: boolean) {
    const next = new Set(selected);
    if (on) next.add(id);
    else next.delete(id);
    selected = next;
  }

  let flowIds = $state<string[]>([]);
  let flowOpen = $state(false);
  let includePinned = $state(false);
  function openFlow(ids: string[]) {
    flowIds = ids;
    includePinned = status === 'pinned_newer';
    flowOpen = true;
  }

  // "Update everything that matches": collect ids across every page.
  let collecting = $state(false);
  async function updateAllMatching() {
    collecting = true;
    try {
      const ids: string[] = [];
      for (let p = 1; p < 50; p++) {
        const r = await api.get<Paged<Installation>>('/updates', {
          ...filterQuery,
          update: status,
          page: p,
          page_size: 500,
        });
        ids.push(...r.items.map((i) => i.id));
        if (ids.length >= r.total || r.items.length === 0) break;
      }
      openFlow(ids);
    } catch (e) {
      toasts.error(t('updates.collect_failed'), errorMessage(e));
    } finally {
      collecting = false;
    }
  }

  let checking = $state(false);
  async function checkNow() {
    checking = true;
    try {
      await Promise.all([api.post('/updates/check', {}), api.post('/tools/check', {})]);
      toasts.info(t('updates.check_started'), t('updates.check_started_body'));
    } catch (e) {
      toasts.error(t('updates.check_failed'), errorMessage(e));
    } finally {
      checking = false;
    }
  }

  let detail = $state<Installation | null>(null);
  let detailOpen = $state(false);

  const toolUpdates = $derived((tools.data?.items ?? []).filter((x) => x.update_available));
  const job = $derived(list.data?.job ?? null);
  const filters = $derived<FilterDef[]>([
    {
      key: 'kind',
      label: t('filters.kind'),
      options: (['skill', 'plugin'] as const).map((k) => ({ value: k, label: t(`kinds.${k}`) })),
    },
    { key: 'tool', label: t('filters.tool'), options: TOOL_IDS.map((id) => ({ value: id, label: t(`tools.${id}`) })) },
    {
      key: 'scope',
      label: t('filters.scope'),
      options: (['global', 'local'] as const).map((s) => ({ value: s, label: t(`scope.${s}`) })),
    },
    {
      key: 'project_id',
      label: t('filters.project'),
      options: (projects.data?.items ?? []).map((p) => ({ value: p.id, label: p.name })),
    },
  ]);
  const hasFilters = $derived(Object.keys(filterQuery).length > 0);
</script>

<PageHeader title={t('updates.title')} description={t('updates.description')}>
  {#snippet actions()}
    <Button icon={RefreshCw} loading={checking || !!job?.running} onclick={checkNow}>{t('updates.check_now')}</Button>
  {/snippet}
  {#snippet meta()}
    {#if job}
      <p class="meta">
        {#if job.running}{t('updates.checking')}
        {:else if job.last_finished_at}{t('updates.last_check')}
          <DateValue iso={job.last_finished_at} />
          {#if job.next_run_at}· {t('updates.next_check')} <DateValue iso={job.next_run_at} />{/if}
        {:else}{t('updates.never_checked')}{/if}
        {#if !job.enabled}· <a href="/settings#jobs">{t('updates.auto_check_off')}</a>{/if}
      </p>
    {/if}
  {/snippet}
</PageHeader>

{#if toolUpdates.length}
  <Callout tone="info" title={t('updates.tools_title', { count: toolUpdates.length })}>
    <p class="tool-line">
      {#each toolUpdates as tu (tu.id)}
        <span class="tu">
          <ToolChip tool={tu.id} /> <span class="mono">{tu.installed_version ?? '?'} → {tu.latest_version}</span>
        </span>
      {/each}
      <a href="/tools" class="ext"><Wrench size={14} aria-hidden="true" /> {t('updates.tools_link')}</a>
    </p>
  </Callout>
{/if}

<div class="toolbar">
  <Tabs
    label={t('updates.views')}
    idPrefix="up"
    active={status}
    items={[
      { id: 'available', label: t('updates.status.available'), count: counts.data?.available ?? null },
      { id: 'pinned_newer', label: t('updates.status.pinned_newer'), count: counts.data?.pinned_newer ?? null },
      { id: 'error', label: t('updates.status.error'), count: counts.data?.error ?? null },
      { id: 'not_checkable', label: t('updates.status.not_checkable') },
    ]}
    onchange={(id) => router.setQuery({ update: id === 'available' ? null : id, page: null }, { push: true })}
  />
  <div class="row-between">
    <FilterBar {filters} />
    {#if actionable && (list.data?.total ?? 0) > 0}
      <Button variant="primary" icon={ArrowUpCircle} loading={collecting} onclick={updateAllMatching}>
        {hasFilters
          ? t('updates.update_filtered', { count: list.data?.total ?? 0 })
          : t('updates.update_all', { count: list.data?.total ?? 0 })}
      </Button>
    {/if}
  </div>
  {#if status === 'pinned_newer'}<p class="hint">{t('updates.pinned_hint')}</p>{/if}
  {#if status === 'not_checkable'}<p class="hint">{t('updates.not_checkable_hint')}</p>{/if}
</div>

<div class="results" role="tabpanel" id="up-panel-{status}" aria-labelledby="up-{status}" aria-busy={list.loading}>
  {#if list.error && !list.data}
    <div class="pad"><ErrorState error={list.error} onretry={() => list.reload()} /></div>
  {:else if !list.loaded}
    <div class="pad"><Skeleton lines={6} height="18px" /></div>
  {:else if items.length === 0}
    {#if hasFilters}
      <EmptyState icon={SearchX} title={t('inventory.no_results')} body={t('inventory.no_results_body')} />
    {:else if status === 'available'}
      <EmptyState
        icon={CheckCircle2}
        title={t('updates.none')}
        body={job?.last_finished_at
          ? t('updates.none_body_checked', { when: i18n.relative(job.last_finished_at) })
          : t('updates.none_body')}
      >
        {#snippet actions()}<Button icon={RefreshCw} loading={checking} onclick={checkNow}>
            {t('updates.check_now')}
          </Button>{/snippet}
      </EmptyState>
    {:else}
      <EmptyState icon={CheckCircle2} title={t('updates.empty_status')} />
    {/if}
  {:else}
    <div class="table-wrap" class:stale={list.loading}>
      <table class="dtable stack-mobile">
        <caption class="sr-only">{t('updates.title')}</caption>
        <thead>
          <tr>
            {#if actionable}
              <th scope="col" class="col-check">
                <Checkbox
                  hideLabel
                  label={t('bulk.select_all')}
                  checked={allState === 'all'}
                  indeterminate={allState === 'some'}
                  onchange={(e) =>
                    (selected = (e.currentTarget as HTMLInputElement).checked
                      ? new Set(items.map((i) => i.id))
                      : new Set())}
                />
              </th>
            {/if}
            <th scope="col">{t('common.name')}</th>
            <th scope="col">{t('updates.installation')}</th>
            <th scope="col">{t('updates.current')}</th>
            <th scope="col">
              {status === 'error' || status === 'not_checkable' ? t('updates.reason') : t('updates.available')}
            </th>
            <th scope="col">{t('updates.changes')}</th>
            <th scope="col">{t('updates.checked')}</th>
            {#if actionable}<th scope="col" class="col-actions">
                <span class="sr-only">{t('common.actions')}</span>
              </th>{/if}
          </tr>
        </thead>
        <tbody>
          {#each items as inst (inst.id)}
            {@const s = inst.update.summary}
            <tr class:selected={selected.has(inst.id)}>
              {#if actionable}
                <td class="col-check" data-label="">
                  <Checkbox
                    hideLabel
                    label={t('bulk.select_item', { name: inst.name })}
                    checked={selected.has(inst.id)}
                    onchange={(e) => toggle(inst.id, (e.currentTarget as HTMLInputElement).checked)}
                  />
                </td>
              {/if}
              <td data-label="">
                <a class="primary-link" href="/integrations/{inst.integration_id}">{inst.name}</a>
                <span class="kind">{t(`kinds.${inst.kind}`)}</span>
                {#if inst.source.url}
                  <span class="sub">
                    {#if repoHref(inst.source.url)}<a
                        href={repoHref(inst.source.url)}
                        target="_blank"
                        rel="noopener noreferrer"
                        class="repo"
                      >
                        {repoLabel(inst.source.url)}
                      </a>{:else}{repoLabel(inst.source.url)}{/if}
                  </span>
                {/if}
              </td>
              <td data-label={t('updates.installation')}>
                <span class="inst">
                  <ToolChip tool={inst.tool} compact />
                  <ScopeTag scope={inst.scope} project={inst.project_name} projectId={inst.project_id} />
                </span>
              </td>
              <td data-label={t('updates.current')}>
                <VersionText version={inst.version} commit={inst.source.commit} />
              </td>
              <td
                data-label={status === 'error' || status === 'not_checkable'
                  ? t('updates.reason')
                  : t('updates.available')}
              >
                {#if status === 'error' || status === 'not_checkable'}
                  <span class="small reason">{serverText(inst.update.error) || t('common.unknown')}</span>
                {:else}
                  <span class="avail">
                    <VersionText version={inst.update.available_version} commit={inst.update.available_commit} />
                  </span>
                  {#if inst.pinned}<span class="pinned">{t('integration.pinned')}: {inst.source.ref}</span>{/if}
                {/if}
              </td>
              <td data-label={t('updates.changes')}>
                {#if s && (s.release || s.commits?.length || s.changelog || s.note)}
                  <button type="button" class="link-btn" onclick={() => ((detail = inst), (detailOpen = true))}>
                    <FileText size={14} aria-hidden="true" />
                    {#if s.release}{s.release.name ?? s.release.tag}
                    {:else if s.commit_count}{t('updates.commits', { count: s.commit_count })}
                    {:else}{t('updates.see_changes')}{/if}
                  </button>
                  {#if s.breaking_hints?.length}<span class="breaking">{t('updates.possible_breaking')}</span>{/if}
                {:else}
                  <span class="muted small">—</span>
                {/if}
              </td>
              <td data-label={t('updates.checked')} class="small"><DateValue iso={inst.update.checked_at} /></td>
              {#if actionable}
                <td class="col-actions" data-label="">
                  <Button size="sm" icon={ArrowUpCircle} onclick={() => openFlow([inst.id])}>
                    {t('updates.update')}
                  </Button>
                </td>
              {/if}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
  {#if list.data && list.data.total > pageSize}
    <div class="pad-x">
      <Pagination
        page={list.data.page}
        pageSize={list.data.page_size}
        total={list.data.total}
        onchange={(p) => router.setQuery({ page: p > 1 ? String(p) : null }, { push: true })}
      />
    </div>
  {/if}
</div>

<BulkBar count={selected.size} onclear={() => (selected = new Set())}>
  <Button size="sm" variant="ghost" icon={ArrowUpCircle} onclick={() => openFlow([...selected])}>
    {t('bulk.update', { count: selected.size })}
  </Button>
</BulkBar>

{#if flowOpen}
  <UpdateFlow
    bind:open={flowOpen}
    installationIds={flowIds}
    bind:includePinned
    ondone={() => ((selected = new Set()), list.reload(), counts.reload())}
  />
{/if}

<Modal
  bind:open={detailOpen}
  variant="drawer"
  size="lg"
  title={detail ? t('updates.changes_for', { name: detail.name }) : ''}
  description={detail
    ? `${t(`tools.${detail.tool}`)} · ${detail.scope === 'local' ? (detail.project_name ?? t('scope.local')) : t('scope.global')}`
    : undefined}
>
  {#if detail?.update.summary}
    <UpdateSummaryView summary={detail.update.summary} />
  {/if}
  {#snippet footer()}
    {#if detail && actionable}
      {#if detail.source.url && repoHref(detail.source.url)}<Button
          variant="ghost"
          icon={ExternalLink}
          href={repoHref(detail.source.url) ?? undefined}
          external
        >
          {t('updates.repository')}
        </Button>{/if}
      <Button
        variant="primary"
        icon={ArrowUpCircle}
        onclick={() => detail && ((detailOpen = false), openFlow([detail.id]))}
      >
        {t('updates.update')}
      </Button>
    {/if}
  {/snippet}
</Modal>

<style>
  .meta {
    font-size: var(--text-xs);
    color: var(--c-muted);
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    align-items: baseline;
  }
  .tool-line {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s-2) var(--s-5);
    align-items: center;
  }
  .tu {
    display: inline-flex;
    gap: 6px;
    align-items: center;
    font-size: var(--text-sm);
  }
  .ext {
    display: inline-flex;
    gap: 4px;
    align-items: center;
    font-size: var(--text-sm);
  }
  .toolbar {
    display: flex;
    flex-direction: column;
    gap: var(--s-4);
    margin: var(--s-4) 0;
  }
  .row-between {
    display: flex;
    justify-content: space-between;
    gap: var(--s-3);
    flex-wrap: wrap;
    align-items: flex-start;
  }
  .hint {
    font-size: var(--text-sm);
    color: var(--c-muted);
    max-width: 80ch;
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
  .stale {
    opacity: 0.7;
  }
  .kind {
    margin-left: 6px;
    font-size: var(--text-xs);
    color: var(--c-muted);
  }
  .repo {
    color: var(--c-muted);
  }
  .inst {
    display: inline-flex;
    gap: var(--s-2);
    align-items: center;
    flex-wrap: wrap;
  }
  .avail :global(.ver) {
    color: var(--c-ok);
    font-weight: var(--weight-semibold);
  }
  .pinned,
  .breaking {
    display: block;
    font-size: var(--text-xs);
    color: var(--c-warn);
  }
  .reason {
    display: block;
    max-width: 40ch;
    color: var(--c-ink-2);
  }
  .small {
    font-size: var(--text-xs);
  }
  .link-btn {
    display: inline-flex;
    gap: 4px;
    align-items: center;
    padding: 0;
    border: 0;
    background: none;
    color: var(--c-accent);
    font-size: var(--text-sm);
    text-align: left;
  }
  .link-btn:hover {
    text-decoration: underline;
  }
</style>
