<script lang="ts">
  import type { EditPreview } from '../api/types';
  import PathText from './PathText.svelte';
  import { t } from '../i18n/index.svelte';
  import { serverText } from '../utils/server-text';
  let { changes }: { changes: EditPreview[] } = $props();
</script>

{#if changes.length}
  <div class="cc">
    <p class="label">{t('plan.config_changes')}</p>
    {#each changes as c, i (i)}
      <div class="edit">
        <div class="file">
          <PathText path={c.file} />{#if c.creates_file}<span class="new">{t('plan.creates_file')}</span>{/if}
        </div>
        <p class="desc">{serverText(c.description)}</p>
        {#if c.removed_lines.length || c.added_lines.length}
          <pre class="diff">{#each c.removed_lines as l, j (j)}<span class="del">- {l}</span>
            {/each}{#each c.added_lines as l, j (j)}<span class="add">+ {l}</span>
            {/each}</pre>
        {:else if !c.changed}
          <p class="desc muted">{t('plan.no_change_needed')}</p>
        {/if}
      </div>
    {/each}
  </div>
{/if}

<style>
  .cc {
    display: flex;
    flex-direction: column;
    gap: var(--s-2);
  }
  .label {
    font-size: var(--text-xs);
    font-weight: var(--weight-semibold);
    color: var(--c-muted);
  }
  .edit {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .file {
    display: flex;
    align-items: center;
    gap: var(--s-2);
    flex-wrap: wrap;
  }
  .new {
    font-size: var(--text-xs);
    color: var(--c-accent);
  }
  .desc {
    font-size: var(--text-xs);
  }
  .diff {
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    background: var(--c-sunken);
    font-size: 0.78rem;
    overflow-x: auto;
  }
  .del {
    color: var(--c-danger);
  }
  .add {
    color: var(--c-ok);
  }
</style>
