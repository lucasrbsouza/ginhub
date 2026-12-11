<script lang="ts">
  import { parseMarkdown, type Inline } from '../utils/markdown';
  let { source, shift = 1 }: { source: string; shift?: number } = $props();
  const blocks = $derived(parseMarkdown(source));
  const level = (l: number) => `h${Math.min(6, l + shift)}`;
</script>

{#snippet inline(nodes: Inline[])}
  {#each nodes as n, i (i)}
    {#if n.t === 'text'}{n.v}{:else if n.t === 'code'}<code>{n.v}</code>{:else if n.t === 'strong'}<strong>
        {@render inline(n.c)}
      </strong>{:else if n.t === 'em'}<em>{@render inline(n.c)}</em>{:else if n.t === 'link'}<a
        href={n.href}
        target="_blank"
        rel="noopener noreferrer"
      >
        {@render inline(n.c)}
      </a>{/if}
  {/each}
{/snippet}

<div class="md">
  {#each blocks as b, i (i)}
    {#if b.t === 'h'}
      <svelte:element this={level(b.level)} class="mh mh-{b.level}">{@render inline(b.c)}</svelte:element>
    {:else if b.t === 'p'}
      <p>{@render inline(b.c)}</p>
    {:else if b.t === 'code'}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex (scrollable region must be keyboard-reachable) -->
      <pre tabindex="0"><code>{b.v}</code></pre>
    {:else if b.t === 'ul'}
      <ul>
        {#each b.items as it, j (j)}<li>{@render inline(it)}</li>{/each}
      </ul>
    {:else if b.t === 'ol'}
      <ol>
        {#each b.items as it, j (j)}<li>{@render inline(it)}</li>{/each}
      </ol>
    {:else if b.t === 'quote'}
      <blockquote>{@render inline(b.c)}</blockquote>
    {:else if b.t === 'hr'}
      <hr />
    {:else if b.t === 'table'}
      <div class="tw">
        <table>
          <thead>
            <tr>
              {#each b.head as c, j (j)}<th>{@render inline(c)}</th>{/each}
            </tr>
          </thead>
          <tbody>
            {#each b.rows as r, j (j)}<tr>
                {#each r as c, k (k)}<td>{@render inline(c)}</td>{/each}
              </tr>{/each}
          </tbody>
        </table>
      </div>
    {/if}
  {/each}
</div>

<style>
  .md {
    font-size: var(--text-sm);
    line-height: 1.6;
    color: var(--c-ink-2);
    max-width: 78ch;
    overflow-wrap: anywhere;
  }
  .md > :global(* + *) {
    margin-top: 0.75em;
  }
  .mh {
    color: var(--c-ink);
    margin-top: 1.3em;
    font-size: var(--text-md);
  }
  .mh-1 {
    font-size: var(--text-xl);
  }
  .mh-2 {
    font-size: var(--text-lg);
  }
  .md > .mh:first-child {
    margin-top: 0;
  }
  p {
    margin: 0;
  }
  ul,
  ol {
    margin: 0;
    padding-left: 1.4em;
  }
  li + li {
    margin-top: 0.25em;
  }
  code {
    padding: 1px 5px;
    border-radius: 4px;
    background: var(--c-sunken);
    font-size: 0.82em;
  }
  pre {
    margin: 0;
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    background: var(--c-sunken);
    border: 1px solid var(--c-line);
    overflow-x: auto;
    font-size: 0.8rem;
  }
  pre code {
    padding: 0;
    background: none;
  }
  blockquote {
    margin: 0;
    padding-left: var(--s-3);
    border-left: 3px solid var(--c-line-strong);
    color: var(--c-muted);
  }
  hr {
    margin: 1em 0;
  }
  .tw {
    overflow-x: auto;
  }
  table {
    border-collapse: collapse;
    font-size: var(--text-xs);
  }
  th,
  td {
    padding: 5px 9px;
    border: 1px solid var(--c-line);
    text-align: left;
  }
  th {
    background: var(--c-raised);
  }
</style>
