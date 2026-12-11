<script lang="ts">
  import type { InstallStatus } from '../api/types';
  import { t } from '../i18n/index.svelte';
  let { status, detail }: { status: InstallStatus; detail?: string | null } = $props();
</script>

<span class="st st-{status}" title={detail ?? undefined}>
  <span class="dot" aria-hidden="true"></span>
  {t(`status.${status}`)}
</span>

<style>
  .st {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    font-size: var(--text-sm);
    white-space: nowrap;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    flex: none;
  }
  .st-active .dot {
    background: var(--c-ok);
  }
  .st-disabled .dot {
    background: transparent;
    box-shadow: inset 0 0 0 1.5px var(--c-muted);
  }
  .st-disabled {
    color: var(--c-muted);
  }
  .st-problem .dot {
    background: var(--c-danger);
    border-radius: 1px;
    transform: rotate(45deg);
  }
  .st-problem {
    color: var(--c-danger);
  }
  .st-unknown .dot {
    background: var(--c-line-strong);
  }
</style>
