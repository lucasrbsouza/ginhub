<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import type { LucideIcon } from '@lucide/svelte';
  import Spinner from './Spinner.svelte';

  interface Props extends Omit<HTMLButtonAttributes, 'children'> {
    variant?: 'primary' | 'secondary' | 'ghost' | 'danger' | 'danger-ghost';
    size?: 'sm' | 'md';
    icon?: LucideIcon;
    iconEnd?: LucideIcon;
    loading?: boolean;
    href?: string;
    external?: boolean;
    block?: boolean;
    children?: Snippet;
  }

  let {
    variant = 'secondary',
    size = 'md',
    icon: IconStart,
    iconEnd: IconEnd,
    loading = false,
    href,
    external = false,
    block = false,
    type = 'button',
    disabled = false,
    children,
    class: klass = '',
    ...rest
  }: Props = $props();
</script>

{#if href && !disabled}
  <a
    class="btn btn-{variant} btn-{size} {klass}"
    class:block
    {href}
    target={external ? '_blank' : undefined}
    rel={external ? 'noopener noreferrer external' : undefined}
  >
    {#if IconStart}<IconStart size={size === 'sm' ? 15 : 16} aria-hidden="true" />{/if}
    {@render children?.()}
    {#if IconEnd}<IconEnd size={size === 'sm' ? 15 : 16} aria-hidden="true" />{/if}
  </a>
{:else}
  <button
    class="btn btn-{variant} btn-{size} {klass}"
    class:block
    class:loading
    {type}
    disabled={disabled || loading}
    aria-busy={loading || undefined}
    {...rest}
  >
    {#if loading}
      <Spinner size={size === 'sm' ? 14 : 16} />
    {:else if IconStart}
      <IconStart size={size === 'sm' ? 15 : 16} aria-hidden="true" />
    {/if}
    {@render children?.()}
    {#if IconEnd}<IconEnd size={size === 'sm' ? 15 : 16} aria-hidden="true" />{/if}
  </button>
{/if}

<style>
  .btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: var(--s-2);
    height: var(--control-h);
    padding: 0 var(--s-4);
    border-radius: var(--radius-sm);
    border: 1px solid transparent;
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
    line-height: 1;
    white-space: nowrap;
    text-decoration: none;
    transition:
      background-color var(--dur-fast) var(--ease-out),
      border-color var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out);
    user-select: none;
  }
  .btn-sm {
    height: var(--control-h-sm);
    padding: 0 var(--s-3);
    font-size: var(--text-xs);
    gap: 6px;
  }
  .block {
    width: 100%;
  }
  .btn:disabled {
    cursor: not-allowed;
    opacity: 0.55;
  }
  .btn.loading:disabled {
    opacity: 0.85;
    cursor: progress;
  }

  .btn-primary {
    background: var(--c-accent);
    color: var(--c-accent-ink);
  }
  .btn-primary:hover:not(:disabled) {
    background: var(--c-accent-hover);
    color: var(--c-accent-ink);
  }

  .btn-secondary {
    background: var(--c-surface);
    color: var(--c-ink);
    border-color: var(--c-line-strong);
  }
  .btn-secondary:hover:not(:disabled) {
    background: var(--c-raised);
    border-color: var(--c-muted);
    color: var(--c-ink);
  }

  .btn-ghost {
    background: transparent;
    color: var(--c-ink-2);
  }
  .btn-ghost:hover:not(:disabled) {
    background: var(--c-sunken);
    color: var(--c-ink);
  }

  .btn-danger {
    background: var(--c-danger);
    color: #fff;
  }
  :global([data-theme='dark']) .btn-danger {
    color: #2a0d12;
  }
  .btn-danger:hover:not(:disabled) {
    background: var(--c-danger-hover);
  }
  .btn-danger-ghost {
    background: transparent;
    color: var(--c-danger);
  }
  .btn-danger-ghost:hover:not(:disabled) {
    background: var(--c-danger-soft);
    color: var(--c-danger);
  }

  @media (pointer: coarse) {
    .btn {
      min-height: var(--touch-min);
    }
    .btn-sm {
      min-height: 40px;
    }
  }
</style>
