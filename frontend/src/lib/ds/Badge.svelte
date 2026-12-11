<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { LucideIcon } from '@lucide/svelte';

  interface Props {
    tone?: 'neutral' | 'accent' | 'ok' | 'warn' | 'danger' | 'outline';
    icon?: LucideIcon;
    title?: string;
    children: Snippet;
  }
  let { tone = 'neutral', icon: Icon, title, children }: Props = $props();
</script>

<span class="badge badge-{tone}" {title}>
  {#if Icon}<Icon size={13} aria-hidden="true" />{/if}
  {@render children()}
</span>

<style>
  .badge {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 22px;
    padding: 0 8px;
    border-radius: var(--radius-pill);
    font-size: 12px;
    font-weight: var(--weight-semibold);
    line-height: 1;
    white-space: nowrap;
    vertical-align: middle;
  }
  .badge-neutral {
    background: var(--c-sunken);
    color: var(--c-ink-2);
  }
  .badge-accent {
    background: var(--c-accent-soft);
    color: var(--c-accent-soft-ink);
  }
  .badge-ok {
    background: var(--c-ok-soft);
    color: var(--c-ok);
  }
  .badge-warn {
    background: var(--c-warn-soft);
    color: var(--c-warn);
  }
  .badge-danger {
    background: var(--c-danger-soft);
    color: var(--c-danger);
  }
  .badge-outline {
    background: transparent;
    color: var(--c-ink-2);
    box-shadow: inset 0 0 0 1px var(--c-line-strong);
  }
</style>
