<script lang="ts">
  import { Copy, Check } from '@lucide/svelte';
  import { t } from '../i18n/index.svelte';
  interface Props {
    code: string;
    label?: string;
    wrap?: boolean;
    maxHeight?: string;
  }
  let { code, label, wrap = false, maxHeight }: Props = $props();
  let copied = $state(false);

  async function copy() {
    try {
      await navigator.clipboard.writeText(code);
      copied = true;
      setTimeout(() => (copied = false), 1600);
    } catch {
      /* clipboard unavailable (insecure context) */
    }
  }
</script>

<div class="cb">
  {#if label}<span class="label">{label}</span>{/if}
  <!-- Scrollable region: focusable so keyboard users can scroll it (WCAG 2.1.1). -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <pre class:wrap style:max-height={maxHeight} tabindex="0"><code>{code}</code></pre>
  <button type="button" class="copy" onclick={copy} aria-label={copied ? t('common.copied') : t('common.copy')}>
    {#if copied}<Check size={14} aria-hidden="true" />{:else}<Copy size={14} aria-hidden="true" />{/if}
  </button>
  <span class="sr-only" aria-live="polite">{copied ? t('common.copied') : ''}</span>
</div>

<style>
  .cb {
    position: relative;
    min-width: 0;
  }
  .label {
    display: block;
    margin-bottom: 4px;
    font-size: var(--text-xs);
    color: var(--c-muted);
  }
  pre {
    padding: 10px 44px 10px 12px;
    border-radius: var(--radius-sm);
    background: var(--c-sunken);
    border: 1px solid var(--c-line);
    overflow: auto;
    font-size: 0.8rem;
    line-height: 1.55;
    color: var(--c-ink);
  }
  pre.wrap {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  code {
    font-size: inherit;
  }
  .copy {
    position: absolute;
    top: 6px;
    right: 6px;
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border: 1px solid var(--c-line);
    border-radius: var(--radius-xs);
    background: var(--c-surface);
    color: var(--c-muted);
  }
  .label + pre + .copy {
    top: 26px;
  }
  .copy:hover {
    color: var(--c-ink);
  }
</style>
