<script lang="ts">
  import {
    ArrowUpCircle,
    TriangleAlert,
    Wrench,
    FileWarning,
    GitCompare,
    BellRing,
    RefreshCw,
    BellPlus,
    ChevronRight,
    Activity,
  } from '@lucide/svelte';
  import type { LucideIcon } from '@lucide/svelte';
  import { api } from '../lib/api/client';
  import type { Dashboard } from '../lib/api/types';
  import Panel from '../lib/ds/Panel.svelte';
  import Button from '../lib/ds/Button.svelte';
  import Skeleton from '../lib/ds/Skeleton.svelte';
  import ErrorState from '../lib/ds/ErrorState.svelte';
  import Callout from '../lib/ds/Callout.svelte';
  import EmptyState from '../lib/ds/EmptyState.svelte';
  import ToolChip from '../lib/components/ToolChip.svelte';
  import VersionText from '../lib/components/VersionText.svelte';
  import DateValue from '../lib/components/DateValue.svelte';
  import NotificationRow from '../lib/components/NotificationRow.svelte';
  import OperationRow from '../lib/components/OperationRow.svelte';
  import { Resource } from '../lib/utils/resource.svelte';
  import { live } from '../lib/state/live.svelte';
  import { toasts } from '../lib/state/toasts.svelte';
  import { i18n, t } from '../lib/i18n/index.svelte';
  import { errorMessage } from '../lib/utils/errors';

  const res = new Resource((signal) => api.get<Dashboard>('/dashboard', undefined, signal));
  $effect(() => {
    void live.inventory;
    void live.notifications;
    void live.jobs;
    void live.tools;
    void live.operations;
    res.reload();
  });

  interface Attention {
    id: string;
    icon: LucideIcon;
    tone: 'warn' | 'danger' | 'accent';
    text: string;
    href: string;
  }

  const d = $derived(res.data);
  const attention = $derived.by<Attention[]>(() => {
    if (!d) return [];
    const inv = d.inventory;
    const items: Attention[] = [];
    const highUnread = (d.notifications.by_priority.critical ?? 0) + (d.notifications.by_priority.high ?? 0);
    if (highUnread)
      items.push({
        id: 'alerts',
        icon: BellRing,
        tone: 'danger',
        text: t('dashboard.attention.alerts', { count: highUnread }),
        href: '/notifications?status=unread&priority=critical,high',
      });
    if (inv.problems)
      items.push({
        id: 'problems',
        icon: TriangleAlert,
        tone: 'danger',
        text: t('dashboard.attention.problems', { count: inv.problems }),
        href: '/inventory?flag=problems',
      });
    if (inv.updates_available)
      items.push({
        id: 'updates',
        icon: ArrowUpCircle,
        tone: 'warn',
        text: t('dashboard.attention.updates', { count: inv.updates_available }),
        href: '/updates',
      });
    if (inv.tool_updates)
      items.push({
        id: 'tools',
        icon: Wrench,
        tone: 'warn',
        text: t('dashboard.attention.tool_updates', { count: inv.tool_updates }),
        href: '/tools',
      });
    if (inv.locally_modified)
      items.push({
        id: 'modified',
        icon: FileWarning,
        tone: 'accent',
        text: t('dashboard.attention.modified', { count: inv.locally_modified }),
        href: '/inventory?flag=modified',
      });
    if (inv.version_conflicts)
      items.push({
        id: 'conflicts',
        icon: GitCompare,
        tone: 'accent',
        text: t('dashboard.attention.conflicts', { count: inv.version_conflicts }),
        href: '/inventory?flag=conflicts',
      });
    if (inv.update_errors)
      items.push({
        id: 'errors',
        icon: TriangleAlert,
        tone: 'accent',
        text: t('dashboard.attention.update_errors', { count: inv.update_errors }),
        href: '/updates?update=error',
      });
    return items;
  });

  const lastCheck = $derived(d?.jobs.find((j) => j.id === 'check_integration_updates')?.last_finished_at ?? null);
  const scanJob = $derived(d?.jobs.find((j) => j.id === 'inventory_scan'));
  const worker = $derived(d ? (d.worker_enabled ? (d.worker.active ? 'active' : 'stalled') : 'disabled') : null);

  let checking = $state(false);
  async function checkNow() {
    checking = true;
    try {
      await api.post('/updates/check', {});
      await api.post('/tools/check', {});
      toasts.info(t('dashboard.check_started'), t('dashboard.check_started_body'));
    } catch (e) {
      toasts.error(t('dashboard.check_failed'), errorMessage(e));
    } finally {
      checking = false;
    }
  }
