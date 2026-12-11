<script lang="ts">
  import type { HTMLSelectAttributes } from 'svelte/elements';
  import { ChevronDown } from '@lucide/svelte';

  interface Option {
    value: string;
    label: string;
    disabled?: boolean;
  }

  interface Props extends Omit<HTMLSelectAttributes, 'value' | 'size'> {
    value?: string;
    options: Option[];
    size?: 'sm' | 'md';
    invalid?: boolean;
  }

  let { value = $bindable(''), options, size = 'md', invalid = false, class: klass = '', ...rest }: Props = $props();
</script>

<span class="wrap {klass}">
  <select bind:value class="select select-{size}" aria-invalid={invalid || undefined} {...rest}>
    {#each options as o (o.value)}
      <option value={o.value} disabled={o.disabled}>{o.label}</option>
    {/each}
  </select>
  <span class="chev" aria-hidden="true"><ChevronDown size={15} /></span>
</span>

<style>
  .wrap {
    position: relative;
    display: inline-flex;
    min-width: 0;
  }
  .select {
    appearance: none;
    width: 100%;
    min-width: 0;
    height: var(--control-h);
    padding: 0 32px 0 var(--s-3);
    border: 1px solid var(--c-line-strong);
    border-radius: var(--radius-sm);
    background: var(--c-surface);
    color: var(--c-ink);
    font-size: var(--text-sm);
    text-overflow: ellipsis;
  }
  .select-sm {
    height: var(--control-h-sm);
    font-size: var(--text-xs);
  }
  .select:hover {
    border-color: var(--c-muted);
  }
  .select:focus-visible {
    border-color: var(--c-accent);
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--c-accent) 28%, transparent);
  }
  .select[aria-invalid='true'] {
    border-color: var(--c-danger);
  }
  .select:disabled {
    background: var(--c-sunken);
    color: var(--c-muted);
  }
  .chev {
    position: absolute;
    right: 9px;
    top: 50%;
    transform: translateY(-50%);
    color: var(--c-muted);
    pointer-events: none;
    display: grid;
  }
  @media (pointer: coarse) {
    .select {
      min-height: var(--touch-min);
      font-size: 16px;
    }
  }
</style>
