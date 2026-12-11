<script lang="ts">
  import {
    RefreshCw,
    Download,
    ArrowUpCircle,
    Power,
    PowerOff,
    Trash2,
    SearchX,
    PackageOpen,
    ArrowUpDown,
  } from '@lucide/svelte';
  import { onMount } from 'svelte';
  import { api } from '../lib/api/client';
  import type { Facets, Installation, Integration, MatrixRow, Paged, Project, ToolId } from '../lib/api/types';
  import { TOOL_IDS } from '../lib/api/types';
  import PageHeader from '../layouts/PageHeader.svelte';
  import Tabs from '../lib/ds/Tabs.svelte';
  import Button from '../lib/ds/Button.svelte';
  import Badge from '../lib/ds/Badge.svelte';
  import Checkbox from '../lib/ds/Checkbox.svelte';
  import Pagination from '../lib/ds/Pagination.svelte';
  import Skeleton from '../lib/ds/Skeleton.svelte';
  import ErrorState from '../lib/ds/ErrorState.svelte';
  import EmptyState from '../lib/ds/EmptyState.svelte';
  import Select from '../lib/ds/Select.svelte';
  import FilterBar, { type FilterDef } from '../lib/components/FilterBar.svelte';
  import BulkBar from '../lib/components/BulkBar.svelte';
  import ToolChip from '../lib/components/ToolChip.svelte';
  import ScopeTag from '../lib/components/ScopeTag.svelte';
  import StatusTag from '../lib/components/StatusTag.svelte';
  import UpdateTag from '../lib/components/UpdateTag.svelte';
  import VersionText from '../lib/components/VersionText.svelte';
  import DateValue from '../lib/components/DateValue.svelte';
  import PathText from '../lib/components/PathText.svelte';
  import CompatGlyph from '../lib/components/CompatGlyph.svelte';
  import UpdateFlow from '../lib/components/UpdateFlow.svelte';
  import ToggleFlow from '../lib/components/ToggleFlow.svelte';
  import RemoveFlow from '../lib/components/RemoveFlow.svelte';
  import { Resource } from '../lib/utils/resource.svelte';
  import { router } from '../lib/state/router.svelte';
  import { live } from '../lib/state/live.svelte';
  import { toasts } from '../lib/state/toasts.svelte';
  import { i18n, t } from '../lib/i18n/index.svelte';
  import { errorMessage } from '../lib/utils/errors';

  const SAVED = 'ginhub.inventory.query';
  const FILTER_KEYS = [
    'q',
    'tool',
    'kind',
    'scope',
    'project_id',
    'status',
    'update',
    'origin',
    'managed',
    'flag',
    'sort',
    'order',
    'page',
  ];

  // Restore the last filters when arriving without any (filters persist across navigation).
  onMount(() => {
    if (!location.search) {
      const saved = sessionStorage.getItem(SAVED);
      if (saved && saved !== '?') router.navigate(`/inventory${saved}`, { replace: true });
    }
  });
  $effect(() => {
    if (router.route.name === 'inventory') sessionStorage.setItem(SAVED, router.search);
  });

  const view = $derived(router.query.get('view') ?? 'integrations');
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

  const facets = new Resource((s) => api.get<Facets>('/inventory/facets', undefined, s));
  const projects = new Resource((s) => api.get<{ items: Project[] }>('/projects', undefined, s));
  const list = new Resource<Paged<Integration | Installation | MatrixRow>>((s) => {
    const path = view === 'installations' ? '/installations' : view === 'matrix' ? '/compatibility' : '/integrations';
    return api.get(path, { ...filterQuery, page, page_size: pageSize }, s);
  });

  $effect(() => {
    void live.inventory;
    facets.reload();
    projects.reload();
  });
  $effect(() => {
    void live.inventory;
    void view;
    void filterQuery;
    void page;
    list.reload();
  });

  // Selection (installation ids, resolved from integrations when needed).
  let selected = $state(new Set<string>());
  $effect(() => {
    void view;
    void filterQuery;
    selected = new Set();
  });

  const items = $derived(list.data?.items ?? []);
  const integrations = $derived(view === 'integrations' ? (items as Integration[]) : []);
  const installations = $derived(view === 'installations' ? (items as Installation[]) : []);
  const matrix = $derived(view === 'matrix' ? (items as MatrixRow[]) : []);

  const selectableIds = $derived(
    view === 'integrations' ? integrations.map((i) => i.id) : installations.map((i) => i.id),
  );
  const allState = $derived(
    selectableIds.length === 0
      ? 'none'
      : selectableIds.every((id) => selected.has(id))
        ? 'all'
        : selectableIds.some((id) => selected.has(id))
          ? 'some'
          : 'none',
  );

  function toggle(id: string, on: boolean) {
    const next = new Set(selected);
    if (on) next.add(id);
    else next.delete(id);
    selected = next;
  }
  function toggleAll(on: boolean) {
    selected = on ? new Set(selectableIds) : new Set();
  }

  /** Installation ids behind the current selection. */
  const selectedInstallations = $derived.by<Installation[]>(() => {
    if (view === 'integrations') return integrations.filter((g) => selected.has(g.id)).flatMap((g) => g.installations);
    return installations.filter((i) => selected.has(i.id));
  });
  const updatable = $derived(
    selectedInstallations
      .filter((i) => i.update.status === 'available' || i.update.status === 'pinned_newer')
      .map((i) => i.id),
  );
  const enablable = $derived(selectedInstallations.filter((i) => i.status === 'disabled').map((i) => i.id));
  const disablable = $derived(selectedInstallations.filter((i) => i.status === 'active').map((i) => i.id));
  const removable = $derived(selectedInstallations.filter((i) => !i.read_only).map((i) => i.id));

  let flowIds = $state<string[]>([]);
  let updateOpen = $state(false);
  let toggleOpen = $state(false);
  let toggleEnable = $state(true);
  let removeOpen = $state(false);

  function startUpdate() {
    flowIds = updatable;
    updateOpen = true;
  }
  function startToggle(enable: boolean) {
    flowIds = enable ? enablable : disablable;
    toggleEnable = enable;
    toggleOpen = true;
  }
  function startRemove() {
    flowIds = removable;
    removeOpen = true;
  }
  function done() {
    selected = new Set();
    list.reload();
  }

  let scanning = $state(false);
  async function scan() {
    scanning = true;
    try {
      await api.post('/inventory/scan', {});
      toasts.info(t('inventory.scan_started'), t('inventory.scan_started_body'));
    } catch (e) {
      toasts.error(t('inventory.scan_failed'), errorMessage(e));
    } finally {
      scanning = false;
    }
  }

  const facetLabel = (label: string, n: number | undefined) => (n != null ? `${label} (${i18n.number(n)})` : label);
  const filters = $derived<FilterDef[]>([
    {
      key: 'kind',
      label: t('filters.kind'),
      options: (['skill', 'plugin'] as const).map((k) => ({
        value: k,
        label: facetLabel(t(`kinds.${k}`), facets.data?.kind[k]),
      })),
    },
    {
      key: 'tool',
      label: t('filters.tool'),
      options: TOOL_IDS.map((id) => ({ value: id, label: facetLabel(t(`tools.${id}`), facets.data?.tool[id]) })),
    },
    {
      key: 'scope',
      label: t('filters.scope'),
      options: (['global', 'local'] as const).map((s) => ({
        value: s,
        label: facetLabel(t(`scope.${s}`), facets.data?.scope[s]),
      })),
    },
    {
      key: 'project_id',
      label: t('filters.project'),
      options: (projects.data?.items ?? []).map((p) => ({ value: p.id, label: p.name })),
    },
    {
      key: 'status',
      label: t('filters.status'),
      options: (['active', 'disabled', 'problem', 'unknown'] as const).map((s) => ({
        value: s,
        label: facetLabel(t(`status.${s}`), facets.data?.status[s]),
      })),
    },
    {
      key: 'update',
      label: t('filters.update'),
      options: (['available', 'pinned_newer', 'up_to_date', 'error', 'not_checkable'] as const).map((s) => ({
        value: s,
        label: facetLabel(t(`updates.status.${s}`), facets.data?.update_status[s]),
      })),
    },
    {
      key: 'flag',
      label: t('filters.flag'),
      options: ['duplicates', 'conflicts', 'modified', 'problems', 'unknown_source'].map((f) => ({
        value: f,
        label: t(`flags.${f}`),
      })),
    },
    {
      key: 'origin',
      label: t('filters.origin'),
      options: Object.entries(facets.data?.origin ?? {}).map(([o, n]) => ({
        value: o,
        label: facetLabel(t(`origins.${o}`), n),
      })),
    },
    {
      key: 'managed',
      label: t('filters.managed'),
      options: [
        { value: 'hub', label: t('filters.managed_hub') },
        { value: 'external', label: t('filters.managed_external') },
      ],
    },
  ]);

  const sortOptions = $derived([
    { value: '', label: t('sort.name') },
    { value: 'updated', label: t('sort.updated') },
    { value: 'installed', label: t('sort.installed') },
    { value: 'first_seen', label: t('sort.first_seen') },
    ...(view === 'integrations'
      ? [
          { value: 'tools', label: t('sort.tools') },
          { value: 'updates', label: t('sort.updates') },
        ]
      : []),
    ...(view === 'installations' ? [{ value: 'tool', label: t('sort.tool') }] : []),
  ]);

  const hasFilters = $derived(Object.keys(filterQuery).some((k) => k !== 'sort' && k !== 'order' && k !== 'page'));
  const versionsOf = (g: Integration) =>
    [...new Set(g.installations.map((i) => i.version).filter(Boolean))] as string[];
