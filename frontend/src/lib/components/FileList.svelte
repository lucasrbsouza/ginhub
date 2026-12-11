<script lang="ts">
  import { t } from '../i18n/index.svelte';
  interface Props {
    title: string;
    files: string[];
    tone?: 'neutral' | 'add' | 'del' | 'mod' | 'warn';
    open?: boolean;
  }
  let { title, files, tone = 'neutral', open = false }: Props = $props();
</script>

{#if files.length}
  <details class="fl tone-{tone}" {open}>
    <summary><span>{title}</span><span class="count num">{files.length}</span></summary>
    <ul>
      {#each files.slice(0, 200) as f (f)}<li><code>{f}</code></li>{/each}
      {#if files.length > 200}<li class="muted">{t('plan.more_files', { count: files.length - 200 })}</li>{/if}
    </ul>
  </details>
{/if}

<style>
  .fl {
    font-size: var(--text-sm);
  }
  summary {
    display: inline-flex;
    align-items: center;
    gap: var(--s-2);
    cursor: pointer;
    padding: 2px 0;
    color: var(--c-ink-2);
  }
  summary::marker {
    color: var(--c-muted);
  }
  .count {
    font-size: var(--text-xs);
    padding: 0 7px;
    border-radius: var(--radius-pill);
    background: var(--c-sunken);
  }
  .tone-add .count {
    background: var(--c-ok-soft);
    color: var(--c-ok);
  }
  .tone-del .count {
    background: var(--c-danger-soft);
    color: var(--c-danger);
  }
  .tone-mod .count,
  .tone-warn .count {
    background: var(--c-warn-soft);
    color: var(--c-warn);
  }
  ul {
    margin: 4px 0 0;
    padding: 6px 10px 6px 26px;
    max-height: 200px;
    overflow: auto;
    background: var(--c-raised);
    border-radius: var(--radius-sm);
  }
  li code {
    font-size: 0.78rem;
  }
</style>
