<script lang="ts">
  import {
    ArrowUpCircle,
    Trash2,
    RefreshCw,
    MoreHorizontal,
    Power,
    PowerOff,
    Info,
    ExternalLink,
    Undo2,
    ThumbsUp,
    ThumbsDown,
    Eraser,
  } from '@lucide/svelte';
  import { api } from '../lib/api/client';
  import type { Installation, IntegrationDetail, IntegrationDocs, ToolId } from '../lib/api/types';
  import { TOOL_IDS } from '../lib/api/types';
  import PageHeader from '../layouts/PageHeader.svelte';
  import Breadcrumbs from '../lib/ds/Breadcrumbs.svelte';
  import Tabs from '../lib/ds/Tabs.svelte';
  import Button from '../lib/ds/Button.svelte';
  import IconButton from '../lib/ds/IconButton.svelte';
  import Menu, { type MenuItem } from '../lib/ds/Menu.svelte';
  import Badge from '../lib/ds/Badge.svelte';
  import Panel from '../lib/ds/Panel.svelte';
  import Callout from '../lib/ds/Callout.svelte';
  import Skeleton from '../lib/ds/Skeleton.svelte';
  import ErrorState from '../lib/ds/ErrorState.svelte';
  import EmptyState from '../lib/ds/EmptyState.svelte';
  import Modal from '../lib/ds/Modal.svelte';
  import CodeBlock from '../lib/ds/CodeBlock.svelte';
  import Input from '../lib/ds/Input.svelte';
  import ToolChip from '../lib/components/ToolChip.svelte';
  import ScopeTag from '../lib/components/ScopeTag.svelte';
  import StatusTag from '../lib/components/StatusTag.svelte';
  import UpdateTag from '../lib/components/UpdateTag.svelte';
  import VersionText from '../lib/components/VersionText.svelte';
  import DateValue from '../lib/components/DateValue.svelte';
  import PathText from '../lib/components/PathText.svelte';
  import CompatGlyph from '../lib/components/CompatGlyph.svelte';
  import OperationRow from '../lib/components/OperationRow.svelte';
  import Markdown from '../lib/components/Markdown.svelte';
  import UpdateFlow from '../lib/components/UpdateFlow.svelte';
  import ToggleFlow from '../lib/components/ToggleFlow.svelte';
  import RemoveFlow from '../lib/components/RemoveFlow.svelte';
  import RollbackFlow from '../lib/components/RollbackFlow.svelte';
  import { Resource } from '../lib/utils/resource.svelte';
  import { router } from '../lib/state/router.svelte';
  import { live } from '../lib/state/live.svelte';
  import { toasts } from '../lib/state/toasts.svelte';
  import { i18n, t } from '../lib/i18n/index.svelte';
  import { errorMessage } from '../lib/utils/errors';
  import { serverText } from '../lib/utils/server-text';
  import { repoHref, repoLabel, shortSha } from '../lib/utils/format';

  let { id }: { id: string } = $props();

  const res = new Resource((s) => api.get<IntegrationDetail>(`/integrations/${id}`, undefined, s));
  $effect(() => {
    void live.inventory;
    void live.operations;
    res.reload();
  });
  const g = $derived(res.data);

  const tab = $derived(router.query.get('tab') ?? 'overview');
  function setTab(next: string) {
    router.setQuery({ tab: next === 'overview' ? null : next });
  }

  // Documentation is loaded on demand.
  const docs = new Resource((s) => api.get<IntegrationDocs>(`/integrations/${id}/docs`, undefined, s));
  let docsRequested = false;
  $effect(() => {
    if (tab === 'docs' && !docsRequested) {
      docsRequested = true;
      docs.reload();
    }
  });
  let docTool = $state<string>('general');

  // Flows
  let flowIds = $state<string[]>([]);
  let updateOpen = $state(false);
  let toggleOpen = $state(false);
  let toggleEnable = $state(true);
  let removeOpen = $state(false);
  let rollbackOp = $state<string | null>(null);
  let rollbackOpen = $state(false);
  let detailInst = $state<Installation | null>(null);
  let detailOpen = $state(false);

  const updatableIds = $derived(
    (g?.installations ?? []).filter((i) => i.update.status === 'available').map((i) => i.id),
  );
  const removableIds = $derived((g?.installations ?? []).filter((i) => !i.read_only).map((i) => i.id));

  function update(ids: string[]) {
    flowIds = ids;
    updateOpen = true;
  }
  function toggle(inst: Installation) {
    flowIds = [inst.id];
    toggleEnable = inst.status !== 'active';
    toggleOpen = true;
  }
  function remove(ids: string[]) {
    flowIds = ids;
    removeOpen = true;
  }

  let checking = $state(false);
  async function checkUpdates() {
    if (!g) return;
    checking = true;
    try {
      await api.post('/updates/check', { installation_ids: g.installations.map((i) => i.id) });
      toasts.info(t('integration.check_started'));
      setTimeout(() => res.reload(), 4000);
    } catch (e) {
      toasts.error(t('integration.check_failed'), errorMessage(e));
    } finally {
      checking = false;
    }
  }

  function menuFor(inst: Installation): MenuItem[] {
    const cap = inst.capabilities;
    const items: MenuItem[] = [
      {
        id: 'details',
        label: t('integration.details'),
        icon: Info,
        onselect: () => ((detailInst = inst), (detailOpen = true)),
      },
    ];
    if (inst.update.status === 'available' || inst.update.status === 'pinned_newer')
      items.push({
        id: 'update',
        label: t('integration.update_this'),
        icon: ArrowUpCircle,
        onselect: () => update([inst.id]),
      });
    if (cap) {
      const enable = cap.toggle_to === 'enable';
      items.push({
        id: 'toggle',
        label: enable ? t('toggle.enable') : t('toggle.disable'),
        icon: enable ? Power : PowerOff,
        disabled: cap.toggle.mechanism === 'unsupported',
        hint:
          cap.toggle.mechanism === 'unsupported'
            ? serverText(cap.toggle.reason)
            : cap.toggle.mechanism === 'command'
              ? t('integration.via_command')
              : undefined,
        onselect: () => toggle(inst),
      });
      items.push({
        id: 'remove',
        label: t('integration.remove_this'),
        icon: Trash2,
        tone: 'danger',
        disabled: inst.read_only || cap.remove.mechanism === 'unsupported',
        hint: inst.read_only
          ? t('integration.read_only')
          : cap.remove.mechanism === 'unsupported'
            ? serverText(cap.remove.reason)
            : cap.remove.mechanism === 'command'
              ? t('integration.via_command')
              : undefined,
        onselect: () => remove([inst.id]),
      });
    }
    return items;
  }

  // User compatibility tests
  let notes = $state<Record<string, string>>(Object.fromEntries(TOOL_IDS.map((x) => [x, ''])));
  let savingCompat = $state<string | null>(null);
  async function recordTest(tool: ToolId, works: boolean | null) {
    savingCompat = tool;
    try {
      await api.put(`/integrations/${id}/compatibility/${tool}`, { works, note: notes[tool] ?? '' });
      toasts.success(works === null ? t('compat.test_cleared') : t('compat.test_saved'));
      res.reload();
    } catch (e) {
      toasts.error(t('compat.test_failed'), errorMessage(e));
    } finally {
      savingCompat = null;
    }
  }

  const repo = $derived(g?.source_url ?? g?.installations.find((i) => i.source.url)?.source.url ?? null);
  const earliest = $derived.by(() => {
    if (!g) return null;
    const dated = g.installations.filter((i) => i.installed_at && i.installed_at_confidence !== 'unknown');
    dated.sort((a, b) => (a.installed_at! < b.installed_at! ? -1 : 1));
    return dated[0] ?? null;
  });
