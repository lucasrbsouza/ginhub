<script lang="ts">
  import {
    CheckCheck,
    Archive,
    ArchiveRestore,
    Eye,
    EyeOff,
    X,
    BellOff,
    Inbox,
    SearchX,
    Send,
    ExternalLink,
    Search,
    MoreHorizontal,
    BellRing,
  } from '@lucide/svelte';
  import { onMount } from 'svelte';
  import { api } from '../lib/api/client';
  import type { Notification, NotificationPrefs, Paged } from '../lib/api/types';
  import { CATEGORIES, PRIORITIES, TOOL_IDS } from '../lib/api/types';
  import PageHeader from '../layouts/PageHeader.svelte';
  import Tabs from '../lib/ds/Tabs.svelte';
  import Button from '../lib/ds/Button.svelte';
  import IconButton from '../lib/ds/IconButton.svelte';
  import Menu, { type MenuItem } from '../lib/ds/Menu.svelte';
  import Checkbox from '../lib/ds/Checkbox.svelte';
  import Input from '../lib/ds/Input.svelte';
  import Pagination from '../lib/ds/Pagination.svelte';
  import Skeleton from '../lib/ds/Skeleton.svelte';
  import ErrorState from '../lib/ds/ErrorState.svelte';
  import EmptyState from '../lib/ds/EmptyState.svelte';
  import Callout from '../lib/ds/Callout.svelte';
  import Modal from '../lib/ds/Modal.svelte';
  import Badge from '../lib/ds/Badge.svelte';
  import FilterBar, { type FilterDef } from '../lib/components/FilterBar.svelte';
  import BulkBar from '../lib/components/BulkBar.svelte';
  import NotificationRow from '../lib/components/NotificationRow.svelte';
  import PriorityMark from '../lib/components/PriorityMark.svelte';
  import ToolChip from '../lib/components/ToolChip.svelte';
  import { Resource } from '../lib/utils/resource.svelte';
  import { router } from '../lib/state/router.svelte';
  import { live } from '../lib/state/live.svelte';
  import { app } from '../lib/state/app.svelte';
  import { toasts } from '../lib/state/toasts.svelte';
  import { i18n, t } from '../lib/i18n/index.svelte';
  import { errorMessage } from '../lib/utils/errors';
  import { debounce } from '../lib/utils/format';
  import { notificationBody, notificationRoute, notificationTitle } from '../lib/utils/notifications';
  import { safeHref } from '../lib/utils/markdown';
  import { permission, pushSupport } from '../lib/push';

  const status = $derived(router.query.get('status') ?? 'active');
  const page = $derived(Number(router.query.get('page') ?? 1) || 1);
  const pageSize = 30;
  const query = $derived.by(() => {
    const q: Record<string, string> = {};
    for (const k of ['category', 'priority', 'tool', 'q']) {
      const v = router.query.get(k);
      if (v) q[k] = v;
    }
    return q;
  });

  const list = new Resource((s) =>
    api.get<Paged<Notification>>(
      '/notifications',
      { ...query, status: status === 'active' ? undefined : status, page, page_size: pageSize },
      s,
    ),
  );
  const prefs = new Resource((s) => api.get<NotificationPrefs>('/settings/notifications', undefined, s));
  $effect(() => {
    void live.notifications;
    void query;
    void status;
    void page;
    list.reload();
  });
  onMount(() => prefs.reload());

  let search = $state(router.query.get('q') ?? '');
  const pushSearch = debounce((v: string) => router.setQuery({ q: v.trim() || null, page: null }), 300);

  let selected = $state(new Set<string>());
  $effect(() => {
    void query;
    void status;
    selected = new Set();
  });
  const items = $derived(list.data?.items ?? []);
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

  async function act(ids: string[], action: 'read' | 'unread' | 'archive' | 'unarchive' | 'dismiss') {
    try {
      await Promise.all(ids.map((id) => api.post(`/notifications/${id}/${action}`, {})));
      live.notifications++;
      app.refreshCounts();
      if (ids.length > 1) toasts.success(t(`notifications.done.${action}`, { count: ids.length }));
      selected = new Set();
    } catch (e) {
      toasts.error(t('notifications.action_failed'), errorMessage(e));
    }
  }

  let markingAll = $state(false);
  async function readAll() {
    markingAll = true;
    try {
      await api.post('/notifications/read-all', {});
      live.notifications++;
      app.refreshCounts();
    } catch (e) {
      toasts.error(t('notifications.action_failed'), errorMessage(e));
    } finally {
      markingAll = false;
    }
  }

  // Detail drawer, opened from the list or from ?id= (links from system notifications).
  let detail = $state<Notification | null>(null);
  let detailOpen = $state(false);
  async function open(n: Notification) {
    detail = n;
    detailOpen = true;
    if (!n.read_at) {
      await api.post(`/notifications/${n.id}/read`, {}).catch(() => {});
      live.notifications++;
      app.refreshCounts();
    }
  }
  $effect(() => {
    const id = router.query.get('id');
    if (id && (!detail || detail.id !== id)) {
      api
        .get<Notification>(`/notifications/${id}`)
        .then(open)
        .catch((e) => toasts.error(t('notifications.not_found'), errorMessage(e)));
    }
  });
  $effect(() => {
    if (!detailOpen && router.query.get('id')) router.setQuery({ id: null });
  });

  let resending = $state(false);
  async function resend(n: Notification) {
    resending = true;
    try {
      await api.post(`/notifications/${n.id}/resend`, {});
      toasts.success(t('notifications.resent'));
    } catch (e) {
      toasts.error(t('notifications.resend_failed'), errorMessage(e));
    } finally {
      resending = false;
    }
  }

  function menuFor(n: Notification): MenuItem[] {
    const unread = !n.read_at;
    return [
      {
        id: 'read',
        label: unread ? t('notifications.mark_read') : t('notifications.mark_unread'),
        icon: unread ? Eye : EyeOff,
        onselect: () => act([n.id], unread ? 'read' : 'unread'),
      },
      n.archived_at
        ? {
            id: 'unarchive',
            label: t('notifications.unarchive'),
            icon: ArchiveRestore,
            onselect: () => act([n.id], 'unarchive'),
          }
        : { id: 'archive', label: t('notifications.archive'), icon: Archive, onselect: () => act([n.id], 'archive') },
      {
        id: 'dismiss',
        label: t('notifications.dismiss'),
        icon: X,
        tone: 'danger',
        onselect: () => act([n.id], 'dismiss'),
      },
    ];
  }

  const filters = $derived<FilterDef[]>([
    {
      key: 'category',
      label: t('filters.category'),
      options: CATEGORIES.map((c) => ({ value: c, label: t(`categories.${c}`) })),
    },
    {
      key: 'priority',
      label: t('filters.priority'),
      options: PRIORITIES.map((p) => ({ value: p, label: t(`priority.${p}`) })),
    },
    { key: 'tool', label: t('filters.tool'), options: TOOL_IDS.map((id) => ({ value: id, label: t(`tools.${id}`) })) },
  ]);

  const support = pushSupport();
  const perm = permission();
  const hasFilters = $derived(Object.keys(query).length > 0);
  const snoozed = $derived(prefs.data?.snooze_until && new Date(prefs.data.snooze_until) > new Date());

  /** Group the visible page by day for orientation. */
  const groups = $derived.by(() => {
    const out: { label: string; items: Notification[] }[] = [];
    for (const n of items) {
      const label = i18n.dayLabel(n.last_occurred_at);
      const last = out[out.length - 1];
      if (last && last.label === label) last.items.push(n);
      else out.push({ label, items: [n] });
    }
    return out;
  });
  const detailUrl = $derived(
    detail?.action?.url ? safeHref(detail.action.url) : detail?.source_url ? safeHref(detail.source_url) : null,
  );
