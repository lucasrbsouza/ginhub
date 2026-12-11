<script lang="ts">
  import {
    RefreshCw,
    ExternalLink,
    CheckCircle2,
    CircleAlert,
    FolderOpen,
    Lock,
    CircleSlash,
    ArrowUpCircle,
  } from '@lucide/svelte';
  import { api } from '../lib/api/client';
  import type { Kind, ToolId, ToolInfo } from '../lib/api/types';
  import PageHeader from '../layouts/PageHeader.svelte';
  import Tabs from '../lib/ds/Tabs.svelte';
  import Button from '../lib/ds/Button.svelte';
  import Badge from '../lib/ds/Badge.svelte';
  import Panel from '../lib/ds/Panel.svelte';
  import Callout from '../lib/ds/Callout.svelte';
  import CodeBlock from '../lib/ds/CodeBlock.svelte';
  import Skeleton from '../lib/ds/Skeleton.svelte';
  import ErrorState from '../lib/ds/ErrorState.svelte';
  import ToolChip from '../lib/components/ToolChip.svelte';
  import DateValue from '../lib/components/DateValue.svelte';
  import PathText from '../lib/components/PathText.svelte';
  import Markdown from '../lib/components/Markdown.svelte';
  import ToolUpdateFlow from '../lib/components/ToolUpdateFlow.svelte';
  import { Resource } from '../lib/utils/resource.svelte';
  import { router } from '../lib/state/router.svelte';
  import { live } from '../lib/state/live.svelte';
  import { app } from '../lib/state/app.svelte';
  import { toasts } from '../lib/state/toasts.svelte';
  import { i18n, t } from '../lib/i18n/index.svelte';
  import { errorMessage } from '../lib/utils/errors';
  import { serverText } from '../lib/utils/server-text';
  import { safeHref } from '../lib/utils/markdown';

  const res = new Resource((s) => api.get<{ items: ToolInfo[] }>('/tools', undefined, s));
  $effect(() => {
    void live.tools;
    void live.inventory;
    res.reload();
  });
  const tools = $derived(res.data?.items ?? []);
  const active = $derived(router.query.get('tool') ?? tools[0]?.id ?? 'claude_code');
  const tool = $derived(tools.find((x) => x.id === active) ?? null);

  let checking = $state(false);
  async function check() {
    checking = true;
    try {
      await api.post('/tools/check', {});
      toasts.info(t('tools.check_started'));
    } catch (e) {
      toasts.error(t('tools.check_failed'), errorMessage(e));
    } finally {
      checking = false;
    }
  }

  // Antigravity's IDE is a system package: GinHub only shows instructions.
  const selfUpdating = (x: ToolInfo) => x.detected && x.id !== 'antigravity';
  let updating = $state<{ id: ToolId; name: string } | null>(null);
  let updateOpen = $state(false);
  function startUpdate(x: ToolInfo) {
    updating = { id: x.id, name: x.name };
    updateOpen = true;
  }

  const ops = ['install', 'update', 'toggle', 'remove'] as const;
  const kinds: Kind[] = ['skill', 'plugin'];
  const cap = (x: ToolInfo, kind: Kind, op: string) =>
    x.capabilities.find((c) => c.kind === kind && c.operation === op);
  const versionState = (x: ToolInfo) =>
    !x.detected
      ? 'not_detected'
      : !x.installed_version
        ? 'unknown'
        : x.update_available
          ? 'update'
          : x.latest_version
            ? 'current'
            : 'no_source';
</script>

