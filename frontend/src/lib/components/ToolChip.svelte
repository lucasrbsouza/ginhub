<script lang="ts">
  import type { ToolId } from '../api/types';
  import { t } from '../i18n/index.svelte';

  interface Props {
    tool: ToolId;
    compact?: boolean;
    muted?: boolean;
  }
  let { tool, compact = false, muted = false }: Props = $props();
  const MONO: Record<ToolId, string> = { claude_code: 'CC', codex: 'CX', opencode: 'OC', antigravity: 'AG' };
</script>

<span class="chip" class:compact class:muted title={compact ? t(`tools.${tool}`) : undefined}>
  <span class="mono-mark" style:--tool="var(--c-tool-{tool})" aria-hidden="true">{MONO[tool]}</span>
  {#if compact}<span class="sr-only">{t(`tools.${tool}`)}</span>{:else}<span class="name">
      {t(`tools.${tool}`)}
    </span>{/if}
</span>

<style>
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
    font-size: var(--text-sm);
    white-space: nowrap;
  }
  .mono-mark {
    flex: none;
    display: inline-grid;
    place-items: center;
    width: 22px;
    height: 22px;
    border-radius: 6px;
    background: color-mix(in srgb, var(--tool) 14%, var(--c-surface));
    /* Mixed toward the text color so the letters keep AA contrast in both themes. */
    color: color-mix(in srgb, var(--tool) 72%, var(--c-ink));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--tool) 35%, transparent);
    font-size: 10px;
    font-weight: var(--weight-bold);
    letter-spacing: 0.02em;
  }
  .muted .mono-mark {
    background: var(--c-sunken);
    color: var(--c-muted);
    box-shadow: inset 0 0 0 1px var(--c-line);
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