</script>

<PageHeader title={t('inventory.title')} description={t('inventory.description')}>
  {#snippet actions()}
    <Button icon={RefreshCw} loading={scanning} onclick={scan}>{t('inventory.scan')}</Button>
    <Button variant="primary" icon={Download} href="/install">{t('inventory.install')}</Button>
  {/snippet}
</PageHeader>

<div class="toolbar">
  <Tabs
    label={t('inventory.views')}
    idPrefix="inv"
    active={view}
    items={[
      {
        id: 'integrations',
        label: t('inventory.view.integrations'),
        count: view === 'integrations' ? (list.data?.total ?? null) : null,
      },
      {
        id: 'installations',
        label: t('inventory.view.installations'),
        count: view === 'installations' ? (list.data?.total ?? null) : null,
      },
      { id: 'matrix', label: t('inventory.view.matrix') },
    ]}
    onchange={(id) =>
      router.setQuery({ view: id === 'integrations' ? null : id, page: null, sort: null }, { push: true })}
  />
  <div class="filters-row">
    <FilterBar {filters} />
    {#if view !== 'matrix'}
      <label class="sort">
        <ArrowUpDown size={15} aria-hidden="true" />
        <span class="sr-only">{t('sort.label')}</span>
        <Select
          size="sm"
          value={router.query.get('sort') ?? ''}
          options={sortOptions}
          onchange={(e) => router.setQuery({ sort: (e.currentTarget as HTMLSelectElement).value || null, page: null })}
        />
      </label>
    {/if}
  </div>
</div>

<div class="results" id="inv-panel-{view}" role="tabpanel" aria-labelledby="inv-{view}" aria-busy={list.loading}>
  {#if list.error && !list.data}
    <div class="pad"><ErrorState error={list.error} onretry={() => list.reload()} /></div>
  {:else if !list.loaded}
    <div class="pad"><Skeleton lines={8} height="18px" /></div>
  {:else if items.length === 0}
    {#if hasFilters}
      <EmptyState icon={SearchX} title={t('inventory.no_results')} body={t('inventory.no_results_body')}>
        {#snippet actions()}<Button onclick={() => router.navigate('/inventory')}>
            {t('filters.clear')}
          </Button>{/snippet}
      </EmptyState>
    {:else}
      <EmptyState icon={PackageOpen} title={t('inventory.empty')} body={t('inventory.empty_body')}>
        {#snippet actions()}
          <Button variant="primary" icon={RefreshCw} loading={scanning} onclick={scan}>{t('inventory.scan')}</Button>
          <Button href="/projects">{t('inventory.add_projects')}</Button>
        {/snippet}
      </EmptyState>
    {/if}
  {:else if view === 'integrations'}
    <div class="table-wrap" class:stale={list.loading}>
      <table class="dtable stack-mobile">
        <caption class="sr-only">{t('inventory.view.integrations')}</caption>
        <thead>
          <tr>
            <th scope="col" class="col-check">
              <Checkbox
                hideLabel
                label={t('bulk.select_all')}
                checked={allState === 'all'}
                indeterminate={allState === 'some'}
                onchange={(e) => toggleAll((e.currentTarget as HTMLInputElement).checked)}
              />
            </th>
            <th scope="col">{t('common.name')}</th>
            <th scope="col">{t('common.tools')}</th>
            <th scope="col">{t('common.scope')}</th>
            <th scope="col">{t('common.version')}</th>
            <th scope="col">{t('common.update')}</th>
            <th scope="col">{t('common.notes')}</th>
          </tr>
        </thead>
        <tbody>
          {#each integrations as g (g.id)}
            {@const versions = versionsOf(g)}
            <tr class:selected={selected.has(g.id)}>
              <td class="col-check" data-label="">
                <Checkbox
                  hideLabel
                  label={t('bulk.select_item', { name: g.name })}
                  checked={selected.has(g.id)}
                  onchange={(e) => toggle(g.id, (e.currentTarget as HTMLInputElement).checked)}
                />
              </td>
              <td data-label="">
                <a class="primary-link" href="/integrations/{g.id}">{g.display_name ?? g.name}</a>
                <span class="kind">{t(`kinds.${g.kind}`)}</span>
                {#if g.description}<span class="sub" title={g.description}>{g.description}</span>{/if}
              </td>
              <td data-label={t('common.tools')}>
                <span class="chips">
                  {#each g.tools as tool (tool)}<ToolChip {tool} compact />{/each}
                </span>
              </td>
              <td data-label={t('common.scope')} class="nowrap small">
                {#if g.stats.globals}{t('inventory.n_global', { count: g.stats.globals })}{/if}
                {#if g.stats.globals && g.stats.locals}<br />{/if}
                {#if g.stats.locals}{t('inventory.n_local', { count: g.stats.locals })}{/if}
              </td>
              <td data-label={t('common.version')}>
                {#if versions.length === 0}<span class="muted small">—</span>
                {:else if versions.length === 1}<VersionText version={versions[0]} />
                {:else}<span class="small warn-text" title={versions.join(', ')}>
                    {t('inventory.n_versions', { count: versions.length })}
                  </span>{/if}
              </td>
              <td data-label={t('common.update')}>
                {#if g.stats.updates}<Badge tone="warn" icon={ArrowUpCircle}>
                    {t('inventory.n_updates', { count: g.stats.updates })}
                  </Badge>
                {:else if g.stats.pinned_newer}<Badge tone="outline">{t('updates.status.pinned_newer')}</Badge>
                {:else}<span class="muted small">—</span>{/if}
              </td>
              <td data-label={t('common.notes')}>
                <span class="flags">
                  {#if g.flags.problem}<Badge tone="danger">{t('flags.problem')}</Badge>{/if}
                  {#if g.stats.disabled}<Badge tone="neutral">
                      {t('inventory.n_disabled', { count: g.stats.disabled })}
                    </Badge>{/if}
                  {#if g.flags.version_conflict}<Badge tone="warn">{t('flags.conflict')}</Badge>{/if}
                  {#if g.flags.modified}<Badge tone="warn">{t('flags.modified')}</Badge>{/if}
                  {#if g.flags.duplicate}<Badge tone="outline">{t('flags.duplicate')}</Badge>{/if}
                  {#if g.stats.managed}<Badge tone="accent">{t('inventory.managed')}</Badge>{/if}
                  {#if g.flags.unknown_source}<span class="muted small">{t('flags.unknown_source')}</span>{/if}
                </span>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {:else if view === 'installations'}
    <div class="table-wrap" class:stale={list.loading}>
      <table class="dtable stack-mobile">
        <caption class="sr-only">{t('inventory.view.installations')}</caption>
        <thead>
          <tr>
            <th scope="col" class="col-check">
              <Checkbox
                hideLabel
                label={t('bulk.select_all')}
                checked={allState === 'all'}
                indeterminate={allState === 'some'}
                onchange={(e) => toggleAll((e.currentTarget as HTMLInputElement).checked)}
              />
            </th>
            <th scope="col">{t('common.name')}</th>
            <th scope="col">{t('common.tool')}</th>
            <th scope="col">{t('common.scope')}</th>
            <th scope="col">{t('common.version')}</th>
            <th scope="col">{t('common.status')}</th>
            <th scope="col">{t('common.update')}</th>
            <th scope="col">{t('inventory.installed_at')}</th>
          </tr>
        </thead>
        <tbody>
          {#each installations as inst (inst.id)}
            <tr class:selected={selected.has(inst.id)}>
              <td class="col-check" data-label="">
                <Checkbox
                  hideLabel
                  label={t('bulk.select_item', { name: inst.name })}
                  checked={selected.has(inst.id)}
                  onchange={(e) => toggle(inst.id, (e.currentTarget as HTMLInputElement).checked)}
                />
              </td>
              <td data-label="">
                <a class="primary-link" href="/integrations/{inst.integration_id}">{inst.name}</a>
                <span class="kind">{t(`kinds.${inst.kind}`)}</span>
                <span class="sub"><PathText path={inst.path} truncate /></span>
              </td>
              <td data-label={t('common.tool')}><ToolChip tool={inst.tool} /></td>
              <td data-label={t('common.scope')}>
                <ScopeTag scope={inst.scope} project={inst.project_name} projectId={inst.project_id} />
              </td>
              <td data-label={t('common.version')}>
                <VersionText version={inst.version} commit={inst.source.commit} />
              </td>
              <td data-label={t('common.status')}><StatusTag status={inst.status} detail={inst.status_detail} /></td>
              <td data-label={t('common.update')}><UpdateTag update={inst.update} compact /></td>
              <td data-label={t('inventory.installed_at')} class="small">
                <DateValue
                  iso={inst.installed_at}
                  confidence={inst.installed_at_confidence}
                  source={inst.installed_at_source}
                  mode="date"
                />
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {:else}
    <div class="table-wrap" class:stale={list.loading}>
      <table class="dtable matrix">
        <caption class="sr-only">{t('inventory.view.matrix')}</caption>
        <thead>
          <tr>
            <th scope="col">{t('common.name')}</th>
            {#each TOOL_IDS as tool (tool)}<th scope="col" class="mcol"><ToolChip {tool} /></th>{/each}
          </tr>
        </thead>
        <tbody>
          {#each matrix as row (row.id)}
            <tr>
              <th scope="row">
                <a class="primary-link" href="/integrations/{row.id}?tab=compatibility">
                  {row.display_name ?? row.name}
                </a> <span class="kind">{t(`kinds.${row.kind}`)}</span>
              </th>
              {#each TOOL_IDS as tool (tool)}
                {@const c = row.compatibility[tool as ToolId]}
                <td class="mcol">
                  <span class="cell">
                    {#if c}<CompatGlyph status={c.status} />{:else}<CompatGlyph status="unverified" />{/if}
                    {#if row.tools.includes(tool as ToolId)}<span
                        class="installed"
                        title={t('inventory.installed_here')}
                      >
                        {t('inventory.installed_short')}
                      </span>{/if}
                    {#if c?.origin === 'user'}<span class="tested" title={t('compat.user_tested')}>✎</span>{/if}
                  </span>
                </td>
              {/each}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    <div class="legend" aria-label={t('compat.legend')}>
      {#each ['compatible', 'partial', 'incompatible', 'unverified'] as s (s)}<CompatGlyph
          status={s as 'compatible'}
          showLabel
        />{/each}
      <span class="small muted">{t('inventory.installed_short')} = {t('inventory.installed_here')}</span>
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
  <Button size="sm" variant="ghost" icon={ArrowUpCircle} disabled={!updatable.length} onclick={startUpdate}>
    {t('bulk.update', { count: updatable.length })}
  </Button>
  <Button size="sm" variant="ghost" icon={Power} disabled={!enablable.length} onclick={() => startToggle(true)}>
    {t('bulk.enable', { count: enablable.length })}
  </Button>
  <Button size="sm" variant="ghost" icon={PowerOff} disabled={!disablable.length} onclick={() => startToggle(false)}>
    {t('bulk.disable', { count: disablable.length })}
  </Button>
  <Button size="sm" variant="ghost" icon={Trash2} disabled={!removable.length} onclick={startRemove}>
    {t('bulk.remove', { count: removable.length })}
  </Button>
</BulkBar>

{#if updateOpen}<UpdateFlow bind:open={updateOpen} installationIds={flowIds} ondone={done} />{/if}
{#if toggleOpen}<ToggleFlow bind:open={toggleOpen} installationIds={flowIds} enable={toggleEnable} ondone={done} />{/if}
{#if removeOpen}<RemoveFlow bind:open={removeOpen} installationIds={flowIds} ondone={done} />{/if}

<style>
  .toolbar {
    display: flex;
    flex-direction: column;
    gap: var(--s-4);
    margin-bottom: var(--s-4);
  }
  .filters-row {
    display: flex;
    gap: var(--s-2);
    align-items: flex-start;
    justify-content: space-between;
    flex-wrap: wrap;
  }
  .sort {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--c-muted);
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
    transition: opacity var(--dur-fast);
  }
  .kind {
    margin-left: 6px;
    font-size: var(--text-xs);
    color: var(--c-muted);
  }
  .chips {
    display: inline-flex;
    gap: 4px;
    flex-wrap: wrap;
  }
  .flags {
    display: inline-flex;
    gap: 4px;
    flex-wrap: wrap;
    align-items: center;
  }
  .small {
    font-size: var(--text-xs);
  }
  .warn-text {
    color: var(--c-warn);
    font-weight: var(--weight-semibold);
  }
  .matrix th[scope='row'] {
    font-weight: var(--weight-regular);
    text-align: left;
    padding: 10px var(--s-3) 10px var(--s-5);
    border-bottom: 1px solid var(--c-line);
    background: var(--c-surface);
    position: sticky;
    left: 0;
    min-width: 200px;
  }
  .mcol {
    text-align: center;
  }
  .matrix th.mcol {
    text-align: center;
  }
  .cell {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .installed {
    font-size: 10.5px;
    font-weight: var(--weight-bold);
    color: var(--c-accent);
    padding: 0 5px;
    border-radius: var(--radius-xs);
    background: var(--c-accent-soft);
  }
  .tested {
    font-size: 12px;
    color: var(--c-muted);
  }
  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s-2) var(--s-5);
    padding: var(--s-3) var(--s-5);
    border-top: 1px solid var(--c-line);
    background: var(--c-raised);
  }
</style>
