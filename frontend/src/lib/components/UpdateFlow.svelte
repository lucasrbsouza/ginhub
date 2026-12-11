<script lang="ts">
  import { GitCommitHorizontal, ExternalLink } from '@lucide/svelte';
  import { api } from '../api/client';
  import type { Batch, CommandRunDetails, UpdatePlan } from '../api/types';
  import PlanFlow from './PlanFlow.svelte';
  import UnitHead from './UnitHead.svelte';
  import HostCommandNotice from './HostCommandNotice.svelte';
  import FileList from './FileList.svelte';
  import ToolChip from './ToolChip.svelte';
  import VersionText from './VersionText.svelte';
  import Callout from '../ds/Callout.svelte';
  import Segmented from '../ds/Segmented.svelte';
  import Switch from '../ds/Switch.svelte';
  import { t } from '../i18n/index.svelte';
  import { serverText } from '../utils/server-text';
  import { shortSha } from '../utils/format';

  interface Props {
    open?: boolean;
    installationIds: string[];
    includePinned?: boolean;
    ondone?: (b: Batch) => void;
  }
  let { open = $bindable(false), installationIds, includePinned = $bindable(false), ondone }: Props = $props();
  let policy = $state<'keep_local' | 'overwrite'>('keep_local');
  // After the user approves a marketplace-declared command, the next plan
  // covers only that installation and carries the approval.
  let retry = $state<{ ids: string[]; accept: Record<string, string> } | null>(null);
  $effect(() => {
    if (!open) retry = null;
  });
</script>

<PlanFlow
  bind:open
  title={t('update.title', { count: installationIds.length })}
  description={t('update.description')}
  confirmLabel={t('update.confirm')}
  doneTitle={t('update.done')}
  size="xl"
  load={() =>
    api.post<UpdatePlan>('/updates/plan', {
      installation_ids: retry?.ids ?? installationIds,
      policy,
      include_pinned: includePinned,
      accept_commands: retry?.accept ?? {},
    })}
  approve={(op, restart) => {
    const approval = (op.details as CommandRunDetails | null)?.approval;
    if (!op.installation_id || !approval) return;
    retry = { ids: [op.installation_id], accept: { [op.installation_id]: approval.sha256 } };
    restart();
  }}
  execute={(p) =>
    api.post<{ batch_id: string }>('/updates/execute', { plan_id: p.plan_id, confirm: true }).then((r) => r.batch_id)}
  {ondone}
