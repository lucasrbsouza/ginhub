<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { Notification } from '../api/types';
  import PriorityMark from './PriorityMark.svelte';
  import ToolChip from './ToolChip.svelte';
  import DateValue from './DateValue.svelte';
  import { notificationBody, notificationRoute, notificationTitle } from '../utils/notifications';
  import { t } from '../i18n/index.svelte';

  interface Props {
    notification: Notification;
    compact?: boolean;
    lead?: Snippet;
    actions?: Snippet;
    onopen?: (n: Notification) => void;
  }
  let { notification: n, compact = false, lead, actions, onopen }: Props = $props();
  const unread = $derived(!n.read_at && !n.archived_at);
  const route = $derived(notificationRoute(n));
</script>

<article class="nr" class:unread class:compact aria-label={notificationTitle(n)}>
  {@render lead?.()}
  <span class="mark"><PriorityMark priority={n.priority} /></span>
  <div class="main">
    <div class="title-line">
      {#if onopen}
        <button type="button" class="title as-link" onclick={() => onopen(n)}>{notificationTitle(n)}</button>
      {:else if route}
        <a class="title" href={route}>{notificationTitle(n)}</a>
      {:else}
        <span class="title">{notificationTitle(n)}</span>
      {/if}
      {#if unread}<span class="sr-only">{t('notifications.unread')}</span>{/if}
    </div>
    <p class="body">{notificationBody(n)}</p>
    <div class="meta">
      <DateValue iso={n.last_occurred_at} />
      {#if n.occurrences > 1}<span>{t('notifications.occurrences', { count: n.occurrences })}</span>{/if}
      {#if !compact}<span>{t(`categories.${n.category}`)}</span>{/if}
      {#if n.tool}<ToolChip tool={n.tool} {compact} />{/if}
      {#if !compact && n.project_name}<span>{t('notifications.project', { name: n.project_name })}</span>{/if}
    </div>
  </div>
  {#if actions}<div class="actions">{@render actions()}</div>{/if}
</article>

<style>
  .nr {
    position: relative;
    display: flex;
    gap: var(--s-3);
    padding: var(--s-3) var(--s-5);
    align-items: flex-start;
  }
  .compact {
    padding: var(--s-3) var(--s-5);
  }
  .unread::before {
    content: '';
    position: absolute;
    left: 0;
    top: 12px;
    bottom: 12px;
    width: 3px;
    border-radius: 0 3px 3px 0;
    background: var(--c-accent);
  }
  .mark {
    margin-top: 4px;
    flex: none;
  }
  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .title {
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    color: var(--c-ink);
    text-decoration: none;
    text-align: left;
    overflow-wrap: anywhere;
  }
  .unread .title {
    font-weight: var(--weight-bold);
  }
  a.title:hover,
  .as-link:hover {
    color: var(--c-accent);
    text-decoration: underline;
  }
  .as-link {
    padding: 0;
    border: 0;
    background: none;
  }
  .body {
    font-size: var(--text-xs);
    color: var(--c-ink-2);
    overflow-wrap: anywhere;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px var(--s-3);
    font-size: var(--text-xs);
    color: var(--c-muted);
  }
  .meta :global(.chip) {
    font-size: var(--text-xs);
  }
  .actions {
    display: flex;
    gap: 2px;
    flex: none;
  }
  @media (max-width: 640px) {
    .nr,
    .compact {
      padding: var(--s-3) var(--s-4);
    }
    .actions {
      flex-direction: column;
    }
  }
</style>
