<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    label: string;
    id: string;
    hint?: string;
    error?: string | null;
    optional?: string;
    inline?: boolean;
    children: Snippet<[{ id: string; describedby: string | undefined; invalid: boolean }]>;
  }

  let { label, id, hint, error = null, optional, inline = false, children }: Props = $props();
  const hintId = $derived(hint ? `${id}-hint` : undefined);
  const errorId = $derived(error ? `${id}-error` : undefined);
  const describedby = $derived([hintId, errorId].filter(Boolean).join(' ') || undefined);
</script>

<div class="field" class:inline>
  <label for={id} class="label">
    {label}
    {#if optional}<span class="optional">{optional}</span>{/if}
  </label>
  <div class="control">
    {@render children({ id, describedby, invalid: !!error })}
    {#if hint}<p class="hint" id={hintId}>{hint}</p>{/if}
    {#if error}<p class="error" id={errorId} role="alert">{error}</p>{/if}
  </div>
</div>

<style>
  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  .field.inline {
    display: grid;
    grid-template-columns: minmax(160px, 260px) minmax(0, 1fr);
    gap: var(--s-4);
    align-items: start;
  }
  .field.inline .label {
    padding-top: 7px;
  }
  @media (max-width: 640px) {
    .field.inline {
      grid-template-columns: 1fr;
      gap: 6px;
    }
    .field.inline .label {
      padding-top: 0;
    }
  }
  .label {
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
    color: var(--c-ink);
  }
  .optional {
    margin-left: 6px;
    font-weight: var(--weight-regular);
    color: var(--c-muted);
  }
  .control {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  .hint {
    font-size: var(--text-xs);
    color: var(--c-muted);
    line-height: var(--leading-snug);
  }
  .error {
    font-size: var(--text-xs);
    color: var(--c-danger);
    font-weight: var(--weight-semibold);
  }
</style>
