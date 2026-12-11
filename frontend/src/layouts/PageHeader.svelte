<script lang="ts">
  import type { Snippet } from 'svelte';
  interface Props {
    title: string;
    description?: string;
    actions?: Snippet;
    above?: Snippet;
    meta?: Snippet;
  }
  let { title, description, actions, above, meta }: Props = $props();
</script>

<header class="ph">
  {@render above?.()}
  <div class="row-main">
    <div class="titles">
      <h1>{title}</h1>
      {#if description}<p class="desc">{description}</p>{/if}
      {@render meta?.()}
    </div>
    {#if actions}<div class="actions">{@render actions()}</div>{/if}
  </div>
</header>

<style>
  .ph {
    display: flex;
    flex-direction: column;
    gap: var(--s-3);
    margin-bottom: var(--s-6);
  }
  .row-main {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: var(--s-4);
    flex-wrap: wrap;
  }
  .titles {
    min-width: 0;
    flex: 1 1 360px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  h1 {
    overflow-wrap: anywhere;
  }
  .desc {
    color: var(--c-muted);
    max-width: 72ch;
  }
  .actions {
    display: flex;
    gap: var(--s-2);
    flex-wrap: wrap;
  }
  @media (max-width: 640px) {
    h1 {
      font-size: var(--text-2xl);
    }
  }
</style>
