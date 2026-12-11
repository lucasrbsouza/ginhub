<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { LucideIcon } from '@lucide/svelte';

  interface Props {
    icon?: LucideIcon;
    title: string;
    body?: string;
    compact?: boolean;
    actions?: Snippet;
    children?: Snippet;
  }
  let { icon: Icon, title, body, compact = false, actions, children }: Props = $props();
</script>

<div class="empty" class:compact role="status">
  {#if Icon}<span class="icon" aria-hidden="true"><Icon size={compact ? 20 : 24} /></span>{/if}
  <h3>{title}</h3>
  {#if body}<p>{body}</p>{/if}
  {@render children?.()}
  {#if actions}<div class="actions">{@render actions()}</div>{/if}
</div>

<style>
  .empty {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--s-2);
    padding: var(--s-10) var(--s-6);
    max-width: 62ch;
  }
  .compact {
    padding: var(--s-5) var(--s-4);
  }
  .icon {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    margin-bottom: var(--s-2);
    border-radius: var(--radius-md);
    background: var(--c-sunken);
    color: var(--c-muted);
  }
  .compact .icon {
    width: 36px;
    height: 36px;
  }
  h3 {
    font-size: var(--text-lg);
  }
  .compact h3 {
    font-size: var(--text-md);
  }
  p {
    color: var(--c-muted);
    font-size: var(--text-sm);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s-2);
    margin-top: var(--s-3);
  }
</style>
