<script lang="ts">
  import { Globe, FolderGit2 } from '@lucide/svelte';
  import type { Scope } from '../api/types';
  import { t } from '../i18n/index.svelte';
  let {
    scope,
    project = null,
    projectId = null,
  }: { scope: Scope; project?: string | null; projectId?: string | null } = $props();
</script>

<span class="scope">
  {#if scope === 'global'}
    <Globe size={14} aria-hidden="true" />{t('scope.global')}
  {:else}
    <FolderGit2 size={14} aria-hidden="true" />
    <span class="truncate">
      {#if project}
        {#if projectId}<a href="/inventory?project_id={projectId}">{project}</a>{:else}{project}{/if}
      {:else}{t('scope.local')}{/if}
    </span>
  {/if}
</span>

<style>
  .scope {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    max-width: 100%;
    font-size: var(--text-sm);
    color: var(--c-ink-2);
    white-space: nowrap;
  }
  .scope :global(svg) {
    flex: none;
    color: var(--c-muted);
  }
  a {
    color: inherit;
  }
</style>