</script>

<PageHeader title={t('notifications.title')} description={t('notifications.description')}>
  {#snippet actions()}
    <Button icon={CheckCheck} loading={markingAll} disabled={app.unread === 0} onclick={readAll}>
      {t('notifications.read_all')}
    </Button>
    <Button variant="ghost" href="/settings#notifications">{t('notifications.preferences')}</Button>
  {/snippet}
</PageHeader>

{#if prefs.data && !prefs.data.enabled}
  <Callout tone="warn" title={t('notifications.disabled_title')}>
    <p>{t('notifications.disabled_body')} <a href="/settings#notifications">{t('notifications.open_settings')}</a></p>
  </Callout>
{:else if snoozed && prefs.data?.snooze_until}
  <Callout tone="info" title={t('notifications.snoozed_title')}>
    <p>
      {t('notifications.snoozed_body', { until: i18n.dateTime(prefs.data.snooze_until) })}
      <a href="/settings#notifications">{t('notifications.open_settings')}</a>
    </p>
  </Callout>
{:else if support.supported && perm === 'default'}
  <Callout tone="info" title={t('notifications.push_offer_title')}>
    <p>{t('notifications.push_offer_body')} <a href="/settings#push">{t('notifications.push_offer_link')}</a></p>
  </Callout>
{:else if support.supported && perm === 'denied'}
  <Callout tone="warn" title={t('push.denied_title')}><p>{t('push.denied_body')}</p></Callout>
{/if}

<div class="toolbar">
  <Tabs
    label={t('notifications.views')}
    idPrefix="nt"
    active={status}
    items={[
      { id: 'active', label: t('notifications.view.active') },
      { id: 'unread', label: t('notifications.view.unread'), count: app.unread || null },
      { id: 'archived', label: t('notifications.view.archived') },
      { id: 'all', label: t('notifications.view.all') },
    ]}
    onchange={(id) => router.setQuery({ status: id === 'active' ? null : id, page: null }, { push: true })}
  />
  <div class="row">
    <div class="search">
      <Input
        size="sm"
        type="search"
        icon={Search}
        bind:value={search}
        placeholder={t('notifications.search')}
        aria-label={t('notifications.search')}
        oninput={(e) => pushSearch((e.currentTarget as HTMLInputElement).value)}
      />
    </div>
    <FilterBar {filters} />
  </div>
</div>

<div class="results" role="tabpanel" id="nt-panel-{status}" aria-labelledby="nt-{status}" aria-busy={list.loading}>
  {#if list.error && !list.data}
    <div class="pad"><ErrorState error={list.error} onretry={() => list.reload()} /></div>
  {:else if !list.loaded}
    <div class="pad"><Skeleton lines={6} height="20px" /></div>
  {:else if items.length === 0}
    {#if hasFilters}
      <EmptyState icon={SearchX} title={t('notifications.no_results')} body={t('inventory.no_results_body')} />
    {:else if status === 'unread'}
      <EmptyState icon={CheckCheck} title={t('notifications.no_unread')} body={t('notifications.no_unread_body')} />
    {:else if status === 'archived'}
      <EmptyState icon={Archive} title={t('notifications.no_archived')} />
    {:else if prefs.data && !prefs.data.enabled}
      <EmptyState icon={BellOff} title={t('notifications.disabled_title')} body={t('notifications.disabled_body')} />
    {:else}
      <EmptyState icon={Inbox} title={t('notifications.empty')} body={t('notifications.empty_body')} />
    {/if}
  {:else}
    <div class="select-all">
      <Checkbox
        label={t('bulk.select_page')}
        checked={allState === 'all'}
        indeterminate={allState === 'some'}
        onchange={(e) =>
          (selected = (e.currentTarget as HTMLInputElement).checked ? new Set(items.map((n) => n.id)) : new Set())}
      />
      <span class="muted small">{t('notifications.total', { count: list.data?.total ?? 0 })}</span>
    </div>
    {#each groups as g (g.label)}
      <h2 class="day">{g.label}</h2>
      <ul class="list" class:stale={list.loading}>
        {#each g.items as n (n.id)}
          <li class:archived={!!n.archived_at}>
            <NotificationRow notification={n} onopen={open}>
              {#snippet lead()}
                <span class="lead">
                  <Checkbox
                    hideLabel
                    label={t('bulk.select_item', { name: notificationTitle(n) })}
                    checked={selected.has(n.id)}
                    onchange={(e) => toggle(n.id, (e.currentTarget as HTMLInputElement).checked)}
                  />
                </span>
              {/snippet}
              {#snippet actions()}
                <Menu items={menuFor(n)} label={t('notifications.actions')}>
                  {#snippet trigger({ props })}<IconButton
                      size="sm"
                      icon={MoreHorizontal}
                      label={t('notifications.actions')}
                      tooltip={false}
                      {...props}
                    />{/snippet}
                </Menu>
              {/snippet}
            </NotificationRow>
          </li>
        {/each}
      </ul>
    {/each}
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
  <Button size="sm" variant="ghost" icon={Eye} onclick={() => act([...selected], 'read')}>
    {t('notifications.mark_read')}
  </Button>
  {#if status === 'archived'}
    <Button size="sm" variant="ghost" icon={ArchiveRestore} onclick={() => act([...selected], 'unarchive')}>
      {t('notifications.unarchive')}
    </Button>
  {:else}
    <Button size="sm" variant="ghost" icon={Archive} onclick={() => act([...selected], 'archive')}>
      {t('notifications.archive')}
    </Button>
  {/if}
  <Button size="sm" variant="ghost" icon={X} onclick={() => act([...selected], 'dismiss')}>
    {t('notifications.dismiss')}
  </Button>
</BulkBar>

<Modal bind:open={detailOpen} variant="drawer" size="md" title={detail ? notificationTitle(detail) : ''}>
  {#if detail}
    {@const d = detail}
    {@const route = notificationRoute(d)}
    <div class="detail">
      <div class="tags">
        <PriorityMark priority={d.priority} showLabel />
        <Badge tone="outline">{t(`categories.${d.category}`)}</Badge>
        {#if d.tool}<ToolChip tool={d.tool} />{/if}
      </div>
      <p class="body">{notificationBody(d)}</p>
      {#if i18n.has(`events.${d.event_type}.action`)}
        <div class="rec">
          <p class="rec-title">{t('notifications.recommended')}</p>
          <p>{t(`events.${d.event_type}.action`)}</p>
        </div>
      {/if}
      <dl class="facts">
        {#if d.integration_name}<dt>{t('notifications.integration')}</dt>
          <dd>
            {#if d.integration_id}<a href="/integrations/{d.integration_id}">
                {d.integration_name}
              </a>{:else}{d.integration_name}{/if}
          </dd>{/if}
        {#if d.project_name}<dt>{t('common.project')}</dt>
          <dd>{d.project_name}</dd>{/if}
        <dt>{t('notifications.first')}</dt>
        <dd>{i18n.dateTime(d.created_at)}</dd>
        {#if d.occurrences > 1}<dt>{t('notifications.last')}</dt>
          <dd>{i18n.dateTime(d.last_occurred_at)} ({t('notifications.occurrences', { count: d.occurrences })})</dd>{/if}
        <dt>{t('notifications.source')}</dt>
        <dd>
          {d.source_label ?? t('notifications.source_hub')}
          {#if d.source_url && safeHref(d.source_url)}<a
              class="ext"
              href={safeHref(d.source_url)}
              target="_blank"
              rel="noopener noreferrer"
            >
              <ExternalLink size={13} aria-hidden="true" /><span class="sr-only">{t('common.open_link')}</span>
            </a>{/if}
        </dd>
        <dt>{t('notifications.delivery')}</dt>
        <dd>
          {#if !d.push_eligible}{t('notifications.center_only')}
          {:else if d.delivery.sent}{t('notifications.pushed', { count: d.delivery.sent })}
          {:else if d.delivery.pending}{t('notifications.push_pending')}
          {:else if d.delivery.failed}{t('notifications.push_failed', { count: d.delivery.failed })}
          {:else}{t('notifications.push_none')}{/if}
        </dd>
        {#if d.read_at}<dt>{t('notifications.read_at')}</dt>
          <dd>{i18n.dateTime(d.read_at)}</dd>{/if}
        {#if d.expires_at}<dt>{t('notifications.expires')}</dt>
          <dd>{i18n.date(d.expires_at)}</dd>{/if}
      </dl>
    </div>
  {/if}
  {#snippet footer()}
    {#if detail}
      {@const d = detail}
      <Button
        variant="ghost"
        icon={d.archived_at ? ArchiveRestore : Archive}
        onclick={() => (act([d.id], d.archived_at ? 'unarchive' : 'archive'), (detailOpen = false))}
      >
        {d.archived_at ? t('notifications.unarchive') : t('notifications.archive')}
      </Button>
      {#if d.push_eligible}<Button variant="ghost" icon={Send} loading={resending} onclick={() => resend(d)}>
          {t('notifications.resend')}
        </Button>{/if}
      {#if detailUrl && !notificationRoute(d)}<Button icon={ExternalLink} href={detailUrl} external>
          {t('notifications.open_source')}
        </Button>{/if}
      {#if notificationRoute(d)}
        <Button
          variant="primary"
          icon={BellRing}
          onclick={() => ((detailOpen = false), router.navigate(notificationRoute(d)!))}
        >
          {t(`notifications.go.${d.action?.kind ?? 'details'}`)}
        </Button>
      {/if}
    {/if}
  {/snippet}
</Modal>

<style>
  .toolbar {
    display: flex;
    flex-direction: column;
    gap: var(--s-4);
    margin: var(--s-4) 0;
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
  @media (max-width: 760px) {
    .search {
      flex: 1 1 100%;
    }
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
  .select-all {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--s-3);
    padding: var(--s-2) var(--s-5);
    border-bottom: 1px solid var(--c-line);
    background: var(--c-raised);
  }
  .day {
    padding: var(--s-3) var(--s-5) var(--s-1);
    font-size: var(--text-xs);
    font-weight: var(--weight-semibold);
    color: var(--c-muted);
  }
  .list {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .list > li + li {
    border-top: 1px solid var(--c-line);
  }
  .list > li:hover {
    background: var(--c-hover);
  }
  .archived {
    opacity: 0.75;
  }
  .stale {
    opacity: 0.7;
  }
  .lead {
    margin-top: 1px;
  }
  .small {
    font-size: var(--text-xs);
  }
  .detail {
    display: flex;
    flex-direction: column;
    gap: var(--s-4);
  }
  .tags {
    display: flex;
    gap: var(--s-3);
    align-items: center;
    flex-wrap: wrap;
  }
  .body {
    font-size: var(--text-md);
    overflow-wrap: anywhere;
  }
  .rec {
    padding: var(--s-3) var(--s-4);
    border-radius: var(--radius-sm);
    background: var(--c-accent-soft);
    color: var(--c-accent-soft-ink);
    font-size: var(--text-sm);
  }
  .rec-title {
    font-weight: var(--weight-semibold);
    margin-bottom: 2px;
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
  .ext {
    margin-left: 4px;
  }
</style>
