<script lang="ts">
  import CodeBlock from '../ds/CodeBlock.svelte';
  import Callout from '../ds/Callout.svelte';
  import { t } from '../i18n/index.svelte';
  import { serverText } from '../utils/server-text';
  let { commands, reason = null }: { commands: string[]; reason?: string | null } = $props();
</script>

<div class="cmds">
  <Callout tone="info" title={t('commands.title')}>
    <p>{reason ? serverText(reason) : t('commands.default_reason')}</p>
    <p>{t('commands.not_executed')}</p>
  </Callout>
  {#each commands as cmd, i (i)}
    <CodeBlock code={cmd} wrap />
  {/each}
</div>

<style>
  .cmds {
    display: flex;
    flex-direction: column;
    gap: var(--s-2);
  }
</style>
