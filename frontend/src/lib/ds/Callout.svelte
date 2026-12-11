<script lang="ts">
  import type { Snippet } from 'svelte';
  import { Info, TriangleAlert, CircleAlert, CircleCheck } from '@lucide/svelte';
  interface Props {
    tone?: 'info' | 'warn' | 'danger' | 'ok';
    title?: string;
    children?: Snippet;
  }
  let { tone = 'info', title, children }: Props = $props();
  const Icon = $derived(
    tone === 'warn' ? TriangleAlert : tone === 'danger' ? CircleAlert : tone === 'ok' ? CircleCheck : Info,
  );
</script>

<div class="callout tone-{tone}" role={tone === 'danger' ? 'alert' : 'note'}>
  <span class="icon" aria-hidden="true"><Icon size={17} /></span>
  <div class="text">
    {#if title}<p class="title">{title}</p>{/if}
    {#if children}<div class="body">{@render children()}</div>{/if}
  </div>
</div>

<style>
  .callout {
    display: flex;
    gap: var(--s-3);
    padding: var(--s-3) var(--s-4);
    border-radius: var(--radius-md);
    border-left: 3px solid;
    font-size: var(--text-sm);
  }
  .tone-info {
    background: var(--c-info-soft);
    border-color: var(--c-info);
  }
  .tone-info .icon {
    color: var(--c-info);
  }
  .tone-warn {
    background: var(--c-warn-soft);
    border-color: var(--c-warn);
  }
  .tone-warn .icon {
    color: var(--c-warn);
  }
  .tone-danger {
    background: var(--c-danger-soft);
    border-color: var(--c-danger);
  }
  .tone-danger .icon {
    color: var(--c-danger);
  }
  .tone-ok {
    background: var(--c-ok-soft);
    border-color: var(--c-ok);
  }
  .tone-ok .icon {
    color: var(--c-ok);
  }
  .icon {
    flex: none;
    margin-top: 2px;
  }
  .text {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .title {
    font-weight: var(--weight-semibold);
    color: var(--c-ink);
  }
  .body {
    color: var(--c-ink-2);
    line-height: var(--leading-snug);
    overflow-wrap: anywhere;
  }
  .body :global(p + p) {
    margin-top: 6px;
  }
  .body :global(ul) {
    margin: 4px 0 0;
    padding-left: 1.2em;
  }
</style>
