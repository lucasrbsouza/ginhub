<script lang="ts" module>
  import type { LucideIcon } from '@lucide/svelte';
  export interface MenuItem {
    id: string;
    label: string;
    icon?: LucideIcon;
    tone?: 'default' | 'danger';
    disabled?: boolean;
    hint?: string;
    href?: string;
    onselect?: () => void;
  }
</script>

<script lang="ts">
  import type { Snippet } from 'svelte';
  import { tick } from 'svelte';

  interface Props {
    items: MenuItem[];
    label: string;
    align?: 'start' | 'end';
    trigger: Snippet<[{ props: Record<string, unknown>; open: boolean }]>;
  }

  let { items, label, align = 'end', trigger }: Props = $props();
  let open = $state(false);
  let root: HTMLElement | undefined = $state();
  let list: HTMLElement | undefined = $state();
  const id = `menu-${Math.random().toString(36).slice(2, 8)}`;

  async function toggle(focusFirst = false) {
    open = !open;
    if (open) {
      await tick();
      if (focusFirst) focusItem(0);
    }
  }

  function close(returnFocus = true) {
    open = false;
    if (returnFocus) (root?.querySelector('[aria-haspopup]') as HTMLElement | null)?.focus();
  }

  function enabledItems(): HTMLElement[] {
    return Array.from(list?.querySelectorAll<HTMLElement>('[role="menuitem"]:not([aria-disabled="true"])') ?? []);
  }

  function focusItem(i: number) {
    const els = enabledItems();
    if (!els.length) return;
    els[(i + els.length) % els.length].focus();
  }

  function onkeydown(e: KeyboardEvent) {
    const els = enabledItems();
    const idx = els.indexOf(document.activeElement as HTMLElement);
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      focusItem(idx + 1);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      focusItem(idx - 1);
    } else if (e.key === 'Home') {
      e.preventDefault();
      focusItem(0);
    } else if (e.key === 'End') {
      e.preventDefault();
      focusItem(els.length - 1);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      close();
    } else if (e.key === 'Tab') {
      close(false);
    }
  }

  function onwindowclick(e: MouseEvent) {
    if (open && root && !root.contains(e.target as Node)) close(false);
  }

  function choose(item: MenuItem) {
    if (item.disabled) return;
    close();
    item.onselect?.();
  }

  const triggerProps = $derived({
    'aria-haspopup': 'menu',
    'aria-expanded': open,
    'aria-controls': id,
    onclick: () => toggle(false),
    onkeydown: (e: KeyboardEvent) => {
      if (e.key === 'ArrowDown' || e.key === 'Enter' || e.key === ' ') {
        e.preventDefault();
        if (!open) toggle(true);
        else focusItem(0);
      }
    },
  });
</script>

<svelte:window onclick={onwindowclick} />

<div class="menu-root" bind:this={root}>
  {@render trigger({ props: triggerProps, open })}
  {#if open}
    <div class="menu align-{align}" role="menu" aria-label={label} {id} bind:this={list} tabindex="-1" {onkeydown}>
      {#each items as item (item.id)}
        {#if item.href && !item.disabled}
          <a
            role="menuitem"
            class="item tone-{item.tone ?? 'default'}"
            href={item.href}
            tabindex="-1"
            onclick={() => close(false)}
          >
            {#if item.icon}<item.icon size={16} aria-hidden="true" />{/if}
            <span class="lbl">{item.label}</span>
          </a>
        {:else}
          <button
            type="button"
            role="menuitem"
            class="item tone-{item.tone ?? 'default'}"
            tabindex="-1"
            aria-disabled={item.disabled || undefined}
            onclick={() => choose(item)}
          >
            {#if item.icon}<item.icon size={16} aria-hidden="true" />{/if}
            <span class="lbl">
              {item.label}
              {#if item.hint}<span class="hint">{item.hint}</span>{/if}
            </span>
          </button>
        {/if}
      {/each}
    </div>
  {/if}
</div>

<style>
  .menu-root {
    position: relative;
    display: inline-flex;
  }
  .menu {
    position: absolute;
    top: calc(100% + 6px);
    z-index: var(--z-overlay);
    min-width: 220px;
    max-width: min(320px, calc(100vw - 24px));
    padding: 5px;
    background: var(--c-surface);
    border: 1px solid var(--c-line);
    border-radius: var(--radius-md);
    box-shadow: var(--shadow-pop);
    animation: pop var(--dur-fast) var(--ease-out);
  }
  .align-end {
    right: 0;
  }
  .align-start {
    left: 0;
  }
  .item {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    width: 100%;
    padding: 8px 10px;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--c-ink);
    font-size: var(--text-sm);
    text-align: left;
    text-decoration: none;
  }
  .item :global(svg) {
    margin-top: 2px;
    flex: none;
    color: var(--c-muted);
  }
  .item:hover,
  .item:focus-visible {
    background: var(--c-sunken);
    box-shadow: none;
    color: var(--c-ink);
  }
  .tone-danger,
  .tone-danger :global(svg) {
    color: var(--c-danger);
  }
  .tone-danger:hover,
  .tone-danger:focus-visible {
    background: var(--c-danger-soft);
    color: var(--c-danger);
  }
  .item[aria-disabled='true'] {
    opacity: 0.5;
    cursor: not-allowed;
  }
  .lbl {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .hint {
    font-size: var(--text-xs);
    color: var(--c-muted);
  }
  @keyframes pop {
    from {
      opacity: 0;
      transform: translateY(-4px);
    }
  }
  @media (pointer: coarse) {
    .item {
      min-height: var(--touch-min);
      align-items: center;
    }
  }
</style>
