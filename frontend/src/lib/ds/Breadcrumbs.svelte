<script lang="ts">
  import { ChevronRight } from '@lucide/svelte';
  import { t } from '../i18n/index.svelte';
  let { items }: { items: { label: string; href?: string }[] } = $props();
</script>

<nav aria-label={t('common.breadcrumb')}>
  <ol class="bc">
    {#each items as item, i (i)}
      <li>
        {#if item.href && i < items.length - 1}
          <a href={item.href}>{item.label}</a>
        {:else}
          <span aria-current={i === items.length - 1 ? 'page' : undefined}>{item.label}</span>
        {/if}
        {#if i < items.length - 1}<ChevronRight size={14} aria-hidden="true" />{/if}
      </li>
    {/each}
  </ol>
</nav>

<style>
  .bc {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: var(--text-xs);
    color: var(--c-muted);
  }
  li {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }
  a {
    color: var(--c-muted);
    text-decoration: none;
  }
  a:hover {
    color: var(--c-ink);
    text-decoration: underline;
  }
  [aria-current] {
    color: var(--c-ink-2);
    max-width: 40ch;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
