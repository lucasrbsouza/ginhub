<script lang="ts">
  import { ChevronLeft, ChevronRight } from '@lucide/svelte';
  import { i18n, t } from '../i18n/index.svelte';

  interface Props {
    page: number;
    pageSize: number;
    total: number;
    onchange: (page: number) => void;
  }
  let { page, pageSize, total, onchange }: Props = $props();
  const pages = $derived(Math.max(1, Math.ceil(total / pageSize)));
  const from = $derived(total === 0 ? 0 : (page - 1) * pageSize + 1);
  const to = $derived(Math.min(total, page * pageSize));
</script>

{#if total > 0}
  <nav class="pg" aria-label={t('pagination.label')}>
    <span class="range num" aria-live="polite">
      {t('pagination.range', { from: i18n.number(from), to: i18n.number(to), total: i18n.number(total) })}
    </span>
    {#if pages > 1}
      <div class="ctrls">
        <button
          type="button"
          class="pbtn"
          disabled={page <= 1}
          onclick={() => onchange(page - 1)}
          aria-label={t('pagination.previous')}
        >
          <ChevronLeft size={16} aria-hidden="true" />
        </button>
        <span class="num pos">{t('pagination.page', { page: i18n.number(page), pages: i18n.number(pages) })}</span>
        <button
          type="button"
          class="pbtn"
          disabled={page >= pages}
          onclick={() => onchange(page + 1)}
          aria-label={t('pagination.next')}
        >
          <ChevronRight size={16} aria-hidden="true" />
        </button>
      </div>
    {/if}
  </nav>
{/if}

<style>
  .pg {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--s-3);
    flex-wrap: wrap;
    padding: var(--s-3) 0;
    font-size: var(--text-xs);
    color: var(--c-muted);
  }
  .ctrls {
    display: flex;
    align-items: center;
    gap: var(--s-2);
  }
  .pos {
    min-width: 90px;
    text-align: center;
    color: var(--c-ink-2);
  }
  .pbtn {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border: 1px solid var(--c-line-strong);
    border-radius: var(--radius-sm);
    background: var(--c-surface);
    color: var(--c-ink);
  }
  .pbtn:hover:not(:disabled) {
    background: var(--c-raised);
  }
  .pbtn:disabled {
    opacity: 0.4;
    cursor: not-allowed;
  }
  @media (pointer: coarse) {
    .pbtn {
      width: var(--touch-min);
      height: var(--touch-min);
    }
  }
</style>