</script>

{#if res.error && !d}
  <ErrorState error={res.error} onretry={() => res.reload()} />
{:else if !d}
  <div class="stack" aria-busy="true">
    <Skeleton height="40px" width="60%" />
    <Skeleton height="18px" width="40%" />
    <div class="skel-grid"><Skeleton height="220px" radius="10px" /><Skeleton height="220px" radius="10px" /></div>
  </div>
{:else}
  <section class="statement" aria-labelledby="statement">
    <h1 id="statement" class:calm={attention.length === 0}>
      {#if attention.length === 0}{t('dashboard.all_good')}{:else}{t('dashboard.needs_you', {
          count: attention.length,
        })}{/if}
    </h1>
    <p class="lede">
      {t('dashboard.lede', {
        integrations: i18n.number(d.inventory.integrations),
        installations: i18n.number(d.inventory.installations),
        tools: d.tools.filter((x) => x.detected).length,
      })}
      {#if lastCheck}{t('dashboard.last_check', { when: i18n.relative(lastCheck) })}{/if}
    </p>
    {#if attention.length}
      <ul class="attention">
        {#each attention as a (a.id)}
          <li>
            <a href={a.href} class="att tone-{a.tone}">
              <a.icon size={18} aria-hidden="true" />
              <span>{a.text}</span>
              <ChevronRight size={16} aria-hidden="true" class="chev" />
            </a>
          </li>
        {/each}
      </ul>
    {/if}
  </section>

  {#if d.inventory.installations === 0}
    <EmptyState title={t('dashboard.empty_title')} body={t('dashboard.empty_body')}>
      {#snippet actions()}
        <Button
          variant="primary"
          onclick={() => api.post('/inventory/scan', {}).then(() => toasts.info(t('inventory.scan_started')))}
        >
          {t('inventory.scan')}
        </Button>
        <Button href="/tools">{t('dashboard.see_tools')}</Button>
      {/snippet}
    </EmptyState>
  {/if}

  <div class="grid">
    <div class="col-main">
      <Panel title={t('dashboard.tools_title')} id="dash-tools" flush>
        {#snippet actions()}
          <Button size="sm" icon={RefreshCw} loading={checking} onclick={checkNow}>{t('dashboard.check_now')}</Button>
        {/snippet}
        <div class="table-wrap">
          <table class="dtable stack-mobile">
            <thead>
              <tr>
                <th scope="col">{t('common.tool')}</th>
                <th scope="col">{t('tools.version')}</th>
                <th scope="col" class="num-cell">{t('common.skills')}</th>
                <th scope="col" class="num-cell">{t('common.plugins')}</th>
                <th scope="col" class="num-cell">{t('dashboard.local')}</th>
                <th scope="col" class="num-cell">{t('nav.updates')}</th>
                <th scope="col" class="num-cell">{t('dashboard.problems')}</th>
              </tr>
            </thead>
            <tbody>
              {#each d.tools as tool (tool.id)}
                <tr>
                  <td data-label="">
                    <a href="/inventory?tool={tool.id}" class="primary-link">
                      <ToolChip tool={tool.id} muted={!tool.detected} />
                    </a>
                  </td>
                  <td data-label={t('tools.version')}>
                    {#if !tool.detected}
                      <span class="muted small">{t('tools.not_detected')}</span>
                    {:else}
                      <span class="ver">
                        <VersionText version={tool.installed_version} />
                        {#if tool.update_available}
                          <a href="/tools" class="tool-update">
                            {t('dashboard.tool_update_to', { version: tool.latest_version ?? '' })}
                          </a>
                        {/if}
                      </span>
                    {/if}
                  </td>
                  <td class="num-cell" data-label={t('common.skills')}>{i18n.number(tool.counts.skills)}</td>
                  <td class="num-cell" data-label={t('common.plugins')}>{i18n.number(tool.counts.plugins)}</td>
                  <td class="num-cell" data-label={t('dashboard.local')}>{i18n.number(tool.counts.local)}</td>
                  <td class="num-cell" data-label={t('nav.updates')}>
                    {#if tool.counts.updates}<a href="/updates?tool={tool.id}" class="warn-num">
                        {i18n.number(tool.counts.updates)}
                      </a>{:else}<span class="muted">0</span>{/if}
                  </td>
                  <td class="num-cell" data-label={t('dashboard.problems')}>
                    {#if tool.counts.problems}<a href="/inventory?tool={tool.id}&flag=problems" class="danger-num">
                        {i18n.number(tool.counts.problems)}
                      </a>{:else}<span class="muted">0</span>{/if}
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      </Panel>

      <Panel title={t('dashboard.notifications_title')} id="dash-notes" flush>
        {#snippet actions()}<Button size="sm" variant="ghost" href="/notifications">
            {t('dashboard.see_all')}
          </Button>{/snippet}
        {#if d.recent_notifications.length === 0}
          <EmptyState compact title={t('dashboard.no_unread')} />
        {:else}
          <ul class="list">
            {#each d.recent_notifications as n (n.id)}<li><NotificationRow notification={n} compact /></li>{/each}
          </ul>
        {/if}
      </Panel>
    </div>

    <div class="col-side">
      <Panel title={t('dashboard.monitoring_title')} id="dash-mon">
        <div class="worker w-{worker}">
          <Activity size={18} aria-hidden="true" />
          <div>
            <p class="w-title">{t(`dashboard.worker.${worker}`)}</p>
            <p class="w-sub">{t(`dashboard.worker.${worker}_hint`)}</p>
          </div>
        </div>
        <dl class="jobs">
          {#each d.jobs as job (job.id)}
            <div class="job">
              <dt>{t(`jobs.names.${job.id}`)}</dt>
              <dd>
                {#if job.running}
                  <span class="running">{t('jobs.running')}</span>
                {:else if job.last_status === 'failed'}
                  <span class="failed" title={job.last_error ?? undefined}>{t('jobs.failed')}</span>
                {:else if job.last_finished_at}
                  <DateValue iso={job.last_finished_at} />
                {:else}
                  <span class="muted">{t('jobs.never')}</span>
                {/if}
                {#if job.enabled && job.next_run_at && !job.running}
                  <span class="next">{t('jobs.next', { when: i18n.relative(job.next_run_at) })}</span>
                {:else if !job.enabled}
                  <span class="next">{t('jobs.disabled')}</span>
                {/if}
              </dd>
            </div>
          {/each}
        </dl>
        {#if scanJob?.last_error}<p class="small danger">{scanJob.last_error}</p>{/if}
      </Panel>

      {#if d.push_subscriptions === 0}
        <Callout tone="info" title={t('dashboard.push_title')}>
          <p>{t('dashboard.push_body')}</p>
          <p>
            <a href="/settings#notifications"><BellPlus size={14} aria-hidden="true" /> {t('dashboard.push_action')}</a>
          </p>
        </Callout>
      {/if}

      <Panel title={t('dashboard.inventory_title')} id="dash-inv">
        <dl class="facts">
          <div>
            <dt>{t('common.skills')}</dt>
            <dd class="num"><a href="/inventory?kind=skill">{i18n.number(d.inventory.skills)}</a></dd>
          </div>
          <div>
            <dt>{t('common.plugins')}</dt>
            <dd class="num"><a href="/inventory?kind=plugin">{i18n.number(d.inventory.plugins)}</a></dd>
          </div>
          <div>
            <dt>{t('scope.global')}</dt>
            <dd class="num">{i18n.number(d.inventory.global)}</dd>
          </div>
          <div>
            <dt>{t('scope.local')}</dt>
            <dd class="num">{i18n.number(d.inventory.local)}</dd>
          </div>
          <div>
            <dt>{t('nav.projects')}</dt>
            <dd class="num"><a href="/projects">{i18n.number(d.projects)}</a></dd>
          </div>
          <div>
            <dt>{t('dashboard.duplicates')}</dt>
            <dd class="num"><a href="/inventory?flag=duplicates">{i18n.number(d.inventory.duplicates)}</a></dd>
          </div>
          <div>
            <dt>{t('dashboard.unknown_source')}</dt>
            <dd class="num"><a href="/inventory?flag=unknown_source">{i18n.number(d.inventory.unknown_source)}</a></dd>
          </div>
          <div>
            <dt>{t('dashboard.managed')}</dt>
            <dd class="num"><a href="/inventory?managed=hub">{i18n.number(d.inventory.managed_by_hub)}</a></dd>
          </div>
        </dl>
      </Panel>

      <Panel title={t('dashboard.recent_ops')} id="dash-ops" flush>
        {#snippet actions()}<Button size="sm" variant="ghost" href="/history">
            {t('dashboard.see_all')}
          </Button>{/snippet}
        {#if d.recent_operations.length === 0}
          <EmptyState compact title={t('dashboard.no_ops')} />
        {:else}
          <ul class="list">
            {#each d.recent_operations as op (op.id)}<li><OperationRow operation={op} compact /></li>{/each}
          </ul>
        {/if}
      </Panel>
    </div>
  </div>
{/if}

<style>
  .statement {
    margin-bottom: var(--s-8);
    max-width: 880px;
  }
  .statement h1 {
    font-size: var(--text-4xl);
    font-weight: var(--weight-bold);
    letter-spacing: -0.025em;
    line-height: 1.08;
  }
  .lede {
    margin-top: var(--s-3);
    color: var(--c-muted);
    font-size: var(--text-lg);
    max-width: 64ch;
  }
  .attention {
    list-style: none;
    margin: var(--s-5) 0 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: var(--s-2);
  }
  .att {
    display: inline-flex;
    align-items: center;
    gap: var(--s-2);
    padding: 9px 12px 9px 14px;
    border-radius: var(--radius-md);
    border: 1px solid var(--c-line);
    background: var(--c-surface);
    color: var(--c-ink);
    text-decoration: none;
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
    transition: border-color var(--dur-fast) var(--ease-out);
  }
  .att:hover {
    border-color: var(--c-line-strong);
    color: var(--c-ink);
  }
  .att :global(.chev) {
    color: var(--c-muted);
  }
  .tone-warn > :global(svg:first-child) {
    color: var(--c-warn);
  }
  .tone-danger > :global(svg:first-child) {
    color: var(--c-danger);
  }
  .tone-accent > :global(svg:first-child) {
    color: var(--c-accent);
  }

  .grid {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 360px;
    gap: var(--s-6);
    align-items: start;
  }
  .col-main,
  .col-side {
    display: flex;
    flex-direction: column;
    gap: var(--s-6);
    min-width: 0;
  }
  @media (max-width: 1200px) {
    .grid {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  @media (min-width: 1800px) {
    .grid {
      grid-template-columns: minmax(0, 1fr) 420px;
    }
  }
  @media (max-width: 640px) {
    .statement h1 {
      font-size: 1.9rem;
    }
    .lede {
      font-size: var(--text-md);
    }
  }

  .ver {
    display: inline-flex;
    gap: var(--s-2);
    align-items: center;
    flex-wrap: wrap;
  }
  .tool-update {
    font-size: var(--text-xs);
    font-weight: var(--weight-semibold);
    color: var(--c-warn);
  }
  .warn-num {
    color: var(--c-warn);
    font-weight: var(--weight-bold);
  }
  .danger-num {
    color: var(--c-danger);
    font-weight: var(--weight-bold);
  }
  .small {
    font-size: var(--text-xs);
  }
  .danger {
    color: var(--c-danger);
  }
  .list {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .list > li + li {
    border-top: 1px solid var(--c-line);
  }

  .worker {
    display: flex;
    gap: var(--s-3);
    align-items: flex-start;
    padding-bottom: var(--s-4);
    margin-bottom: var(--s-3);
    border-bottom: 1px solid var(--c-line);
  }
  .w-active :global(svg) {
    color: var(--c-ok);
  }
  .w-stalled :global(svg),
  .w-disabled :global(svg) {
    color: var(--c-danger);
  }
  .w-title {
    font-weight: var(--weight-semibold);
  }
  .w-sub {
    font-size: var(--text-xs);
    color: var(--c-muted);
  }
  .jobs {
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: var(--s-3);
  }
  .job {
    display: flex;
    justify-content: space-between;
    gap: var(--s-3);
    font-size: var(--text-sm);
  }
  .job dt {
    color: var(--c-ink-2);
  }
  .job dd {
    margin: 0;
    text-align: right;
    display: flex;
    flex-direction: column;
    align-items: flex-end;
  }
  .next {
    font-size: var(--text-xs);
    color: var(--c-muted);
  }
  .running {
    color: var(--c-accent);
    font-weight: var(--weight-semibold);
  }
  .failed {
    color: var(--c-danger);
    font-weight: var(--weight-semibold);
  }
  .facts {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--s-3) var(--s-5);
    margin: 0;
  }
  .facts div {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: var(--s-2);
    padding-bottom: 6px;
    border-bottom: 1px dashed var(--c-line);
  }
  .facts dt {
    font-size: var(--text-sm);
    color: var(--c-muted);
  }
  .facts dd {
    margin: 0;
    font-weight: var(--weight-bold);
    font-size: var(--text-lg);
  }
  .facts dd a {
    color: var(--c-ink);
    text-decoration: none;
  }
  .facts dd a:hover {
    color: var(--c-accent);
    text-decoration: underline;
  }
  .skel-grid {
    display: grid;
    grid-template-columns: 2fr 1fr;
    gap: var(--s-6);
    margin-top: var(--s-6);
  }
</style>
