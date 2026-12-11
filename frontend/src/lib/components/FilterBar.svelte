<script lang="ts" module>
  export interface FilterDef {
    key: string;
    label: string;
    options: { value: string; label: string }[];
  }
</script>

<script lang="ts">
  import { SlidersHorizontal, X } from '@lucide/svelte';
  import Select from '../ds/Select.svelte';
  import Button from '../ds/Button.svelte';
  import { router } from '../state/router.svelte';
  import { t } from '../i18n/index.svelte';

  let { filters }: { filters: FilterDef[] } = $props();
  let showMobile = $state(false);
  const active = $derived(filters.filter((f) => router.query.get(f.key)).length);

  function set(key: string, value: string) {
    router.setQuery({ [key]: value || null, page: null });
  }
  function clear() {
    const reset: Record<string, null> = { page: null };
    for (const f of filters) reset[f.key] = null;
    router.setQuery(reset);
  }
</script>

<div class="fb">
  <button
    type="button"
    class="toggle"
    aria-expanded={showMobile}
    aria-controls="filter-fields"
    onclick={() => (showMobile = !showMobile)}
  >
    <SlidersHorizontal size={16} aria-hidden="true" />
    {t('filters.title')}{#if active}<span class="n num">{active}</span>{/if}
  </button>
  <div class="fields" class:open={showMobile} id="filter-fields" role="group" aria-label={t('filters.title')}>
    {#each filters as f (f.key)}
      <label class="f">
        <span class="sr-only">{f.label}</span>
        <Select
          size="sm"
          value={router.query.get(f.key) ?? ''}
          options={[{ value: '', label: f.label }, ...f.options]}
          onchange={(e) => set(f.key, (e.currentTarget as HTMLSelectElement).value)}
          class={router.query.get(f.key) ? 'is-set' : ''}
        />
      </label>
    {/each}
    {#if active}
      <Button size="sm" variant="ghost" icon={X} onclick={clear}>{t('filters.clear')}</Button>
    {/if}
  </div>
</div>

<style>
  .fb {
    display: flex;
    flex-direction: column;
    gap: var(--s-2);
    min-width: 0;
  }
  .fields {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s-2);
    align-items: center;
  }
  .f {
    display: inline-flex;
    min-width: 0;
  }
  .f :global(.wrap) {
    max-width: 220px;
  }
  .f :global(.is-set select) {
    border-color: var(--c-accent);
    background: var(--c-accent-soft);
    color: var(--c-accent-soft-ink);
    font-weight: var(--weight-semibold);
  }
  .toggle {
    display: none;
    align-items: center;
    gap: var(--s-2);
    align-self: flex-start;
    height: 36px;
    padding: 0 var(--s-3);
    border: 1px solid var(--c-line-strong);
    border-radius: var(--radius-sm);
    background: var(--c-surface);
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
  }
  .n {
    min-width: 20px;
    padding: 0 6px;
    border-radius: var(--radius-pill);
    background: var(--c-accent);
    color: var(--c-accent-ink);
    font-size: 11px;
    line-height: 18px;
  }
  @media (max-width: 760px) {
    .toggle {
      display: inline-flex;
    }
    .fields {
      display: none;
    }
    .fields.open {
      display: grid;
      grid-template-columns: 1fr 1fr;
    }
    .f :global(.wrap) {
      max-width: none;
      width: 100%;
    }
  }
</style>
