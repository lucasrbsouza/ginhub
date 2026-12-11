<script lang="ts">
  let {
    width = '100%',
    height = '14px',
    lines = 1,
    radius = '4px',
  }: { width?: string; height?: string; lines?: number; radius?: string } = $props();
</script>

<span class="sk-group" aria-hidden="true">
  {#each Array(lines) as _, i (i)}
    <span
      class="sk"
      style:width={lines > 1 && i === lines - 1 ? '62%' : width}
      style:height
      style:border-radius={radius}
    ></span>
  {/each}
</span>

<style>
  .sk-group {
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: 100%;
  }
  .sk {
    display: block;
    background: linear-gradient(90deg, var(--c-sunken) 0%, var(--c-raised) 50%, var(--c-sunken) 100%);
    background-size: 200% 100%;
    animation: shimmer 1.4s ease-in-out infinite;
  }
  @keyframes shimmer {
    from {
      background-position: 100% 0;
    }
    to {
      background-position: -100% 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .sk {
      animation: none !important;
      background: var(--c-sunken);
    }
  }
</style>
