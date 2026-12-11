<script lang="ts">
  /** An official tool command: either GinHub runs it after confirmation, or
   * it is shown for the user to run, with the reason. */
  import Callout from '../ds/Callout.svelte';
  import CodeBlock from '../ds/CodeBlock.svelte';
  import CommandList from './CommandList.svelte';
  import RunnerHint from './RunnerHint.svelte';
  import type { RunnerMode, RunnerReason } from '../api/types';
  import { t } from '../i18n/index.svelte';
  import { serverText } from '../utils/server-text';

  interface Props {
    commands: string[];
    reason?: string | null;
    runnable: boolean;
    via?: RunnerMode | null;
    runnerReason?: RunnerReason | null;
  }
  let { commands, reason = null, runnable, via = null, runnerReason = null }: Props = $props();
</script>

{#if runnable}
  <div class="cmds">
    <Callout tone="info" title={t('runner.will_run_title')}>
      {#if reason}<p>{serverText(reason)}</p>{/if}
      <p>{via === 'host_agent' ? t('runner.will_run_agent') : t('runner.will_run_direct')}</p>
    </Callout>
    {#each commands as cmd, i (i)}
      <CodeBlock code={cmd} wrap />
    {/each}
  </div>
{:else}
  <div class="cmds">
    <CommandList {commands} {reason} />
    {#if runnerReason}<RunnerHint reason={runnerReason} />{/if}
  </div>
{/if}

<style>
  .cmds {
    display: flex;
    flex-direction: column;
    gap: var(--s-2);
  }
</style>
