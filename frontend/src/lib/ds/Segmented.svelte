<script lang="ts">
  import type { LucideIcon } from '@lucide/svelte';

  interface Option {
    value: string;
    label: string;
    icon?: LucideIcon;
  }

  interface Props {
    options: Option[];
    value?: string;
    label: string;
    iconsOnly?: boolean;
    onchange?: (value: string) => void;
  }

  let { options, value = $bindable(''), label, iconsOnly = false, onchange }: Props = $props();
  const name = `seg-${Math.random().toString(36).slice(2, 8)}`;
</script>

<div class="seg" role="radiogroup" aria-label={label}>
  {#each options as o (o.value)}
    <label class="opt" class:on={value === o.value} title={iconsOnly ? o.label : undefined}>
      <input
        type="radio"
        {name}
        value={o.value}
        checked={value === o.value}
        onchange={() => {
          value = o.value;
          onchange?.(o.value);
        }}
        aria-label={iconsOnly ? o.label : undefined}
      />
      {#if o.icon}<o.icon size={15} aria-hidden="true" />{/if}
      {#if !iconsOnly}<span>{o.label}</span>{/if}
    </label>
  {/each}
</div>

<style>
  .seg {
    display: inline-flex;
    padding: 3px;
    gap: 2px;
    border-radius: var(--radius-sm);
    background: var(--c-sunken);
    border: 1px solid var(--c-line);
  }
  .opt {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 5px 10px;
    border-radius: var(--radius-xs);
    font-size: var(--text-xs);
    font-weight: var(--weight-semibold);
    color: var(--c-muted);
    cursor: pointer;
    transition:
      background-color var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out);
  }
  .opt:hover {
    color: var(--c-ink);
  }
  .opt.on {
    background: var(--c-surface);
    color: var(--c-ink);
    box-shadow: var(--shadow-raise);
  }
  input {
    position: absolute;
    inset: 0;
    opacity: 0;
    margin: 0;
    cursor: pointer;
  }
  .opt:has(input:focus-visible) {
    box-shadow: var(--focus-ring);
  }
  @media (pointer: coarse) {
    .opt {
      min-height: 38px;
    }
  }
</style>
