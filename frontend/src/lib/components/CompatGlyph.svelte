<script lang="ts">
  import type { CompatStatus } from '../api/types';
  import { t } from '../i18n/index.svelte';

  interface Props {
    status: CompatStatus;
    showLabel?: boolean;
    size?: number;
  }
  let { status, showLabel = false, size = 14 }: Props = $props();
</script>

<span class="cg st-{status}" title={showLabel ? undefined : t(`compat.status.${status}`)}>
  <svg viewBox="0 0 16 16" width={size} height={size} aria-hidden="true">
    {#if status === 'compatible'}
      <circle cx="8" cy="8" r="6.5" class="fill" />
    {:else if status === 'partial'}
      <circle cx="8" cy="8" r="6" class="ring" />
      <path d="M8 2 A6 6 0 0 0 8 14 Z" class="fill" />
    {:else if status === 'incompatible'}
      <path d="M3.5 3.5 L12.5 12.5 M12.5 3.5 L3.5 12.5" class="cross" />
    {:else}
      <circle cx="8" cy="8" r="5.5" class="ring dashed" />
    {/if}
  </svg>
  {#if showLabel}<span class="lbl">{t(`compat.status.${status}`)}</span>{:else}<span class="sr-only"
      >{t(`compat.status.${status}`)}</span
    >{/if}
</span>

<style>
  .cg {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: var(--text-sm);
    white-space: nowrap;
  }
  .fill {
    fill: currentColor;
  }
  .ring {
    fill: none;
    stroke: currentColor;
    stroke-width: 1.6;
  }
  .dashed {
    stroke-dasharray: 2.4 2.2;
  }
  .cross {
    stroke: currentColor;
    stroke-width: 2.2;
    stroke-linecap: round;
  }
  .st-compatible {
    color: var(--c-ok);
  }
  .st-partial {
    color: var(--c-warn);
  }
  .st-incompatible {
    color: var(--c-danger);
  }
  .st-unverified {
    color: var(--c-muted);
  }
  .lbl {
    color: var(--c-ink-2);
  }
</style>
