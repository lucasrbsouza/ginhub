<script lang="ts">
  import { Search, GitBranch, ShieldAlert, ArrowLeft, Download, FileText, Package } from '@lucide/svelte';
  import { api } from '../lib/api/client';
  import type { Analysis, Batch, InstallPlan, PackageDto, Project, Scope, ToolId } from '../lib/api/types';
  import { TOOL_IDS } from '../lib/api/types';
  import PageHeader from '../layouts/PageHeader.svelte';
  import Panel from '../lib/ds/Panel.svelte';
  import Field from '../lib/ds/Field.svelte';
  import Input from '../lib/ds/Input.svelte';
  import Select from '../lib/ds/Select.svelte';
  import Button from '../lib/ds/Button.svelte';
  import Checkbox from '../lib/ds/Checkbox.svelte';
  import Segmented from '../lib/ds/Segmented.svelte';
  import Callout from '../lib/ds/Callout.svelte';
  import Badge from '../lib/ds/Badge.svelte';
  import CodeBlock from '../lib/ds/CodeBlock.svelte';
  import Skeleton from '../lib/ds/Skeleton.svelte';
  import ToolChip from '../lib/components/ToolChip.svelte';
  import CompatGlyph from '../lib/components/CompatGlyph.svelte';
  import PathText from '../lib/components/PathText.svelte';
  import Markdown from '../lib/components/Markdown.svelte';
  import BatchProgress from '../lib/components/BatchProgress.svelte';
  import UnitHead from '../lib/components/UnitHead.svelte';
  import CommandList from '../lib/components/CommandList.svelte';
  import { Resource } from '../lib/utils/resource.svelte';
  import { router } from '../lib/state/router.svelte';
  import { live } from '../lib/state/live.svelte';
  import { toasts } from '../lib/state/toasts.svelte';
  import { i18n, t } from '../lib/i18n/index.svelte';
  import { errorMessage } from '../lib/utils/errors';
  import { serverText } from '../lib/utils/server-text';
  import { bytes, shortSha, repoLabel } from '../lib/utils/format';

  type Step = 'source' | 'select' | 'review' | 'run';
  let step = $state<Step>('source');

  let url = $state(router.query.get('url') ?? '');
  let ref = $state(router.query.get('ref') ?? '');
  let urlError = $state<string | null>(null);
  let analyzing = $state(false);
  let analysis = $state<Analysis | null>(null);

  const projects = new Resource((s) => api.get<{ items: Project[] }>('/projects', undefined, s));
  $effect(() => {
    projects.reload();
  });

  // Selection
  let chosenPackages = $state(new Set<string>());
  let chosenTools = $state<Record<string, Set<ToolId>>>({});
  let scope = $state<Scope>('global');
  let projectId = $state('');

  let planning = $state(false);
  let plan = $state<InstallPlan | null>(null);
  let ack = $state(false);
  let executing = $state(false);
  let batchId = $state<string | null>(null);
  let finished = $state<Batch | null>(null);

  async function analyze(e?: SubmitEvent) {
    e?.preventDefault();
    urlError = null;
    if (!url.trim()) {
      urlError = t('install.url_required');
      return;
    }
    if (!/^(https?:\/\/|git@|ssh:\/\/|git:\/\/|file:\/\/|\/)\S+$/.test(url.trim())) {
      urlError = t('errors.codes.invalid_url');
      return;
    }
    analyzing = true;
    try {
      analysis = await api.post<Analysis>('/install/analyze', { url: url.trim(), ref: ref.trim() || null });
      router.setQuery({ url: url.trim(), ref: ref.trim() || null });
      // Preselect: every package, every compatible tool that GinHub can install into.
      chosenPackages = new Set(analysis.packages.length === 1 ? [analysis.packages[0].id] : []);
      const tools: Record<string, Set<ToolId>> = {};
      for (const p of analysis.packages) {
        tools[p.id] = new Set(
          p.targets
            .filter(
              (tg) =>
                tg.global.mechanism === 'hub' &&
                tg.tool_detected &&
                p.compatibility.find((c) => c.tool === tg.tool)?.status === 'compatible',
            )
            .map((tg) => tg.tool),
        );
      }
      chosenTools = tools;
      step = 'select';
    } catch (err) {
      urlError = errorMessage(err);
    } finally {
      analyzing = false;
    }
  }

  function togglePackage(id: string, on: boolean) {
    const next = new Set(chosenPackages);
    if (on) next.add(id);
    else next.delete(id);
    chosenPackages = next;
  }
  function toggleTool(pkg: string, tool: ToolId, on: boolean) {
    const set = new Set(chosenTools[pkg] ?? []);
    if (on) set.add(tool);
    else set.delete(tool);
    chosenTools = { ...chosenTools, [pkg]: set };
  }

  const selections = $derived(
    [...chosenPackages].flatMap((pid) =>
      [...(chosenTools[pid] ?? [])].map((tool) => ({
        package_id: pid,
        tool,
        scope,
        project_id: scope === 'local' ? projectId || null : null,
      })),
    ),
  );
  const canPlan = $derived(selections.length > 0 && (scope === 'global' || !!projectId));

  async function makePlan() {
    if (!analysis) return;
    planning = true;
    try {
      plan = await api.post<InstallPlan>('/install/plan', { analysis_id: analysis.analysis_id, selections });
      ack = false;
      step = 'review';
    } catch (err) {
      toasts.error(t('install.plan_failed'), errorMessage(err));
      if ((err as { code?: string }).code === 'analysis_expired') step = 'source';
    } finally {
      planning = false;
    }
  }

  async function execute() {
    if (!plan) return;
    executing = true;
    try {
      const r = await api.post<{ batch_id: string }>('/install/execute', { plan_id: plan.plan_id, confirm: true });
      batchId = r.batch_id;
      step = 'run';
    } catch (err) {
      toasts.error(t('install.start_failed'), errorMessage(err));
    } finally {
      executing = false;
    }
  }

  function done(b: Batch) {
    finished = b;
    live.inventory++;
    if (b.failed) toasts.error(t('install.done_with_errors'));
    else toasts.success(t('install.done'));
  }

  function restart() {
    step = 'source';
    analysis = null;
    plan = null;
    batchId = null;
    finished = null;
  }

  const refOptions = $derived(
    analysis
      ? [
          { value: '', label: t('install.default_ref', { name: analysis.reference.name ?? 'HEAD' }) },
          ...analysis.branches.map((b) => ({ value: b.name, label: `${t('refkinds.branch')}: ${b.name}` })),
          ...analysis.tags.slice(0, 100).map((tg) => ({ value: tg.name, label: `${t('refkinds.tag')}: ${tg.name}` })),
        ]
      : [],
  );

  const steps: Step[] = ['source', 'select', 'review', 'run'];
  const stepIndex = $derived(steps.indexOf(step));
  const compatOf = (p: PackageDto, tool: ToolId) => p.compatibility.find((c) => c.tool === tool);
