<script lang="ts">
  interface Props {
    checked?: boolean;
    label: string;
    description?: string;
    hideLabel?: boolean;
    disabled?: boolean;
    id?: string;
    onchange?: (checked: boolean) => void;
  }

  let {
    checked = $bindable(false),
    label,
    description,
    hideLabel = false,
    disabled = false,
    id,
    onchange,
  }: Props = $props();
  const descId = $derived(description && id ? `${id}-desc` : undefined);
</script>

<label class="sw" class:bare={hideLabel}>
  <input
    {id}
    type="checkbox"
    role="switch"
    bind:checked
    {disabled}
    aria-label={hideLabel ? label : undefined}
    aria-describedby={descId}
    onchange={() => onchange?.(checked)}
  />
  <span class="track" aria-hidden="true"><span class="thumb"></span></span>
  {#if !hideLabel}
    <span class="text">
      <span class="label">{label}</span>
      {#if description}<span class="desc" id={descId}>{description}</span>{/if}
    </span>
  {/if}
</label>

<style>
  .sw {
    position: relative;
    display: inline-flex;
    align-items: flex-start;
    gap: var(--s-3);
    cursor: pointer;
    min-width: 0;
  }
  input {
    position: absolute;
    z-index: 1;
    opacity: 0;
    width: 36px;
    height: 20px;
    margin: 0;
    cursor: pointer;
  }
  .track {
    flex: none;
    width: 36px;
    height: 20px;
    margin-top: 1px;
    border-radius: var(--radius-pill);
    background: var(--c-line-strong);
    position: relative;
    transition: background-color var(--dur-med) var(--ease-out);
  }
  .thumb {
    position: absolute;
    top: 2px;
    left: 2px;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: #fff;
    box-shadow: 0 1px 2px rgb(0 0 0 / 0.25);
    transition: transform var(--dur-med) var(--ease-out);
  }
  input:checked + .track {
    background: var(--c-accent);
  }
  input:checked + .track .thumb {
    transform: translateX(16px);
  }
  :global([data-theme='dark']) input:checked + .track .thumb {
    background: var(--c-accent-ink);
  }
  input:focus-visible + .track {
    box-shadow: var(--focus-ring);
  }
  input:disabled + .track {
    opacity: 0.5;
  }
  .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .label {
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    line-height: 1.4;
  }
  .desc {
    font-size: var(--text-xs);
    color: var(--c-muted);
    line-height: var(--leading-snug);
  }
</style>
