<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLInputAttributes } from 'svelte/elements';

  interface Props extends Omit<HTMLInputAttributes, 'type' | 'checked' | 'children'> {
    checked?: boolean;
    indeterminate?: boolean;
    label?: string;
    hideLabel?: boolean;
    description?: string;
    children?: Snippet;
  }

  let {
    checked = $bindable(false),
    indeterminate = false,
    label,
    hideLabel = false,
    description,
    children,
    class: klass = '',
    ...rest
  }: Props = $props();
</script>

<label class="cb {klass}" class:bare={hideLabel}>
  <input type="checkbox" bind:checked {indeterminate} aria-label={hideLabel ? label : undefined} {...rest} />
  <span class="box" aria-hidden="true">
    <svg viewBox="0 0 16 16" class="tick"><path d="M3.5 8.5l3 3 6-7" /></svg>
    <svg viewBox="0 0 16 16" class="dash"><path d="M4 8h8" /></svg>
  </span>
  {#if !hideLabel && (label || children)}
    <span class="text">
      <span class="label">
        {#if children}{@render children()}{:else}{label}{/if}
      </span>
      {#if description}<span class="desc">{description}</span>{/if}
    </span>
  {/if}
</label>

<style>
  .cb {
    display: inline-flex;
    align-items: flex-start;
    gap: var(--s-2);
    cursor: pointer;
    position: relative;
    min-width: 0;
  }
  .cb.bare {
    padding: 6px;
    margin: -6px;
  }
  input {
    position: absolute;
    opacity: 0;
    width: 18px;
    height: 18px;
    margin: 0;
    cursor: pointer;
  }
  .box {
    flex: none;
    width: 18px;
    height: 18px;
    margin-top: 1px;
    display: grid;
    place-items: center;
    border: 1.5px solid var(--c-line-strong);
    border-radius: var(--radius-xs);
    background: var(--c-surface);
    transition:
      background-color var(--dur-fast) var(--ease-out),
      border-color var(--dur-fast) var(--ease-out);
  }
  .box svg {
    width: 14px;
    height: 14px;
    fill: none;
    stroke: var(--c-accent-ink);
    stroke-width: 2.2;
    stroke-linecap: round;
    stroke-linejoin: round;
    display: none;
  }
  input:checked + .box,
  input:indeterminate + .box {
    background: var(--c-accent);
    border-color: var(--c-accent);
  }
  input:checked:not(:indeterminate) + .box .tick,
  input:indeterminate + .box .dash {
    display: block;
  }
  input:hover + .box {
    border-color: var(--c-muted);
  }
  input:focus-visible + .box {
    box-shadow: var(--focus-ring);
  }
  input:disabled + .box {
    opacity: 0.5;
  }
  input:disabled ~ .text {
    color: var(--c-muted);
  }
  .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .label {
    font-size: var(--text-sm);
    line-height: 1.4;
  }
  .desc {
    font-size: var(--text-xs);
    color: var(--c-muted);
  }
</style>