</script>

<PageHeader title={t('install.title')} description={t('install.description')} />

<ol class="steps" aria-label={t('install.progress')}>
  {#each steps as s, i (s)}
    <li class:done={i < stepIndex} class:current={i === stepIndex} aria-current={i === stepIndex ? 'step' : undefined}>
      <span class="n num">{i + 1}</span><span class="lbl">{t(`install.step.${s}`)}</span>
    </li>
  {/each}
</ol>

{#if step === 'source'}
  <Panel>
    <form class="source" onsubmit={analyze} novalidate>
      <Field id="repo-url" label={t('install.url')} hint={t('install.url_hint')} error={urlError}>
        {#snippet children({ id, describedby, invalid })}
          <Input
            {id}
            bind:value={url}
            type="url"
            inputmode="url"
            placeholder="https://github.com/owner/repository"
            mono
            aria-describedby={describedby}
            {invalid}
            autocomplete="off"
            spellcheck="false"
          />
        {/snippet}
      </Field>
      <Field id="repo-ref" label={t('install.ref')} optional={t('common.optional')} hint={t('install.ref_hint')}>
        {#snippet children({ id, describedby })}
          <Input
            {id}
            bind:value={ref}
            icon={GitBranch}
            placeholder="main, v1.2.0, a1b2c3d"
            mono
            aria-describedby={describedby}
            autocomplete="off"
            spellcheck="false"
          />
        {/snippet}
      </Field>
      <div class="row">
        <Button type="submit" variant="primary" icon={Search} loading={analyzing}>{t('install.analyze')}</Button>
      </div>
    </form>
    {#if analyzing}<p class="muted small analyzing">{t('install.analyzing')}</p>{/if}
  </Panel>
  <Callout tone="info" title={t('install.safety_title')}>
    <p>{t('install.safety_body')}</p>
  </Callout>
{:else if step === 'select' && analysis}
  <div class="stack">
    <Panel title={repoLabel(analysis.url)} id="an-repo">
      {#snippet actions()}
        <Button size="sm" variant="ghost" icon={ArrowLeft} onclick={() => (step = 'source')}
          >{t('install.change_source')}</Button
        >
      {/snippet}
      <dl class="facts">
        <dt>{t('install.version')}</dt>
        <dd>
          <span class="row">
            <Select
              size="sm"
              value={ref}
              options={refOptions}
              aria-label={t('install.ref')}
              onchange={(e) => {
                ref = (e.currentTarget as HTMLSelectElement).value;
                analyze();
              }}
            />
            <code title={analysis.reference.commit}>{shortSha(analysis.reference.commit)}</code>
            {#if analysis.reference.kind === 'tag' || analysis.reference.kind === 'commit'}<Badge tone="outline"
                >{t('install.pinned')}</Badge
              >{/if}
          </span>
        </dd>
        <dt>{t('integration.license')}</dt>
        <dd>{analysis.license ?? t('common.unknown')}</dd>
        {#if analysis.declared_tools.length}<dt>{t('install.declared_tools')}</dt>
          <dd>{analysis.declared_tools.join(', ')}</dd>{/if}
      </dl>
      {#each analysis.warnings as w, i (i)}<Callout tone="warn">{serverText(w)}</Callout>{/each}
      {#if analysis.symlinks_excluded.length}
        <Callout tone="info" title={t('install.symlinks_title')}
          >{t('install.symlinks_body', { count: analysis.symlinks_excluded.length })}</Callout
        >
      {/if}
      {#if analysis.readme}
        <details class="readme">
          <summary><FileText size={15} aria-hidden="true" /> {analysis.readme.path}</summary>
          <div class="readme-body"><Markdown source={analysis.readme.content} /></div>
        </details>
      {/if}
    </Panel>

    {#if analysis.documented_commands.length}
      <Panel title={t('install.commands_title')} description={t('install.commands_body')} id="an-cmds">
        <div class="stack-sm">
          {#each analysis.documented_commands.slice(0, 12) as c, i (i)}
            <CodeBlock code={c.command} label={`${c.file}${c.heading ? ` — ${c.heading}` : ''}`} wrap />
          {/each}
        </div>
      </Panel>
    {/if}

    {#if analysis.packages.length === 0}
      <Callout tone="warn" title={t('install.no_packages')}>{t('install.no_packages_body')}</Callout>
    {:else}
      <Panel title={t('install.packages_title', { count: analysis.packages.length })} id="an-pkgs">
        <div class="scope-pick">
          <span class="lbl-strong" id="scope-label">{t('install.scope')}</span>
          <Segmented
            label={t('install.scope')}
            bind:value={scope}
            options={[
              { value: 'global', label: t('scope.global') },
              { value: 'local', label: t('install.local_project') },
            ]}
          />
          {#if scope === 'local'}
            {#if (projects.data?.items ?? []).length === 0}
              <span class="small">{t('install.no_projects')} <a href="/projects">{t('install.add_project')}</a></span>
            {:else}
              <Select
                size="sm"
                bind:value={projectId}
                aria-label={t('filters.project')}
                options={[
                  { value: '', label: t('install.choose_project') },
                  ...(projects.data?.items ?? []).map((p) => ({ value: p.id, label: p.name })),
                ]}
              />
            {/if}
          {/if}
        </div>

        <ul class="pkgs">
          {#each analysis.packages as p (p.id)}
            {@const on = chosenPackages.has(p.id)}
            <li class="pkg" class:on>
              <div class="pkg-head">
                <Checkbox
                  checked={on}
                  onchange={(e) => togglePackage(p.id, (e.currentTarget as HTMLInputElement).checked)}
                  label={p.display_name ?? p.name}
                >
                  <span class="pkg-name"><Package size={15} aria-hidden="true" /> {p.display_name ?? p.name}</span>
                </Checkbox>
                <Badge tone="outline">{t(`kinds.${p.kind}`)}</Badge>
                {#if p.version}<code>{p.version}</code>{/if}
                <span class="small muted"
                  >{t('install.files', { count: p.file_count, size: bytes(p.total_bytes, i18n.locale) })}</span
                >
                <code class="small muted">{p.subpath || '/'}</code>
              </div>
              {#if p.description}<p class="pkg-desc">{p.description}</p>{/if}
              {#if p.bundled_skills.length}<p class="small muted">
                  {t('install.bundled', { list: p.bundled_skills.join(', ') })}
                </p>{/if}
              {#if p.risks.length}
                <ul class="risks">
                  {#each p.risks as r, i (i)}
                    <li class="risk lvl-{r.level}">
                      <ShieldAlert size={14} aria-hidden="true" /><span>{serverText(r.detail)}</span>
                    </li>
                  {/each}
                </ul>
              {/if}
              <div class="targets" role="group" aria-label={t('install.targets_for', { name: p.name })}>
                {#each TOOL_IDS as tool (tool)}
                  {@const target = p.targets.find((x) => x.tool === tool)}
                  {@const mech = target ? (scope === 'global' ? target.global : target.local) : null}
                  {@const c = compatOf(p, tool)}
                  <div class="target" class:disabled={!mech || mech.mechanism === 'unsupported'}>
                    <Checkbox
                      checked={chosenTools[p.id]?.has(tool) ?? false}
                      disabled={!on || !mech || mech.mechanism === 'unsupported'}
                      onchange={(e) => toggleTool(p.id, tool, (e.currentTarget as HTMLInputElement).checked)}
                      label={t(`tools.${tool}`)}
                    >
                      <ToolChip {tool} />
                    </Checkbox>
                    <div class="t-meta">
                      {#if c}<CompatGlyph status={c.status} showLabel />{/if}
                      {#if mech}
                        <span class="mech">
                          {#if mech.mechanism === 'hub'}{t('install.mech_hub')}
                          {:else if mech.mechanism === 'command'}{t('install.mech_command')}
                          {:else}{t('install.mech_unsupported')}{/if}
                        </span>
                        {#if mech.destination}<PathText path={mech.destination} />{/if}
                        {#if mech.reason}<span class="small muted">{serverText(mech.reason)}</span>{/if}
                      {/if}
                      {#if target && !target.tool_detected}<span class="small warn-text"
                          >{t('install.tool_not_detected')}</span
                        >{/if}
                      {#if c && c.status !== 'compatible'}<span class="small muted"
                          >{serverText(c.details.summary)}</span
                        >{/if}
                    </div>
                  </div>
                {/each}
              </div>
            </li>
          {/each}
        </ul>
      </Panel>
      <div class="actions-bar">
        <span class="small muted">{t('install.selected_targets', { count: selections.length })}</span>
        <Button variant="primary" loading={planning} disabled={!canPlan} onclick={makePlan}
          >{t('install.review')}</Button
        >
      </div>
    {/if}
  </div>
{:else if step === 'review' && plan}
  <div class="stack">
    <Panel
      title={t('install.review_title')}
      description={t('install.review_body', {
        url: repoLabel(plan.url),
        ref: plan.reference.name ?? shortSha(plan.reference.commit),
      })}
      id="rv"
    >
      {#snippet actions()}<Button size="sm" variant="ghost" icon={ArrowLeft} onclick={() => (step = 'select')}
          >{t('install.back')}</Button
        >{/snippet}
      {#if plan.pinned}<Callout tone="info">{t('install.pinned_note')}</Callout>{/if}
      <ol class="units">
        {#each plan.units as u (u.key)}
          <li class="unit">
            <UnitHead name={u.name} tool={u.tools[0]} scope={u.scope} project={u.project_name} path={u.destination} />
            {#if u.blocked}
              <Callout tone="danger" title={t('plan.blocked')}>{serverText(u.blocked.message)}</Callout>
            {:else if u.mechanism === 'command'}
              <CommandList commands={u.commands} reason={u.reason} />
            {:else if u.mechanism === 'unsupported'}
              <Callout tone="warn">{serverText(u.reason)}</Callout>
            {:else}
              <p class="small">
                {t('install.copies', { count: u.file_count, size: bytes(u.total_bytes, i18n.locale) })}
              </p>
              {#if u.also_loaded_by.length > 1 || (u.also_loaded_by.length === 1 && !u.tools.includes(u.also_loaded_by[0]))}
                <p class="small muted row">
                  {t('install.also_loaded')}
                  {#each u.also_loaded_by as tool (tool)}<ToolChip {tool} compact />{/each}
                </p>
              {/if}
              {#if u.note}<p class="small muted">{serverText(u.note)}</p>{/if}
            {/if}
          </li>
        {/each}
      </ol>
      {#if plan.executable > 0}
        <div class="ack"><Checkbox bind:checked={ack} label={t('install.acknowledge')} /></div>
      {/if}
    </Panel>
    <div class="actions-bar">
      <Button variant="ghost" onclick={() => (step = 'select')}>{t('install.back')}</Button>
      <Button
        variant="primary"
        icon={Download}
        loading={executing}
        disabled={plan.executable === 0 || !ack}
        onclick={execute}
      >
        {t('install.confirm', { count: plan.executable })}
      </Button>
    </div>
  </div>
{:else if step === 'run' && batchId}
  <Panel title={finished ? t('install.finished') : t('install.running')} id="run">
    <BatchProgress {batchId} ondone={done} />
    {#if finished}
      <div class="row end">
        <Button onclick={restart}>{t('install.another')}</Button>
        <Button variant="primary" href="/inventory?managed=hub&sort=installed&order=desc"
          >{t('install.see_inventory')}</Button
        >
      </div>
    {/if}
  </Panel>
{:else}
  <Skeleton lines={4} />
{/if}

<style>
  .steps {
    display: flex;
    gap: var(--s-2);
    margin: 0 0 var(--s-6);
    padding: 0;
    list-style: none;
    flex-wrap: wrap;
  }
  .steps li {
    display: flex;
    align-items: center;
    gap: var(--s-2);
    padding: 6px 14px 6px 6px;
    border-radius: var(--radius-pill);
    font-size: var(--text-sm);
    color: var(--c-muted);
    background: var(--c-sunken);
  }
  .steps .n {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: 50%;
    background: var(--c-surface);
    font-size: var(--text-xs);
    font-weight: var(--weight-bold);
  }
  .steps .current {
    background: var(--c-accent-soft);
    color: var(--c-accent-soft-ink);
    font-weight: var(--weight-semibold);
  }
  .steps .current .n {
    background: var(--c-accent);
    color: var(--c-accent-ink);
  }
  .steps .done {
    color: var(--c-ink-2);
  }
  @media (max-width: 640px) {
    .steps li:not(.current) .lbl {
      display: none;
    }
    .steps li:not(.current) {
      padding: 6px;
    }
  }
  .source {
    display: grid;
    grid-template-columns: minmax(0, 2fr) minmax(0, 1fr);
    gap: var(--s-4);
    align-items: start;
  }
  .source .row {
    grid-column: 1 / -1;
  }
  @media (max-width: 760px) {
    .source {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  .analyzing {
    margin-top: var(--s-3);
  }
  .small {
    font-size: var(--text-xs);
  }
  .facts {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: var(--s-2) var(--s-5);
    margin: 0 0 var(--s-3);
    font-size: var(--text-sm);
    align-items: center;
  }
  .facts dt {
    color: var(--c-muted);
  }
  .facts dd {
    margin: 0;
    min-width: 0;
  }
  .readme {
    margin-top: var(--s-3);
    border: 1px solid var(--c-line);
    border-radius: var(--radius-sm);
  }
  .readme summary {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: var(--s-2) var(--s-3);
    cursor: pointer;
    font-size: var(--text-sm);
    background: var(--c-raised);
  }
  .readme-body {
    padding: var(--s-4);
    max-height: 420px;
    overflow: auto;
  }
  .stack-sm {
    display: flex;
    flex-direction: column;
    gap: var(--s-2);
  }
  .scope-pick {
    display: flex;
    align-items: center;
    gap: var(--s-3);
    flex-wrap: wrap;
    padding-bottom: var(--s-4);
    margin-bottom: var(--s-4);
    border-bottom: 1px solid var(--c-line);
  }
  .lbl-strong {
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
  }
  .pkgs {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--s-3);
  }
  .pkg {
    padding: var(--s-4);
    border: 1px solid var(--c-line);
    border-radius: var(--radius-md);
    display: flex;
    flex-direction: column;
    gap: var(--s-3);
  }
  .pkg.on {
    border-color: color-mix(in srgb, var(--c-accent) 45%, var(--c-line));
  }
  .pkg-head {
    display: flex;
    align-items: center;
    gap: var(--s-2) var(--s-3);
    flex-wrap: wrap;
  }
  .pkg-name {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-weight: var(--weight-semibold);
  }
  .pkg-desc {
    font-size: var(--text-sm);
    color: var(--c-ink-2);
    max-width: 90ch;
  }
  .risks {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .risk {
    display: flex;
    gap: 6px;
    align-items: flex-start;
    font-size: var(--text-xs);
  }
  .risk :global(svg) {
    flex: none;
    margin-top: 2px;
  }
  .lvl-danger {
    color: var(--c-danger);
  }
  .lvl-warning {
    color: var(--c-warn);
  }
  .lvl-info {
    color: var(--c-muted);
  }
  .targets {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--s-2);
  }
  @media (max-width: 760px) {
    .targets {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  .target {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: var(--s-3);
    border-radius: var(--radius-sm);
    background: var(--c-raised);
    min-width: 0;
  }
  .target.disabled {
    opacity: 0.75;
  }
  .t-meta {
    display: flex;
    flex-direction: column;
    gap: 3px;
    padding-left: 26px;
    min-width: 0;
  }
  .mech {
    font-size: var(--text-xs);
    font-weight: var(--weight-semibold);
    color: var(--c-ink-2);
  }
  .warn-text {
    color: var(--c-warn);
  }
  .actions-bar {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: var(--s-3);
    flex-wrap: wrap;
  }
  .units {
    list-style: none;
    margin: var(--s-3) 0 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--s-3);
  }
  .unit {
    display: flex;
    flex-direction: column;
    gap: var(--s-2);
    padding: var(--s-4);
    border: 1px solid var(--c-line);
    border-radius: var(--radius-md);
  }
  .ack {
    margin-top: var(--s-4);
    padding-top: var(--s-4);
    border-top: 1px solid var(--c-line);
  }
  .end {
    justify-content: flex-end;
    margin-top: var(--s-4);
  }
</style>