</script>

{#if res.error && !g}
  <ErrorState error={res.error} onretry={() => res.reload()} />
{:else if !g}
  <div class="stack" aria-busy="true">
    <Skeleton width="30%" /><Skeleton height="34px" width="50%" /><Skeleton lines={6} />
  </div>
{:else}
  <PageHeader title={g.display_name ?? g.name} description={g.description ?? undefined}>
    {#snippet above()}
      <Breadcrumbs items={[{ label: t('nav.inventory'), href: '/inventory' }, { label: g.display_name ?? g.name }]} />
    {/snippet}
    {#snippet meta()}
      <div class="meta">
        <Badge tone="outline">{t(`kinds.${g.kind}`)}</Badge>
        {#each g.tools as tool (tool)}<ToolChip {tool} />{/each}
        {#if g.flags.update_available}<Badge tone="warn" icon={ArrowUpCircle}>
            {t('inventory.n_updates', { count: g.stats.updates })}
          </Badge>{/if}
        {#if g.flags.problem}<Badge tone="danger">{t('flags.problem')}</Badge>{/if}
      </div>
    {/snippet}
    {#snippet actions()}
      <Button icon={RefreshCw} loading={checking} onclick={checkUpdates} disabled={!repo}>
        {t('integration.check')}
      </Button>
      {#if updatableIds.length}<Button variant="primary" icon={ArrowUpCircle} onclick={() => update(updatableIds)}>
          {t('integration.update_all', { count: updatableIds.length })}
        </Button>{/if}
      {#if removableIds.length}<Button variant="danger-ghost" icon={Trash2} onclick={() => remove(removableIds)}>
          {t('integration.remove_all')}
        </Button>{/if}
    {/snippet}
  </PageHeader>

  <Tabs
    label={t('integration.sections')}
    idPrefix="it"
    active={tab}
    onchange={setTab}
    items={[
      { id: 'overview', label: t('integration.tab.overview') },
      { id: 'installations', label: t('integration.tab.installations'), count: g.installations.length },
      { id: 'compatibility', label: t('integration.tab.compatibility') },
      { id: 'docs', label: t('integration.tab.docs') },
      { id: 'history', label: t('integration.tab.history'), count: g.operations.length || null },
    ]}
  />

  <div class="tabpanel" role="tabpanel" id="it-panel-{tab}" aria-labelledby="it-{tab}">
    {#if tab === 'overview'}
      <div class="two">
        <Panel title={t('integration.origin')} id="ov-origin">
          <dl class="facts">
            <dt>{t('integration.repository')}</dt>
            <dd>
              {#if repo}
                {#if repoHref(repo)}<a href={repoHref(repo)} target="_blank" rel="noopener noreferrer" class="ext">
                    {repoLabel(repo)}<ExternalLink size={13} aria-hidden="true" />
                  </a>
                {:else}<code>{repoLabel(repo)}</code>{/if}
              {:else}<span class="muted">{t('integration.no_repository')}</span>{/if}
            </dd>
            <dt>{t('integration.license')}</dt>
            <dd>{g.license ?? t('common.unknown')}</dd>
            <dt>{t('integration.installed')}</dt>
            <dd>
              {#if earliest}<DateValue
                  iso={earliest.installed_at}
                  confidence={earliest.installed_at_confidence}
                  source={earliest.installed_at_source}
                  mode="absolute"
                />
                <span class="conf">{t(`dates.confidence.${earliest.installed_at_confidence ?? 'unknown'}`)}</span>
              {:else}<span class="muted">{t('dates.unknown')}</span>{/if}
            </dd>
            <dt>{t('integration.first_seen')}</dt>
            <dd><DateValue iso={g.first_seen_at} mode="absolute" /></dd>
            <dt>{t('integration.last_modified')}</dt>
            <dd>
              <DateValue iso={g.last_modified_at} mode="absolute" /> <span class="conf">{t('dates.from_files')}</span>
            </dd>
          </dl>
        </Panel>
        <Panel title={t('integration.findings')} id="ov-find">
          <ul class="findings">
            {#if g.flags.duplicate}<li>{t('integration.finding.duplicate', { count: g.stats.tools })}</li>{/if}
            {#if g.flags.version_conflict}<li class="warn">{t('integration.finding.version_conflict')}</li>{/if}
            {#if g.flags.modified}<li class="warn">{t('integration.finding.modified')}</li>{/if}
            {#if g.flags.problem}<li class="danger">{t('integration.finding.problem')}</li>{/if}
            {#if g.flags.unknown_source}<li>{t('integration.finding.unknown_source')}</li>{/if}
            {#if g.stats.globals && g.stats.locals}<li>{t('integration.finding.global_and_local')}</li>{/if}
            {#if g.stats.managed}<li>{t('integration.finding.managed', { count: g.stats.managed })}</li>{/if}
            {#if !g.flags.duplicate && !g.flags.version_conflict && !g.flags.modified && !g.flags.problem && !g.flags.unknown_source}<li>
                {t('integration.finding.none')}
              </li>{/if}
          </ul>
        </Panel>
      </div>
      <Panel title={t('integration.where')} id="ov-where" flush>
        {@render installTable(true)}
      </Panel>
    {:else if tab === 'installations'}
      <Panel flush>
        {@render installTable(false)}
      </Panel>
    {:else if tab === 'compatibility'}
      <p class="intro">{t('compat.intro')}</p>
      <div class="compat-grid">
        {#each TOOL_IDS as tool (tool)}
          {@const c = g.compatibility.find((x) => x.tool === tool)}
          <section class="compat" aria-labelledby="cmp-{tool}">
            <header class="compat-head">
              <h2 id="cmp-{tool}"><ToolChip {tool} /></h2>
              {#if c}<CompatGlyph status={c.status} showLabel size={16} />{/if}
              {#if g.tools.includes(tool)}<Badge tone="accent">{t('inventory.installed_here')}</Badge>{/if}
            </header>
            {#if c}
              <p class="summary">{serverText(c.details.summary)}</p>
              {#if c.details.works.length}<div class="clist ok">
                  <p class="cl-title">{t('compat.works')}</p>
                  <ul>
                    {#each c.details.works as w, i (i)}<li>{serverText(w)}</li>{/each}
                  </ul>
                </div>{/if}
              {#if c.details.not_working.length}<div class="clist bad">
                  <p class="cl-title">{t('compat.not_working')}</p>
                  <ul>
                    {#each c.details.not_working as w, i (i)}<li>{serverText(w)}</li>{/each}
                  </ul>
                </div>{/if}
              {#if c.details.adaptations.length}<div class="clist">
                  <p class="cl-title">{t('compat.adaptations')}</p>
                  <ul>
                    {#each c.details.adaptations as w, i (i)}<li>{serverText(w)}</li>{/each}
                  </ul>
                </div>{/if}
              {#if c.details.unavailable.length}<div class="clist">
                  <p class="cl-title">{t('compat.unavailable')}</p>
                  <ul>
                    {#each c.details.unavailable as w, i (i)}<li>{serverText(w)}</li>{/each}
                  </ul>
                </div>{/if}
              <details class="evidence">
                <summary>{t('compat.evidence', { count: c.evidence.length })}</summary>
                <ul>
                  {#each c.evidence as ev, i (i)}
                    <li>
                      <span class="ev-kind">{t(`compat.evidence_kind.${ev.kind}`)}</span>
                      <span>{serverText(ev.detail)}</span>
                      {#if ev.source}
                        {#if repoHref(ev.source)}<a
                            href={ev.source}
                            target="_blank"
                            rel="noopener noreferrer"
                            class="ev-src"
                          >
                            {ev.source}
                          </a>{:else}<span class="ev-src">{ev.source}</span>{/if}
                      {/if}
                    </li>
                  {/each}
                </ul>
                {#if c.evaluated_at}<p class="muted small">
                    {t('compat.evaluated', { when: i18n.dateTime(c.evaluated_at) })} · {t(
                      `compat.origin.${c.origin ?? 'auto'}`,
                    )}
                  </p>{/if}
              </details>
              <div class="test">
                <p class="cl-title">{t('compat.your_test')}</p>
                <div class="test-row">
                  <Input
                    size="sm"
                    placeholder={t('compat.note_placeholder')}
                    bind:value={notes[tool]}
                    aria-label={t('compat.note_label', { tool: t(`tools.${tool}`) })}
                  />
                  <Button
                    size="sm"
                    icon={ThumbsUp}
                    loading={savingCompat === tool}
                    onclick={() => recordTest(tool, true)}
                  >
                    {t('compat.works_btn')}
                  </Button>
                  <Button
                    size="sm"
                    icon={ThumbsDown}
                    loading={savingCompat === tool}
                    onclick={() => recordTest(tool, false)}
                  >
                    {t('compat.fails_btn')}
                  </Button>
                  {#if c.origin === 'user'}<IconButton
                      size="sm"
                      icon={Eraser}
                      label={t('compat.clear_test')}
                      onclick={() => recordTest(tool, null)}
                    />{/if}
                </div>
              </div>
            {:else}
              <p class="muted">{t('compat.not_evaluated')}</p>
            {/if}
          </section>
        {/each}
      </div>
    {:else if tab === 'docs'}
      {#if docs.error}
        <ErrorState error={docs.error} onretry={() => docs.reload()} />
      {:else if !docs.data}
        <Skeleton lines={8} />
      {:else}
        {@const d = docs.data}
        <div class="docs">
          <Tabs
            size="sm"
            label={t('docs.per_tool')}
            idPrefix="doc"
            bind:active={docTool}
            items={[
              { id: 'general', label: t('docs.general') },
              ...TOOL_IDS.map((tool) => ({
                id: tool,
                label: t(`tools.${tool}`),
                marker: d.tools.find((x) => x.tool === tool)?.installed ? '●' : undefined,
              })),
            ]}
          />
          <div class="doc-body" role="tabpanel" id="doc-panel-{docTool}" aria-labelledby="doc-{docTool}">
            {#if docTool === 'general'}
              {#if d.sources.length === 0}
                <EmptyState compact title={t('docs.none')} body={t('docs.none_body')} />
              {:else}
                {#if d.components.commands.length || d.components.skills.length || d.components.agents.length || d.components.hooks || d.components.mcp}
                  <dl class="facts comp">
                    {#if d.components.commands.length}<dt>{t('docs.commands')}</dt>
                      <dd>
                        {#each d.components.commands as c (c)}<code>{c}</code>
                        {/each}
                      </dd>{/if}
                    {#if d.components.skills.length}<dt>{t('docs.skills')}</dt>
                      <dd>{d.components.skills.join(', ')}</dd>{/if}
                    {#if d.components.agents.length}<dt>{t('docs.agents')}</dt>
                      <dd>{d.components.agents.join(', ')}</dd>{/if}
                    {#if d.components.hooks}<dt>{t('docs.hooks')}</dt>
                      <dd>{t('common.yes')}</dd>{/if}
                    {#if d.components.mcp}<dt>{t('docs.mcp')}</dt>
                      <dd>{t('common.yes')}</dd>{/if}
                  </dl>
                {/if}
                {#each d.sources as src, i (src.path)}
                  <details class="src" open={i === 0}>
                    <summary><span class="src-file">{src.file}</span> <PathText path={src.path} /></summary>
                    <div class="src-body">
                      <Markdown source={src.content} />
                      {#if src.truncated}<p class="muted small">{t('docs.truncated')}</p>{/if}
                    </div>
                  </details>
                {/each}
              {/if}
            {:else}
              {@const td = d.tools.find((x) => x.tool === docTool)}
              {@const sections = d.tool_sections.find((x) => x.tool === docTool)?.sections ?? []}
              {#if td}
                <div class="tool-doc">
                  <div class="td-status">
                    {#if td.compatibility}<CompatGlyph status={td.compatibility.status} showLabel />{/if}
                    {#if td.installed}
                      <span>{t('docs.installed_in', { count: td.installations.length })}</span>
                    {:else}
                      <span class="muted">{t('docs.not_installed')}</span>
                    {/if}
                  </div>
                  {#if td.compatibility?.details.summary}<p>{serverText(td.compatibility.details.summary)}</p>{/if}

                  {#if td.usage}
                    <h3>{t('docs.how_to_use')}</h3>
                    {#if td.invocation.length}
                      <p class="small muted">{t('docs.invocation')}</p>
                      <div class="inv">
                        {#each td.invocation as inv (inv)}<CodeBlock code={inv} />{/each}
                      </div>
                    {/if}
                    <dl class="facts">
                      <dt>{t('docs.automatic')}</dt>
                      <dd>{serverText(td.usage.automatic)}</dd>
                      <dt>{t('docs.after_install')}</dt>
                      <dd>{serverText(td.usage.restart)}</dd>
                    </dl>
                  {/if}

                  {#if td.compatibility && (td.compatibility.details.not_working.length || td.compatibility.details.unavailable.length || td.compatibility.details.adaptations.length)}
                    <h3>{t('docs.limitations')}</h3>
                    <ul>
                      {#each [...td.compatibility.details.not_working, ...td.compatibility.details.unavailable, ...td.compatibility.details.adaptations] as l, i (i)}<li>
                          {serverText(l)}
                        </li>{/each}
                    </ul>
                  {/if}

                  <h3>{t('docs.operations')}</h3>
                  <ul class="caps">
                    {#each td.capabilities.filter((c) => c.kind === g.kind) as cap, i (i)}
                      <li>
                        <span class="cap-op">{t(`docs.op.${cap.operation}`)}</span>
                        <Badge
                          tone={cap.mechanism === 'hub' ? 'ok' : cap.mechanism === 'command' ? 'accent' : 'neutral'}
                        >
                          {t(`mechanism.${cap.mechanism}`)}
                        </Badge>
                      </li>
                    {/each}
                  </ul>

                  {#if sections.length || td.package_sections.length}
                    <h3>{t('docs.from_repository')}</h3>
                    {#each [...sections, ...td.package_sections] as s, i (i)}
                      <section class="sec">
                        <p class="sec-src">{s.file}</p>
                        <Markdown
                          source={`${'#'.repeat(Math.min(s.level || 2, 6))} ${s.heading}\n\n${s.content}`}
                          shift={1}
                        />
                      </section>
                    {/each}
                  {:else}
                    <p class="muted small">{t('docs.no_tool_sections')}</p>
                  {/if}

                  {#if td.usage?.sources.length}
                    <p class="small muted sources">
                      {t('docs.official_sources')}
                      {#each td.usage.sources as s (s)}<a href={s} target="_blank" rel="noopener noreferrer">
                          {s}
                        </a>{/each}
                    </p>
                  {/if}
                </div>
              {/if}
            {/if}
          </div>
        </div>
      {/if}
    {:else if tab === 'history'}
      <Panel flush>
        {#if g.operations.length === 0}
          <EmptyState compact title={t('integration.no_history')} body={t('integration.no_history_body')} />
        {:else}
          <ul class="list">
            {#each g.operations as op (op.id)}
              <li>
                <OperationRow operation={op}>
                  {#snippet actions()}
                    {#if op.backup_id && op.backup_restorable && !op.backup_restored_at && op.status !== 'running'}
                      <Button
                        size="sm"
                        variant="ghost"
                        icon={Undo2}
                        onclick={() => ((rollbackOp = op.id), (rollbackOpen = true))}
                      >
                        {t('history.rollback')}
                      </Button>
                    {/if}
                  {/snippet}
                </OperationRow>
              </li>
            {/each}
          </ul>
        {/if}
      </Panel>
    {/if}
  </div>

  {#snippet installTable(brief: boolean)}
    <div class="table-wrap">
      <table class="dtable stack-mobile">
        <thead>
          <tr>
            <th scope="col">{t('common.tool')}</th>
            <th scope="col">{t('common.scope')}</th>
            <th scope="col">{t('common.version')}</th>
            <th scope="col">{t('common.status')}</th>
            <th scope="col">{t('common.update')}</th>
            {#if !brief}<th scope="col">{t('inventory.installed_at')}</th>{/if}
            <th scope="col" class="col-actions"><span class="sr-only">{t('common.actions')}</span></th>
          </tr>
        </thead>
        <tbody>
          {#each g!.installations as inst (inst.id)}
            <tr>
              <td data-label="">
                <ToolChip tool={inst.tool} />
                <span class="sub"><PathText path={inst.path} truncate /></span>
              </td>
              <td data-label={t('common.scope')}>
                <ScopeTag scope={inst.scope} project={inst.project_name} projectId={inst.project_id} />
              </td>
              <td data-label={t('common.version')}>
                <VersionText version={inst.version} commit={inst.source.commit} />
                {#if inst.pinned}<span class="pinned" title={t('integration.pinned_hint')}>
                    {t('integration.pinned')}
                  </span>{/if}
              </td>
              <td data-label={t('common.status')}>
                <StatusTag status={inst.status} detail={inst.status_detail} />
                {#if inst.locally_modified}<span class="mod">{t('inventory.locally_modified')}</span>{/if}
              </td>
              <td data-label={t('common.update')}><UpdateTag update={inst.update} /></td>
              {#if !brief}
                <td data-label={t('inventory.installed_at')} class="small">
                  <DateValue
                    iso={inst.installed_at}
                    confidence={inst.installed_at_confidence}
                    source={inst.installed_at_source}
                    mode="date"
                  />
                </td>
              {/if}
              <td class="col-actions" data-label="">
                <Menu items={menuFor(inst)} label={t('integration.actions_for', { tool: t(`tools.${inst.tool}`) })}>
                  {#snippet trigger({ props })}
                    <IconButton
                      icon={MoreHorizontal}
                      label={t('integration.actions_for', { tool: t(`tools.${inst.tool}`) })}
                      tooltip={false}
                      {...props}
                    />
                  {/snippet}
                </Menu>
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/snippet}

  {#if updateOpen}<UpdateFlow bind:open={updateOpen} installationIds={flowIds} ondone={() => res.reload()} />{/if}
  {#if toggleOpen}<ToggleFlow
      bind:open={toggleOpen}
      installationIds={flowIds}
      enable={toggleEnable}
      ondone={() => res.reload()}
    />{/if}
  {#if removeOpen}<RemoveFlow bind:open={removeOpen} installationIds={flowIds} ondone={() => res.reload()} />{/if}
  {#if rollbackOpen && rollbackOp}<RollbackFlow
      bind:open={rollbackOpen}
      operationId={rollbackOp}
      ondone={() => res.reload()}
    />{/if}

  <Modal
    bind:open={detailOpen}
    variant="drawer"
    size="lg"
    title={detailInst ? `${detailInst.name} — ${t(`tools.${detailInst.tool}`)}` : ''}
  >
    {#if detailInst}
      {@const i = detailInst}
      <dl class="facts wide">
        <dt>{t('common.path')}</dt>
        <dd><PathText path={i.path} /></dd>
        <dt>{t('common.scope')}</dt>
        <dd><ScopeTag scope={i.scope} project={i.project_name} /></dd>
        <dt>{t('integration.format')}</dt>
        <dd>{t(`formats.${i.format}`)}</dd>
        <dt>{t('integration.origin_kind')}</dt>
        <dd>{t(`origins.${i.origin}`)}</dd>
        <dt>{t('common.version')}</dt>
        <dd>
          <VersionText version={i.version} />{#if i.version_source}<span class="small muted">
              — {i.version_source}
            </span>{/if}
        </dd>
        <dt>{t('integration.repository')}</dt>
        <dd>
          {#if i.source.url}<code class="break">{i.source.url}</code>{:else}<span class="muted">
              {t('integration.no_repository')}
            </span>{/if}
        </dd>
        {#if i.source.ref}<dt>{t('integration.ref')}</dt>
          <dd><code>{i.source.ref}</code> ({t(`refkinds.${i.source.ref_kind ?? 'default'}`)})</dd>{/if}
        {#if i.source.commit}<dt>{t('integration.commit')}</dt>
          <dd><code title={i.source.commit}>{shortSha(i.source.commit, 12)}</code></dd>{/if}
        {#if i.source.subpath}<dt>{t('integration.subpath')}</dt>
          <dd><code>{i.source.subpath}</code></dd>{/if}
        {#if i.source.evidence}<dt>{t('integration.source_evidence')}</dt>
          <dd class="small">{i.source.evidence}</dd>{/if}
        <dt>{t('integration.installed')}</dt>
        <dd>
          <DateValue iso={i.installed_at} confidence={i.installed_at_confidence} mode="absolute" />
          <span class="conf">{t(`dates.confidence.${i.installed_at_confidence ?? 'unknown'}`)}</span>
          {#if i.installed_at_source}<span class="small muted block">{i.installed_at_source}</span>{/if}
        </dd>
        <dt>{t('integration.first_seen')}</dt>
        <dd><DateValue iso={i.first_seen_at} mode="absolute" /></dd>
        <dt>{t('integration.last_modified')}</dt>
        <dd><DateValue iso={i.last_modified_at} mode="absolute" /></dd>
        <dt>{t('integration.last_check')}</dt>
        <dd><DateValue iso={i.update.checked_at} mode="absolute" /></dd>
        {#if i.update.error}<dt>{t('integration.check_note')}</dt>
          <dd class="small">{serverText(i.update.error)}</dd>{/if}
        <dt>{t('integration.managed_by')}</dt>
        <dd>{i.managed_by_hub ? t('integration.managed_yes') : t('integration.managed_no')}</dd>
        {#if i.status_detail}<dt>{t('common.status')}</dt>
          <dd>{serverText(i.status_detail)}</dd>{/if}
      </dl>
      {#if i.update.summary && i.update.status === 'available'}
        <h3 class="sub-h">{t('integration.whats_new')}</h3>
        {#if i.update.summary.commits?.length}
          <ul class="commits">
            {#each i.update.summary.commits.slice(0, 15) as c (c.sha)}<li>
                <code>{shortSha(c.sha)}</code>
                {c.subject}
              </li>{/each}
          </ul>
        {/if}
        {#if i.update.summary.changelog?.excerpt}
          <details class="src">
            <summary>{t('integration.changelog')}</summary>
            <div class="src-body"><Markdown source={i.update.summary.changelog.excerpt} /></div>
          </details>
        {/if}
        {#if i.update.summary.note}<Callout tone="info">{serverText(i.update.summary.note)}</Callout>{/if}
      {/if}
    {/if}
  </Modal>
{/if}

<style>
  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--s-2) var(--s-3);
    margin-top: 4px;
  }
  .tabpanel {
    padding-top: var(--s-5);
    display: flex;
    flex-direction: column;
    gap: var(--s-5);
  }
  .two {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--s-5);
  }
  @media (max-width: 900px) {
    .two {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  .facts {
    display: grid;
    grid-template-columns: minmax(120px, max-content) minmax(0, 1fr);
    gap: var(--s-2) var(--s-5);
    margin: 0;
    font-size: var(--text-sm);
  }
  .facts dt {
    color: var(--c-muted);
  }
  .facts dd {
    margin: 0;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .facts.wide {
    grid-template-columns: minmax(140px, max-content) minmax(0, 1fr);
  }
  @media (max-width: 560px) {
    .facts,
    .facts.wide {
      grid-template-columns: minmax(0, 1fr);
      gap: 2px;
    }
    .facts dd {
      margin-bottom: var(--s-2);
    }
  }
  .conf {
    font-size: var(--text-xs);
    color: var(--c-muted);
    margin-left: 6px;
  }
  .block {
    display: block;
  }
  .ext {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .findings {
    margin: 0;
    padding-left: 1.1em;
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: var(--text-sm);
  }
  .findings .warn::marker {
    color: var(--c-warn);
  }
  .findings .danger::marker {
    color: var(--c-danger);
  }
  .pinned,
  .mod {
    display: block;
    font-size: var(--text-xs);
    color: var(--c-warn);
  }
  .small {
    font-size: var(--text-xs);
  }
  .intro {
    color: var(--c-muted);
    max-width: 78ch;
    font-size: var(--text-sm);
  }
  .compat-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--s-4);
  }
  @media (max-width: 1000px) {
    .compat-grid {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  .compat {
    display: flex;
    flex-direction: column;
    gap: var(--s-3);
    padding: var(--s-5);
    background: var(--c-surface);
    border: 1px solid var(--c-line);
    border-radius: var(--radius-md);
    min-width: 0;
  }
  .compat-head {
    display: flex;
    align-items: center;
    gap: var(--s-3);
    flex-wrap: wrap;
  }
  .compat-head h2 {
    font-size: var(--text-md);
    margin-right: auto;
  }
  .summary {
    font-size: var(--text-sm);
  }
  .cl-title {
    font-size: var(--text-xs);
    font-weight: var(--weight-semibold);
    color: var(--c-muted);
    margin-bottom: 2px;
  }
  .clist ul {
    margin: 0;
    padding-left: 1.1em;
    font-size: var(--text-sm);
  }
  .clist.ok li::marker {
    color: var(--c-ok);
  }
  .clist.bad li::marker {
    color: var(--c-danger);
  }
  .evidence summary {
    cursor: pointer;
    font-size: var(--text-xs);
    color: var(--c-ink-2);
  }
  .evidence ul {
    margin: 6px 0;
    padding-left: 1.1em;
    font-size: var(--text-xs);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .ev-kind {
    font-weight: var(--weight-semibold);
    margin-right: 4px;
  }
  .ev-src {
    display: block;
    color: var(--c-muted);
    overflow-wrap: anywhere;
  }
  .test {
    padding-top: var(--s-3);
    border-top: 1px solid var(--c-line);
  }
  .test-row {
    display: flex;
    gap: var(--s-2);
    flex-wrap: wrap;
    align-items: center;
  }
  .test-row :global(.wrap) {
    flex: 1 1 180px;
  }
  .docs {
    display: flex;
    flex-direction: column;
    gap: var(--s-4);
  }
  .doc-body {
    background: var(--c-surface);
    border: 1px solid var(--c-line);
    border-radius: var(--radius-md);
    padding: var(--s-5);
    display: flex;
    flex-direction: column;
    gap: var(--s-4);
  }
  .tool-doc {
    display: flex;
    flex-direction: column;
    gap: var(--s-3);
    max-width: 82ch;
  }
  .tool-doc h3 {
    margin-top: var(--s-3);
    font-size: var(--text-md);
  }
  .tool-doc ul {
    margin: 0;
    padding-left: 1.1em;
    font-size: var(--text-sm);
  }
  .td-status {
    display: flex;
    gap: var(--s-4);
    align-items: center;
    flex-wrap: wrap;
    font-size: var(--text-sm);
  }
  .inv {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .caps {
    list-style: none;
    padding: 0 !important;
    display: flex;
    flex-wrap: wrap;
    gap: var(--s-2) var(--s-5);
  }
  .caps li {
    display: inline-flex;
    gap: 6px;
    align-items: center;
  }
  .sec {
    padding: var(--s-3) 0;
    border-top: 1px dashed var(--c-line);
  }
  .sec-src {
    font-size: var(--text-xs);
    color: var(--c-muted);
    margin-bottom: 4px;
  }
  .sources {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .sources a {
    display: inline-block;
    min-height: 24px;
    padding-block: 3px;
    overflow-wrap: anywhere;
  }
  .src {
    border: 1px solid var(--c-line);
    border-radius: var(--radius-sm);
  }
  .src summary {
    cursor: pointer;
    padding: var(--s-2) var(--s-3);
    display: flex;
    gap: var(--s-3);
    align-items: center;
    flex-wrap: wrap;
    background: var(--c-raised);
    border-radius: var(--radius-sm);
  }
  .src-file {
    font-weight: var(--weight-semibold);
    font-size: var(--text-sm);
  }
  .src-body {
    padding: var(--s-4);
  }
  .comp {
    padding-bottom: var(--s-3);
    border-bottom: 1px solid var(--c-line);
  }
  .list {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .list > li + li {
    border-top: 1px solid var(--c-line);
  }
  .sub-h {
    margin: var(--s-6) 0 var(--s-2);
    font-size: var(--text-md);
  }
  .commits {
    margin: 0 0 var(--s-3);
    padding-left: 1.1em;
    font-size: var(--text-xs);
  }
</style>
