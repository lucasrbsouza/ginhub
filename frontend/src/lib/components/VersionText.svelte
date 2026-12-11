<script lang="ts">
  import { versionLabel } from '../utils/format';
  import { t } from '../i18n/index.svelte';
  let { version, commit = null }: { version: string | null | undefined; commit?: string | null } = $props();
  const label = $derived(versionLabel(version, commit));
</script>

{#if label}
  <code class="ver" title={[version, commit].filter(Boolean).join(' · ')}>{label}</code>
{:else}
  <span class="none">{t('common.unknown_version')}</span>
{/if}

<style>
  .ver {
    font-size: 0.8rem;
    color: var(--c-ink);
    white-space: nowrap;
  }
  .none {
    color: var(--c-muted);
    font-size: var(--text-xs);
  }
</style>