>
  {#snippet review(plan: UpdatePlan, reload: () => void)}
    {@const anyLocal = plan.units.some(
      (u) =>
        (u.local_modifications && (u.local_modifications.modified.length || u.local_modifications.removed.length)) ||
        u.conflicts.length,
    )}
    <div class="stack">
      <div class="opts">
        <div class="opt">
          <span class="opt-label" id="policy-label">{t('update.policy_label')}</span>
          <Segmented
            label={t('update.policy_label')}
            bind:value={policy}
            options={[
              { value: 'keep_local', label: t('update.policy.keep_local') },
              { value: 'overwrite', label: t('update.policy.overwrite') },
            ]}
            onchange={reload}
          />
          <p class="hint">
            {policy === 'keep_local' ? t('update.policy.keep_local_hint') : t('update.policy.overwrite_hint')}
          </p>
        </div>
        <Switch
          bind:checked={includePinned}
          label={t('update.include_pinned')}
          description={t('update.include_pinned_hint')}
          onchange={reload}
        />
      </div>

      {#if anyLocal && policy === 'overwrite'}
        <Callout tone="warn" title={t('update.overwrite_warning_title')}>{t('update.overwrite_warning')}</Callout>
      {/if}
      {#if plan.blocked}<Callout tone="warn">{t('plan.some_blocked', { count: plan.blocked })}</Callout>{/if}

      <ol class="units">
        {#each plan.units as u (u.installation_id)}
          <li class="unit">
            <UnitHead name={u.name} tool={u.tool} scope={u.scope} project={u.project_name} path={u.path} />
            <div class="versions">
              <span class="muted">{t('update.from')}</span>
              <VersionText version={u.from_version} commit={u.from_commit} />
              <span aria-hidden="true">→</span>
              <span class="muted">{t('update.to')}</span>
              <VersionText version={u.to_version} commit={u.to_commit} />
              {#if u.to_ref}<span class="muted small">({u.to_ref})</span>{/if}
              {#if u.pinned_change}<span class="pin small">{t('update.pinned_change')}</span>{/if}
            </div>

            {#if u.blocked}
              <Callout tone="danger" title={t('plan.blocked')}>{serverText(u.blocked)}</Callout>
            {:else if u.mechanism === 'command'}
              <HostCommandNotice
                commands={u.commands}
                reason={u.reason}
                runnable={u.runnable}
                via={u.run_via}
                runnerReason={u.runner_reason}
              />
              {#if retry?.accept[u.installation_id]}
                <Callout tone="warn" title={t('runner.approved_title')}>{t('runner.approved_body')}</Callout>
              {/if}
            {:else if u.mechanism === 'unsupported'}
              <Callout tone="warn" title={t('plan.unsupported')}>{serverText(u.reason)}</Callout>
            {:else}
              <div class="files">
                <FileList title={t('update.files.added')} files={u.changes.added} tone="add" />
                <FileList title={t('update.files.modified')} files={u.changes.modified} tone="mod" />
                <FileList title={t('update.files.removed')} files={u.changes.removed} tone="del" />
                {#if !u.changes.added.length && !u.changes.modified.length && !u.changes.removed.length}
                  <p class="muted small">{t('update.no_file_changes')}</p>
                {/if}
              </div>
              {#if !u.baseline_known}
                <Callout tone="info">{t('update.baseline_unknown')}</Callout>
              {/if}
              {#if u.local_modifications && (u.local_modifications.modified.length || u.local_modifications.removed.length || u.local_modifications.added.length)}
                <div class="files">
                  <p class="label">{t('update.local_title')}</p>
                  <FileList
                    title={t('update.local.modified')}
                    files={u.local_modifications.modified}
                    tone="warn"
                    open
                  />
                  <FileList title={t('update.local.removed')} files={u.local_modifications.removed} tone="warn" />
                </div>
              {/if}
              {#if u.conflicts.length}
                <Callout
                  tone={policy === 'overwrite' ? 'warn' : 'info'}
                  title={t('update.conflicts_title', { count: u.conflicts.length })}
                >
                  <p>{policy === 'overwrite' ? t('update.conflicts_overwrite') : t('update.conflicts_keep')}</p>
                  <ul>
                    {#each u.conflicts as f (f)}<li><code>{f}</code></li>{/each}
                  </ul>
                </Callout>
              {/if}
              {#if u.preserved_files.length}
                <FileList title={t('update.preserved')} files={u.preserved_files} />
              {/if}
              {#if u.also_affected.length}
                <Callout tone="info" title={t('update.shared_title')}>
                  <div class="row">
                    {#each u.also_affected as tool (tool)}<ToolChip {tool} />{/each}
                  </div>
                </Callout>
              {/if}
            {/if}

            {#if u.summary?.breaking_hints?.length}
              <Callout tone="warn" title={t('update.breaking_title')}>
                <ul>
                  {#each u.summary.breaking_hints as h, i (i)}<li>{h}</li>{/each}
                </ul>
              </Callout>
            {/if}
            {#if u.summary?.commits?.length}
              <details class="commits">
                <summary>{t('update.commits', { count: u.summary.commit_count ?? u.summary.commits.length })}</summary>
                <ul>
                  {#each u.summary.commits.slice(0, 30) as c (c.sha)}
                    <li>
                      <GitCommitHorizontal size={14} aria-hidden="true" /><code>{shortSha(c.sha)}</code>
                      <span>{c.subject}</span>
                    </li>
                  {/each}
                </ul>
              </details>
            {/if}
            {#if u.summary?.release?.url}
              <a class="ext small" href={u.summary.release.url} target="_blank" rel="noopener noreferrer">
                {t('update.release_notes', { tag: u.summary.release.tag ?? '' })}<ExternalLink
                  size={13}
                  aria-hidden="true"
                />
              </a>
            {/if}
          </li>
        {/each}
      </ol>
    </div>
  {/snippet}
</PlanFlow>

<style>
  .opts {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s-5) var(--s-8);
    padding: var(--s-4);
    border-radius: var(--radius-md);
    background: var(--c-raised);
    border: 1px solid var(--c-line);
  }
  .opt {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-width: 46ch;
  }
  .opt-label,
  .label {
    font-size: var(--text-xs);
    font-weight: var(--weight-semibold);
    color: var(--c-muted);
  }
  .hint {
    font-size: var(--text-xs);
    color: var(--c-muted);
  }
  .units {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--s-3);
  }
  .unit {
    display: flex;
    flex-direction: column;
    gap: var(--s-3);
    padding: var(--s-4);
    border: 1px solid var(--c-line);
    border-radius: var(--radius-md);
  }
  .versions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    font-size: var(--text-sm);
  }
  .pin {
    color: var(--c-warn);
  }
  .small {
    font-size: var(--text-xs);
  }
  .files {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .commits summary {
    cursor: pointer;
    font-size: var(--text-sm);
    color: var(--c-ink-2);
  }
  .commits ul {
    list-style: none;
    margin: 6px 0 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: var(--text-xs);
    max-height: 220px;
    overflow: auto;
  }
  .commits li {
    display: flex;
    align-items: baseline;
    gap: 6px;
  }
  .commits li :global(svg) {
    flex: none;
    color: var(--c-muted);
    align-self: center;
  }
  .ext {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
</style>
