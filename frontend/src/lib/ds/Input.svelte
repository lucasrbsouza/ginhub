<script lang="ts">
  import type { HTMLInputAttributes } from 'svelte/elements';
  import type { LucideIcon } from '@lucide/svelte';

  interface Props extends Omit<HTMLInputAttributes, 'value' | 'size'> {
    value?: string | number | null;
    invalid?: boolean;
    mono?: boolean;
    icon?: LucideIcon;
    size?: 'sm' | 'md';
    el?: HTMLInputElement | null;
  }

  let {
    value = $bindable(''),
    invalid = false,
    mono = false,
    icon: Icon,
    size = 'md',
    el = $bindable(null),
    class: klass = '',
    ...rest
  }: Props = $props();
</script>

<span class="wrap {klass}" class:has-icon={!!Icon}>
  {#if Icon}<span class="icon" aria-hidden="true"><Icon size={16} /></span>{/if}
  <input
    bind:this={el}
    bind:value
    class="input input-{size}"
    class:mono
    aria-invalid={invalid || undefined}
    {...rest}
  />
</span>

<style>
  .wrap {
    position: relative;
    display: flex;
    min-width: 0;
  }
  .icon {
    position: absolute;
    left: 10px;
    top: 50%;
    transform: translateY(-50%);
    color: var(--c-muted);
    display: grid;
    pointer-events: none;
  }
  .input {
    width: 100%;
    min-width: 0;
    height: var(--control-h);
    padding: 0 var(--s-3);
    border: 1px solid var(--c-line-strong);
    border-radius: var(--radius-sm);
    background: var(--c-surface);
    color: var(--c-ink);
    font-size: var(--text-sm);
    transition:
      border-color var(--dur-fast) var(--ease-out),
      box-shadow var(--dur-fast) var(--ease-out);
  }
  .input-sm {
    height: var(--control-h-sm);
    font-size: var(--text-xs);
  }
  .has-icon .input {
    padding-left: 34px;
  }
  .input::placeholder {
    color: var(--c-faint);
  }
  .input:hover {
    border-color: var(--c-muted);
  }
  .input:focus-visible {
    border-color: var(--c-accent);
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--c-accent) 28%, transparent);
    border-radius: var(--radius-sm);
  }
  .input[aria-invalid='true'] {
    border-color: var(--c-danger);
  }
  .input:disabled {
    background: var(--c-sunken);
    color: var(--c-muted);
    cursor: not-allowed;
  }
  .mono {
    font-family: var(--font-mono);
    font-size: 0.82rem;
  }
  @media (pointer: coarse) {
    .input {
      min-height: var(--touch-min);
      font-size: 16px; /* prevents iOS zoom on focus */
    }
  }
</style>
