<script lang="ts">
  import type { Priority } from '../api/types';
  import { t } from '../i18n/index.svelte';
  let { priority, showLabel = false }: { priority: Priority; showLabel?: boolean } = $props();
</script>

<span class="pm p-{priority}" title={showLabel ? undefined : t(`priority.${priority}`)}>
  <svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true">
    {#if priority === 'critical'}<path d="M6 1 L11 10.5 H1 Z" />
    {:else if priority === 'high'}<rect x="1.5" y="1.5" width="9" height="9" rx="1.5" transform="rotate(45 6 6)" />
    {:else if priority === 'medium'}<circle cx="6" cy="6" r="4.5" />
    {:else}<circle cx="6" cy="6" r="3.8" class="hollow" />{/if}
  </svg>
  {#if showLabel}<span>{t(`priority.${priority}`)}</span>{:else}<span class="sr-only">
      {t(`priority.${priority}`)}
    </span>{/if}
</span>

<style>
  .pm {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: var(--text-xs);
    white-space: nowrap;
  }
  svg {
    fill: currentColor;
    flex: none;
  }
  .hollow {
    fill: none;
    stroke: currentColor;
    stroke-width: 1.5;
  }
  .p-critical {
    color: var(--c-danger);
  }
  .p-high {
    color: var(--c-warn);
  }
  .p-medium {
    color: var(--c-accent);
  }
  .p-low {
    color: var(--c-muted);
  }
</style>
