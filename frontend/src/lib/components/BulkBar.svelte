<script lang="ts">
  import type { Snippet } from 'svelte';
  import { X } from '@lucide/svelte';
  import { t } from '../i18n/index.svelte';
  let { count, onclear, children }: { count: number; onclear: () => void; children: Snippet } = $props();
</script>

{#if count > 0}
  <div class="bulk" role="region" aria-label={t('bulk.label')}>
    <span class="n" aria-live="polite">{t('bulk.selected', { count })}</span>
    <div class="acts">{@render children()}</div>
    <button type="button" class="clear" onclick={onclear} aria-label={t('bulk.clear')}
      ><X size={16} aria-hidden="true" /></button
    >
  </div>
{/if}

<style>
  .bulk {
    position: sticky;
    bottom: var(--s-4);
    z-index: var(--z-sticky);
    display: flex;
    align-items: center;
    gap: var(--s-3);
    flex-wrap: wrap;
    margin-top: var(--s-4);
    padding: var(--s-2) var(--s-2) var(--s-2) var(--s-4);
    border-radius: var(--radius-md);
    background: var(--c-ink);
    color: var(--c-canvas);
    box-shadow: var(--shadow-pop);
    animation: up var(--dur-med) var(--ease-out);
  }
  .n {
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
    margin-right: auto;
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s-1);
  }
  .acts :global(.btn-ghost) {
    color: var(--c-canvas);
  }
  .acts :global(.btn-ghost:hover:not(:disabled)) {
    background: color-mix(in srgb, var(--c-canvas) 14%, transparent);
    color: var(--c-canvas);
  }
  .clear {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--c-canvas);
  }
  .clear:hover {
    background: color-mix(in srgb, var(--c-canvas) 14%, transparent);
  }
  @keyframes up {
    from {
      transform: translateY(10px);
      opacity: 0;
    }
  }
</style>
