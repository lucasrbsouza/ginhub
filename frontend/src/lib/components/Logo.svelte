<script lang="ts">
  let { compact = false }: { compact?: boolean } = $props();
</script>

<span class="logo" class:compact>
  <svg viewBox="0 0 32 32" width="28" height="28" aria-hidden="true">
    <rect width="32" height="32" rx="8" class="bg" />
    <circle cx="16" cy="9.5" r="4" class="berry" />
    <circle cx="9.5" cy="16" r="4" class="berry" />
    <circle cx="22.5" cy="16" r="4" class="berry" />
    <circle cx="16" cy="22.5" r="4" class="berry" />
  </svg>
  {#if !compact}<span class="word">GinHub</span>{/if}
</span>

<style>
  .logo {
    display: inline-flex;
    align-items: center;
    gap: 10px;
    color: var(--c-ink);
  }
  .bg {
    fill: var(--c-accent);
  }
  .berry {
    fill: var(--c-canvas);
  }
  :global([data-theme='dark']) .berry {
    fill: var(--c-accent-ink);
  }
  .word {
    font-size: 1.125rem;
    font-weight: var(--weight-bold);
    letter-spacing: -0.01em;
  }
</style>
