<script lang="ts">
  /** Why GinHub cannot run an official command here, and how to allow it. */
  import CodeBlock from '../ds/CodeBlock.svelte';
  import type { RunnerReason } from '../api/types';
  import { t } from '../i18n/index.svelte';
  let { reason }: { reason: RunnerReason } = $props();
</script>

<div class="hint">
  <p>{t(`runner.reason.${reason}`)}</p>
  {#if reason === 'agent_not_installed' || reason === 'agent_outdated'}
    <CodeBlock code="./scripts/install-host-agent.sh" />
  {:else if reason === 'agent_not_running'}
    <CodeBlock code="systemctl --user restart ginhub-host-agent" />
    <p class="small">{t('runner.restart_macos')}</p>
  {/if}
  <p class="small"><a href="/settings#commands">{t('runner.see_settings')}</a></p>
</div>

<style>
  .hint {
    display: flex;
    flex-direction: column;
    gap: var(--s-2);
    font-size: var(--text-sm);
  }
  .small {
    font-size: var(--text-xs);
    color: var(--c-muted);
  }
</style>
