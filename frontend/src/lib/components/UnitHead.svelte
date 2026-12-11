<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { Scope, ToolId } from '../api/types';
  import ToolChip from './ToolChip.svelte';
  import ScopeTag from './ScopeTag.svelte';
  import PathText from './PathText.svelte';

  interface Props {
    name: string;
    tool: ToolId;
    scope: Scope;
    project?: string | null;
    path?: string | null;
    extra?: Snippet;
  }
  let { name, tool, scope, project = null, path = null, extra }: Props = $props();
</script>

<div class="uh">
  <div class="line">
    <strong class="name">{name}</strong>
    <ToolChip {tool} />
    <ScopeTag {scope} {project} />
    {@render extra?.()}
  </div>
  {#if path}<PathText {path} />{/if}
</div>

<style>
  .uh {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--s-2) var(--s-4);
  }
  .name {
    font-size: var(--text-md);
  }
</style>