<PageHeader title={t('tools.title')} description={t('tools.description')}>
  {#snippet actions()}
    <Button icon={RefreshCw} loading={checking} onclick={check}>{t('tools.check')}</Button>
  {/snippet}
</PageHeader>

{#if res.error && !res.data}
  <ErrorState error={res.error} onretry={() => res.reload()} />
{:else if !res.data}
  <Skeleton lines={6} height="20px" />
{:else}
  <Panel flush title={t('tools.versions')} id="tv">
    <div class="table-wrap">
      <table class="dtable stack-mobile">
        <thead>
          <tr>
            <th scope="col">{t('common.tool')}</th>
            <th scope="col">{t('tools.installed')}</th>
            <th scope="col">{t('tools.latest')}</th>
            <th scope="col">{t('common.status')}</th>
            <th scope="col">{t('tools.integrations')}</th>
            <th scope="col">{t('tools.checked')}</th>
          </tr>
        </thead>
        <tbody>
          {#each tools as x (x.id)}
            {@const st = versionState(x)}
            <tr>
              <td data-label=""><a class="primary-link" href="/tools?tool={x.id}"><ToolChip tool={x.id} /></a></td>
              <td data-label={t('tools.installed')}>
                {#if x.installed_version}<span class="mono">{x.installed_version}</span>{:else}<span
                    class="muted unknown">{t('common.unknown')}</span
                  >{/if}
              </td>
              <td data-label={t('tools.latest')}>
                {#if x.latest_version}<span class="mono">{x.latest_version}</span>{:else if x.latest_check_error}<span
                    class="small danger-text"
                    title={x.latest_check_error}>{t('tools.check_error')}</span
                  >{:else}<span class="muted">—</span>{/if}
              </td>
              <td data-label={t('common.status')}>
                {#if st === 'update' && selfUpdating(x)}<Button
                    size="sm"
                    variant="secondary"
                    icon={ArrowUpCircle}
                    onclick={() => startUpdate(x)}
                    aria-label={t('tools.update_tool', { tool: x.name })}>{t('tools.update')}</Button
                  >
                {:else if st === 'update'}<Badge tone="warn" icon={ArrowUpCircle}>{t('tools.state.update')}</Badge>
                {:else if st === 'current'}<Badge tone="ok" icon={CheckCircle2}>{t('tools.state.current')}</Badge>
                {:else if st === 'not_detected'}<Badge tone="neutral" icon={CircleSlash}
                    >{t('tools.state.not_detected')}</Badge
                  >
                {:else if st === 'unknown'}<Badge tone="outline" icon={CircleAlert}>{t('tools.state.unknown')}</Badge>
                {:else}<Badge tone="outline">{t('tools.state.no_source')}</Badge>{/if}
              </td>
              <td data-label={t('tools.integrations')} class="small">
                <a href="/inventory?tool={x.id}"
                  >{t('tools.counts', { skills: x.counts.skills, plugins: x.counts.plugins })}</a
                >
                {#if x.counts.updates}<span class="warn-text">
                    · {t('inventory.n_updates', { count: x.counts.updates })}</span
                  >{/if}
                {#if x.counts.problems}<span class="danger-text">
                    · {t('dashboard.attention.problems', { count: x.counts.problems })}</span
                  >{/if}
              </td>
              <td data-label={t('tools.checked')} class="small"><DateValue iso={x.latest_checked_at} /></td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  </Panel>

  <div class="detail">
    <Tabs
      label={t('tools.details')}
      idPrefix="tl"
      {active}
      items={tools.map((x) => ({ id: x.id, label: x.name, marker: x.update_available ? '●' : undefined }))}
      onchange={(id) => router.setQuery({ tool: id })}
    />
    {#if tool}
      {@const x = tool}
      <div class="tool-body" role="tabpanel" id="tl-panel-{x.id}" aria-labelledby="tl-{x.id}">
        {#if !x.detected}
          <Callout tone="info" title={t('tools.not_detected_title', { tool: x.name })}>
            <p>{t('tools.not_detected_body')}</p>
          </Callout>
        {:else if !x.installed_version}
          <Callout tone="info" title={t('tools.version_unknown_title')}>
            <p>{t('tools.version_unknown_body')}</p>
            <CodeBlock code={'./scripts/install-host-agent.sh'} />
            <p class="small">{t('tools.version_unknown_windows')}</p>
          </Callout>
        {/if}

        <div class="two">
          <section aria-labelledby="ver-{x.id}">
            <h2 id="ver-{x.id}">{t('tools.version_title')}</h2>
            <dl class="facts">
              <dt>{t('tools.installed')}</dt>
              <dd>
                {#if x.installed_version}<span class="mono">{x.installed_version}</span>{:else}<span class="muted"
                    >{t('common.unknown')}</span
                  >{/if}
                {#if x.version_source}<span class="src">{t('tools.from', { source: x.version_source })}</span>{/if}
              </dd>
              <dt>{t('tools.latest')}</dt>
              <dd>
                {#if x.latest_version}<span class="mono">{x.latest_version}</span>{:else}<span class="muted">—</span
                  >{/if}
                {#if x.latest_version_source}<span class="src"
                    >{t('tools.from', { source: x.latest_version_source })}</span
                  >{/if}
                {#if x.latest_check_error}<span class="src danger-text">{serverText(x.latest_check_error)}</span>{/if}
              </dd>
              <dt>{t('tools.checked')}</dt>
              <dd><DateValue iso={x.latest_checked_at} mode="absolute" /></dd>
            </dl>
            {#if selfUpdating(x)}
              <div class="upd">
                <Button
                  variant={x.update_available ? 'primary' : 'secondary'}
                  icon={ArrowUpCircle}
                  onclick={() => startUpdate(x)}>{t('tools.update_tool', { tool: x.name })}</Button
                >
                <p class="small muted">{t('tools.update_note')}</p>
              </div>
            {:else if x.update_command}
              <p class="lbl">{t('tools.update_how')}</p>
              <CodeBlock code={x.update_command} />
              <p class="small muted">{t('tools.update_manual_note')}</p>
            {/if}
            <div class="links">
              {#if x.release_notes_url && safeHref(x.release_notes_url)}<a
                  href={safeHref(x.release_notes_url)}
                  target="_blank"
                  rel="noopener noreferrer">{t('tools.release_notes')} <ExternalLink size={13} aria-hidden="true" /></a
                >{/if}
              {#if x.docs_url && safeHref(x.docs_url)}<a
                  href={safeHref(x.docs_url)}
                  target="_blank"
                  rel="noopener noreferrer">{t('tools.official_docs')} <ExternalLink size={13} aria-hidden="true" /></a
                >{/if}
            </div>
          </section>

          <section aria-labelledby="dirs-{x.id}">
            <h2 id="dirs-{x.id}">{t('tools.dirs_title')}</h2>
            <ul class="dirs">
              {#each x.config_dirs as d (d.path)}
                <li>
                  <span class="d-ico" aria-hidden="true">
                    {#if !d.exists}<CircleSlash size={15} />{:else if !d.writable}<Lock size={15} />{:else}<FolderOpen
                        size={15}
                      />{/if}
                  </span>
                  <span class="d-main">
                    <span class="d-label">{d.label}</span>
                    <PathText path={d.path} />
                  </span>
                  <span class="d-state">
                    {#if !d.exists}{t('tools.dir_missing')}{:else if !d.writable}{t('tools.dir_readonly')}{:else}{t(
                        'tools.dir_ok',
                      )}{/if}
                  </span>
                </li>
              {/each}
            </ul>
            {#if x.config_dirs.some((d) => !d.exists)}<p class="small muted">{t('tools.dir_missing_hint')}</p>{/if}
            {#if x.config_dirs.some((d) => d.exists && !d.writable)}<p class="small muted">
                {t('tools.dir_readonly_hint')}
              </p>{/if}
          </section>
        </div>

        {#if x.changelog_excerpt}
          <section aria-labelledby="chg-{x.id}">
            <h2 id="chg-{x.id}">{t('tools.whats_new')}</h2>
            <div class="scroll"><Markdown source={x.changelog_excerpt} shift={2} /></div>
          </section>
        {/if}

        <section aria-labelledby="caps-{x.id}">
          <h2 id="caps-{x.id}">{t('tools.caps_title')}</h2>
          <p class="small muted">{t('tools.caps_intro')}</p>
          <div class="table-wrap caps-wrap">
            <table class="dtable caps">
              <thead>
                <tr>
                  <th scope="col">{t('tools.operation')}</th>
                  {#each kinds as k (k)}<th scope="col">{t(`kinds_plural.${k}`)}</th>{/each}
                </tr>
              </thead>
              <tbody>
                {#each ops as op (op)}
                  <tr>
                    <th scope="row">{t(`docs.op.${op}`)}</th>
                    {#each kinds as k (k)}
                      {@const c = cap(x, k, op)}
                      <td>
                        {#if c}
                          <Badge tone={c.mechanism === 'hub' ? 'ok' : c.mechanism === 'command' ? 'accent' : 'neutral'}
                            >{t(`mechanism.${c.mechanism}`)}</Badge
                          >
                          {#if i18n.has(`capabilities.${c.note}`)}<span class="cap-note"
                              >{t(`capabilities.${c.note}`)}</span
                            >{/if}
                        {:else}<span class="muted">—</span>{/if}
                      </td>
                    {/each}
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
          <dl class="legend">
            <dt><Badge tone="ok">{t('mechanism.hub')}</Badge></dt>
            <dd>{t('mechanism_help.hub')}</dd>
            <dt><Badge tone="accent">{t('mechanism.command')}</Badge></dt>
            <dd>{t('mechanism_help.command')}</dd>
            <dt><Badge tone="neutral">{t('mechanism.unsupported')}</Badge></dt>
            <dd>{t('mechanism_help.unsupported')}</dd>
          </dl>
        </section>

        {#if Object.keys(x.usage).length}
          <section aria-labelledby="use-{x.id}">
            <h2 id="use-{x.id}">{t('tools.usage_title')}</h2>
            <div class="two">
              {#each kinds as k (k)}
                {@const u = x.usage[k]}
                {#if u}
                  <div class="usage">
                    <h3>{t(`kinds_plural.${k}`)}</h3>
                    <dl class="facts">
                      <dt>{t('docs.invocation')}</dt>
                      <dd>
                        {#each u.invocation as inv (inv)}<code>{serverText(inv)}</code>
                        {/each}
                      </dd>
                      <dt>{t('docs.automatic')}</dt>
                      <dd>{serverText(u.automatic)}</dd>
                      <dt>{t('docs.after_install')}</dt>
                      <dd>{serverText(u.restart)}</dd>
                    </dl>
                    {#if u.sources.length}
                      <p class="small muted src-title">{t('docs.official_sources')}</p>
                      <ul class="srclist">
                        {#each u.sources as s (s)}<li>
                            <a href={s} target="_blank" rel="noopener noreferrer" class="srclink">{s}</a>
                          </li>{/each}
                      </ul>
                    {/if}
                  </div>
                {/if}
              {/each}
            </div>
          </section>
        {/if}

        {#if x.watch_paths.length && app.meta?.watch_enabled !== false}
          <details class="watch">
            <summary>{t('tools.watched', { count: x.watch_paths.length })}</summary>
            <ul>
              {#each x.watch_paths as p (p)}<li><PathText path={p} /></li>{/each}
            </ul>
          </details>
        {/if}
      </div>
    {/if}
  </div>
{/if}

{#if updating}
  <ToolUpdateFlow bind:open={updateOpen} tool={updating.id} name={updating.name} ondone={() => res.reload()} />
{/if}

<style>
  .small {
    font-size: var(--text-xs);
  }
  .unknown {
    font-style: italic;
  }
  .warn-text {
    color: var(--c-warn);
  }
  .danger-text {
    color: var(--c-danger);
  }
  .detail {
    margin-top: var(--s-7);
    display: flex;
    flex-direction: column;
    gap: var(--s-5);
  }
  .tool-body {
    display: flex;
    flex-direction: column;
    gap: var(--s-7);
  }
  .tool-body h2 {
    font-size: var(--text-lg);
    margin-bottom: var(--s-3);
  }
  .tool-body h3 {
    font-size: var(--text-md);
    margin-bottom: var(--s-2);
  }
  .two {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--s-7);
  }
  @media (max-width: 960px) {
    .two {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  .facts {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: var(--s-2) var(--s-5);
    margin: 0 0 var(--s-4);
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
  @media (max-width: 560px) {
    .facts {
      grid-template-columns: minmax(0, 1fr);
      gap: 2px;
    }
    .facts dd {
      margin-bottom: var(--s-2);
    }
  }
  .src {
    display: block;
    font-size: var(--text-xs);
    color: var(--c-muted);
  }
  .lbl {
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
    margin-bottom: var(--s-2);
  }
  .upd {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--s-2);
    margin-top: var(--s-4);
  }
  .links {
    display: flex;
    gap: var(--s-5);
    flex-wrap: wrap;
    margin-top: var(--s-3);
    font-size: var(--text-sm);
  }
  .links a,
  .srclink {
    display: inline-flex;
    gap: 4px;
    align-items: center;
  }
  .src-title {
    margin: var(--space-2) 0 0;
  }
  .srclist {
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: var(--text-sm);
  }
  .srclink {
    display: inline-block;
    min-height: 24px;
    padding-block: 3px;
    overflow-wrap: anywhere;
  }
  .dirs {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    border: 1px solid var(--c-line);
    border-radius: var(--radius-md);
    background: var(--c-surface);
  }
  .dirs li {
    display: flex;
    gap: var(--s-3);
    align-items: flex-start;
    padding: var(--s-3) var(--s-4);
  }
  .dirs li + li {
    border-top: 1px solid var(--c-line);
  }
  .d-ico {
    color: var(--c-muted);
    margin-top: 2px;
  }
  .d-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    font-size: var(--text-sm);
  }
  .d-label {
    font-weight: var(--weight-semibold);
  }
  .d-state {
    font-size: var(--text-xs);
    color: var(--c-muted);
    white-space: nowrap;
  }
  .scroll {
    max-height: 420px;
    overflow: auto;
    padding: var(--s-4);
    border: 1px solid var(--c-line);
    border-radius: var(--radius-md);
    background: var(--c-surface);
  }
  .caps-wrap {
    border: 1px solid var(--c-line);
    border-radius: var(--radius-md);
    background: var(--c-surface);
    margin-top: var(--s-3);
  }
  .caps th[scope='row'] {
    text-align: left;
    font-weight: var(--weight-semibold);
    padding: 10px var(--s-4);
    border-bottom: 1px solid var(--c-line);
    white-space: nowrap;
  }
  .caps td {
    vertical-align: top;
  }
  .cap-note {
    display: block;
    margin-top: 4px;
    font-size: var(--text-xs);
    color: var(--c-muted);
    max-width: 52ch;
  }
  .legend {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: var(--s-2) var(--s-3);
    margin: var(--s-3) 0 0;
    font-size: var(--text-xs);
    color: var(--c-muted);
    align-items: center;
  }
  .legend dd {
    margin: 0;
  }
  .usage {
    min-width: 0;
  }
  .watch summary {
    cursor: pointer;
    font-size: var(--text-sm);
    color: var(--c-ink-2);
  }
  .watch ul {
    margin: var(--s-2) 0 0;
    padding-left: 1.1em;
    font-size: var(--text-xs);
  }
</style>
