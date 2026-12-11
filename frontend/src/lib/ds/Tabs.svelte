<script lang="ts">
  import type { LucideIcon } from '@lucide/svelte';

  interface Item {
    id: string;
    label: string;
    count?: number | null;
    icon?: LucideIcon;
    marker?: string;
  }

  interface Props {
    items: Item[];
    active?: string;
    label: string;
    idPrefix?: string;
    size?: 'sm' | 'md';
    onchange?: (id: string) => void;
  }

  let {
    items,
    active = $bindable(items[0]?.id ?? ''),
    label,
    idPrefix = 'tab',
    size = 'md',
    onchange,
  }: Props = $props();

  function select(id: string) {
    active = id;
    onchange?.(id);
  }

  function onkeydown(e: KeyboardEvent) {
    const idx = items.findIndex((i) => i.id === active);
    let next = -1;
    if (e.key === 'ArrowRight') next = (idx + 1) % items.length;
    else if (e.key === 'ArrowLeft') next = (idx - 1 + items.length) % items.length;
    else if (e.key === 'Home') next = 0;
    else if (e.key === 'End') next = items.length - 1;
    if (next < 0) return;
    e.preventDefault();
    select(items[next].id);
    document.getElementById(`${idPrefix}-${items[next].id}`)?.focus();
  }
</script>

<div class="tabs tabs-{size}" role="tablist" aria-label={label}>
  {#each items as item (item.id)}
    <button
      type="button"
      role="tab"
      id="{idPrefix}-{item.id}"
      aria-selected={active === item.id}
      aria-controls="{idPrefix}-panel-{item.id}"
      tabindex={active === item.id ? 0 : -1}
      class="tab"
      onclick={() => select(item.id)}
      {onkeydown}
    >
      {#if item.icon}<item.icon size={15} aria-hidden="true" />{/if}
      {#if item.marker}<span class="marker" aria-hidden="true">{item.marker}</span>{/if}
      <span>{item.label}</span>
      {#if item.count != null}<span class="count num">{item.count}</span>{/if}
    </button>
  {/each}
</div>

<style>
  .tabs {
    display: flex;
    gap: var(--s-1);
    border-bottom: 1px solid var(--c-line);
    overflow-x: auto;
    scrollbar-width: none;
    -webkit-overflow-scrolling: touch;
  }
  .tabs::-webkit-scrollbar {
    display: none;
  }
  .tab {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 7px;
    flex: none;
    padding: 10px var(--s-3) 11px;
    border: 0;
    background: none;
    color: var(--c-muted);
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
    white-space: nowrap;
    border-radius: var(--radius-sm) var(--radius-sm) 0 0;
  }
  .tabs-sm .tab {
    padding: 7px var(--s-2) 8px;
    font-size: var(--text-xs);
  }
  .tab:hover {
    color: var(--c-ink);
  }
  .tab[aria-selected='true'] {
    color: var(--c-ink);
  }
  .tab[aria-selected='true']::after {
    content: '';
    position: absolute;
    left: var(--s-2);
    right: var(--s-2);
    bottom: -1px;
    height: 2px;
    border-radius: 2px 2px 0 0;
    background: var(--c-accent);
  }
  .count {
    min-width: 20px;
    padding: 0 6px;
    border-radius: var(--radius-pill);
    background: var(--c-sunken);
    color: var(--c-ink-2);
    font-size: 11.5px;
    line-height: 18px;
    text-align: center;
  }
  .tab[aria-selected='true'] .count {
    background: var(--c-accent-soft);
    color: var(--c-accent-soft-ink);
  }
  .marker {
    font-size: 12px;
  }
</style>
