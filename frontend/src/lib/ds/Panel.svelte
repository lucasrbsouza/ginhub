<script lang="ts">
  import type { Snippet } from 'svelte';
  interface Props {
    title?: string;
    description?: string;
    id?: string;
    flush?: boolean;
    actions?: Snippet;
    children: Snippet;
    headingLevel?: 2 | 3;
  }
  let { title, description, id, flush = false, actions, children, headingLevel = 2 }: Props = $props();
</script>

<section class="panel" class:flush {id} aria-labelledby={title && id ? `${id}-title` : undefined}>
  {#if title || actions}
    <header class="head">
      <div class="titles">
        {#if title}
          <svelte:element this={`h${headingLevel}`} id={id ? `${id}-title` : undefined} class="title"
            >{title}</svelte:element
          >
        {/if}
        {#if description}<p class="desc">{description}</p>{/if}
      </div>
      {#if actions}<div class="actions">{@render actions()}</div>{/if}
    </header>
  {/if}
  <div class="content">{@render children()}</div>
</section>

<style>
  .panel {
    background: var(--c-surface);
    border: 1px solid var(--c-line);
    border-radius: var(--radius-md);
    min-width: 0;
  }
  .head {
    display: flex;
    align-items: flex-start;
    gap: var(--s-3);
    flex-wrap: wrap;
    padding: var(--s-4) var(--s-5) 0;
  }
  .titles {
    flex: 1;
    min-width: 200px;
  }
  .title {
    font-size: var(--text-lg);
  }
  .desc {
    margin-top: 2px;
    font-size: var(--text-sm);
    color: var(--c-muted);
  }
  .actions {
    display: flex;
    gap: var(--s-2);
    align-items: center;
    flex-wrap: wrap;
  }
  .content {
    padding: var(--s-4) var(--s-5) var(--s-5);
  }
  .flush .content {
    padding: var(--s-3) 0 0;
  }
  @media (max-width: 640px) {
    .head {
      padding: var(--s-4) var(--s-4) 0;
    }
    .content {
      padding: var(--s-3) var(--s-4) var(--s-4);
    }
    .flush .content {
      padding: var(--s-3) 0 0;
    }
  }
</style>
