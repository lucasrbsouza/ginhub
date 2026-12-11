<script lang="ts">
  import { app } from '../state/app.svelte';
  import { tildePath } from '../utils/format';
  let { path, truncate = false }: { path: string | null | undefined; truncate?: boolean } = $props();
  const shown = $derived(tildePath(path, app.meta?.home));
</script>

<!-- When truncated, the start of the path is cut (the end names the item).
     The right-to-left container moves the ellipsis to the start; the inner
     left-to-right isolate keeps "~/.agents/..." from being reordered. -->
<code class="path" class:truncate title={path ?? undefined}
  >{#if truncate}<bdi dir="ltr">{shown}</bdi>{:else}{shown}{/if}</code
>

<style>
  .path {
    font-size: 0.8rem;
    color: var(--c-ink-2);
    overflow-wrap: anywhere;
  }
  .path.truncate {
    display: inline-block;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    direction: rtl;
    text-align: left;
    vertical-align: bottom;
  }
</style>
