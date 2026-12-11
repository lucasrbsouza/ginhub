<script lang="ts">
  import { ExternalLink, TriangleAlert } from '@lucide/svelte';
  import type { UpdateSummary } from '../api/types';
  import Callout from '../ds/Callout.svelte';
  import Markdown from './Markdown.svelte';
  import FileList from './FileList.svelte';
  import { i18n, t } from '../i18n/index.svelte';
  import { serverText } from '../utils/server-text';
  import { shortSha } from '../utils/format';
  import { safeHref } from '../utils/markdown';

  let { summary }: { summary: UpdateSummary } = $props();
  const compare = $derived(summary.compare_url ? safeHref(summary.compare_url) : null);
  const releaseUrl = $derived(summary.release?.url ? safeHref(summary.release.url) : null);
</script>

<div class="usv">
  {#if summary.breaking_hints?.length}
    <Callout tone="warn" title={t('updates.breaking_title')}>
      <ul class="plain">
        {#each summary.breaking_hints as h, i (i)}<li><TriangleAlert size={13} aria-hidden="true" /> {h}</li>{/each}
      </ul>
    </Callout>
  {/if}
  {#if summary.note}<p class="note">{serverText(summary.note)}</p>{/if}

  {#if summary.release}
    <section>
      <h3>
        {t('updates.release')}: {summary.release.name ?? summary.release.tag}
        {#if summary.release.published_at}<span class="when">{i18n.date(summary.release.published_at)}</span>{/if}
      </h3>
      {#if summary.release.notes}<div class="scroll"><Markdown source={summary.release.notes} shift={2} /></div>{/if}
      {#if releaseUrl}<a href={releaseUrl} target="_blank" rel="noopener noreferrer" class="ext">
          {t('updates.open_release')}
          <ExternalLink size={13} aria-hidden="true" />
        </a>{/if}
    </section>
  {/if}

  {#if summary.commits?.length}
    <section>
      <h3>{t('updates.commits', { count: summary.commit_count ?? summary.commits.length })}</h3>
      <ul class="commits">
        {#each summary.commits.slice(0, 30) as c (c.sha)}
          <li>
            <code>{shortSha(c.sha)}</code> <span>{c.subject}</span>{#if c.date}<span class="when">
                {i18n.date(c.date)}
              </span>{/if}
          </li>
        {/each}
      </ul>
      {#if (summary.commit_count ?? 0) > 30}<p class="muted small">
          {t('updates.more_commits', { count: (summary.commit_count ?? 0) - 30 })}
        </p>{/if}
    </section>
  {/if}

  {#if summary.changelog?.excerpt}
    <section>
      <h3>{t('updates.changelog')} <span class="when">{summary.changelog.file}</span></h3>
      <div class="scroll"><Markdown source={summary.changelog.excerpt} shift={2} /></div>
    </section>
  {/if}

  {#if summary.changed_files?.length}
    <FileList
      title={t('updates.changed_files', { count: summary.changed_files.length })}
      files={summary.changed_files}
      tone="mod"
    />
  {/if}

  {#if compare}<a href={compare} target="_blank" rel="noopener noreferrer" class="ext">
      {t('updates.compare')}
      <ExternalLink size={13} aria-hidden="true" />
    </a>{/if}

  {#if !summary.release && !summary.commits?.length && !summary.changelog && !summary.note}
    <p class="muted">{t('updates.no_summary')}</p>
  {/if}
</div>

<style>
  .usv {
    display: flex;
    flex-direction: column;
    gap: var(--s-4);
  }
  section {
    display: flex;
    flex-direction: column;
    gap: var(--s-2);
  }
  h3 {
    font-size: var(--text-sm);
    display: flex;
    gap: var(--s-2);
    align-items: baseline;
    flex-wrap: wrap;
  }
  .when {
    font-size: var(--text-xs);
    font-weight: var(--weight-regular);
    color: var(--c-muted);
  }
  .note {
    font-size: var(--text-sm);
    color: var(--c-muted);
  }
  .scroll {
    max-height: 360px;
    overflow: auto;
    padding: var(--s-3);
    border: 1px solid var(--c-line);
    border-radius: var(--radius-sm);
    background: var(--c-raised);
  }
  .commits {
    list-style: none;
    margin: 0;
    padding: 0;
    font-size: var(--text-xs);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .commits li {
    display: flex;
    gap: var(--s-2);
    align-items: baseline;
  }
  .commits span:first-of-type {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .plain {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .ext {
    display: inline-flex;
    gap: 4px;
    align-items: center;
    font-size: var(--text-sm);
  }
  .small {
    font-size: var(--text-xs);
  }
</style>
