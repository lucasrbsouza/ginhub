<script lang="ts">
  /** Output of an official command GinHub ran, and the approval request
   * when a Claude Code marketplace declares a command of its own. */
  import { ShieldAlert } from '@lucide/svelte';
  import CodeBlock from '../ds/CodeBlock.svelte';
  import Button from '../ds/Button.svelte';
  import type { CommandRunDetails } from '../api/types';
  import { t } from '../i18n/index.svelte';

  interface Props {
    details: CommandRunDetails;
    onapprove?: () => void;
  }
  let { details, onapprove }: Props = $props();
</script>

{#if details.approval}
  <div class="approval" role="group" aria-labelledby="appr-title">
    <p class="title" id="appr-title"><ShieldAlert size={16} aria-hidden="true" />{t('runner.approval_title')}</p>
    <p>{t('runner.approval_body')}</p>
    <CodeBlock code={details.approval.command} wrap label={t('runner.approval_command')} />
    <p class="small">{t('runner.approval_hash', { sha: details.approval.sha256.slice(0, 12) })}</p>
    {#if onapprove}
      <div><Button size="sm" variant="secondary" onclick={onapprove}>{t('runner.approve')}</Button></div>
    {/if}
  </div>
{/if}
{#if details.output || details.command}
  <details class="out">
    <summary>
      {t('runner.output')}
      {#if details.exit_code !== undefined && details.exit_code !== null}<span class="muted">
          {t('runner.exit_code', { code: details.exit_code })}
        </span>{/if}
      {#if details.timed_out}<span class="danger">{t('runner.timed_out')}</span>{/if}
    </summary>
    {#if details.command}<p class="small"><code>{details.command}</code></p>{/if}
    <CodeBlock code={details.output || t('runner.no_output')} wrap maxHeight="240px" />
  </details>
{/if}

<style>
  .approval {
    display: flex;
    flex-direction: column;
    gap: var(--s-2);
    padding: var(--s-3);
    border: 1px solid var(--c-warn);
    border-radius: var(--radius-md);
    font-size: var(--text-sm);
  }
  .title {
    display: flex;
    align-items: center;
    gap: 6px;
    font-weight: var(--weight-semibold);
  }
  .title :global(svg) {
    color: var(--c-warn);
  }
  .out summary {
    cursor: pointer;
    font-size: var(--text-xs);
    color: var(--c-ink-2);
  }
  .out summary span {
    margin-left: var(--s-2);
  }
  .out {
    font-size: var(--text-xs);
  }
  .out > :global(*) + :global(*) {
    margin-top: 6px;
  }
  .small {
    font-size: var(--text-xs);
    color: var(--c-muted);
    overflow-wrap: anywhere;
  }
  .muted {
    color: var(--c-muted);
  }
  .danger {
    color: var(--c-danger);
  }
</style>
