<script lang="ts">
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import type { LucideIcon } from '@lucide/svelte';

  interface Props extends Omit<HTMLButtonAttributes, 'children'> {
    icon: LucideIcon;
    label: string;
    size?: 'sm' | 'md';
    tone?: 'default' | 'danger';
    pressed?: boolean;
    badge?: number | string | null;
    tooltip?: boolean;
    /** Tooltip alignment; `end` keeps it inside the window for buttons at the right edge. */
    tipAlign?: 'center' | 'end';
    href?: string;
  }

  let {
    icon: Icon,
    label,
    size = 'md',
    tone = 'default',
    pressed,
    badge = null,
    tooltip = true,
    tipAlign = 'center',
    href,
    type = 'button',
    class: klass = '',
    ...rest
  }: Props = $props();
</script>

{#if href}
  <a
    class="ib ib-{size} ib-{tone} {klass}"
    {href}
    aria-label={label}
    data-tip={tooltip ? label : undefined}
    data-tip-align={tipAlign}
  >
    <Icon size={size === 'sm' ? 16 : 18} aria-hidden="true" />
    {#if badge}<span class="badge num" aria-hidden="true">{badge}</span>{/if}
  </a>
{:else}
  <button
    class="ib ib-{size} ib-{tone} {klass}"
    {type}
    aria-label={label}
    aria-pressed={pressed}
    data-tip={tooltip ? label : undefined}
    data-tip-align={tipAlign}
    {...rest}
  >
    <Icon size={size === 'sm' ? 16 : 18} aria-hidden="true" />
    {#if badge}<span class="badge num" aria-hidden="true">{badge}</span>{/if}
  </button>
{/if}

<style>
  .ib {
    position: relative;
    display: inline-grid;
    place-items: center;
    width: var(--control-h);
    height: var(--control-h);
    flex: none;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--c-ink-2);
    transition:
      background-color var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out);
  }
  .ib-sm {
    width: var(--control-h-sm);
    height: var(--control-h-sm);
  }
  .ib:hover:not(:disabled) {
    background: var(--c-sunken);
    color: var(--c-ink);
  }
  .ib[aria-pressed='true'] {
    background: var(--c-accent-soft);
    color: var(--c-accent-soft-ink);
  }
  .ib-danger:hover:not(:disabled) {
    background: var(--c-danger-soft);
    color: var(--c-danger);
  }
  .ib:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
  .badge {
    position: absolute;
    top: 2px;
    right: 1px;
    min-width: 17px;
    height: 17px;
    padding: 0 4px;
    border-radius: var(--radius-pill);
    background: var(--c-accent);
    color: var(--c-accent-ink);
    font-size: 10.5px;
    font-weight: var(--weight-bold);
    line-height: 17px;
    text-align: center;
    box-shadow: 0 0 0 2px var(--c-surface);
  }
  /* Tooltip (pointer and keyboard focus); the accessible name is aria-label.
     The pseudo-element only exists while shown, so a hidden tooltip never
     widens the page. */
  [data-tip]::after {
    content: none;
    position: absolute;
    top: calc(100% + 6px);
    left: 50%;
    transform: translateX(-50%);
    padding: 4px 8px;
    border-radius: var(--radius-xs);
    background: var(--c-ink);
    color: var(--c-canvas);
    font-size: var(--text-xs);
    font-weight: var(--weight-medium);
    white-space: nowrap;
    pointer-events: none;
    z-index: var(--z-tooltip);
    animation: tip-in var(--dur-fast) var(--ease-out) 350ms both;
  }
  [data-tip-align='end']::after {
    left: auto;
    right: 0;
    transform: none;
  }
  [data-tip]:hover::after,
  [data-tip]:focus-visible::after {
    content: attr(data-tip);
  }
  @keyframes tip-in {
    from {
      opacity: 0;
      translate: 0 -2px;
    }
    to {
      opacity: 1;
      translate: 0 0;
    }
  }
  @media (hover: none) {
    [data-tip]::after {
      display: none;
    }
  }
  @media (pointer: coarse) {
    .ib {
      width: var(--touch-min);
      height: var(--touch-min);
    }
  }
</style>
