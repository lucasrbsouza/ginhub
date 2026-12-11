<script lang="ts">
  interface Props {
    value?: number | null;
    max?: number;
    label: string;
    tone?: 'accent' | 'ok' | 'danger' | 'warn';
    size?: 'sm' | 'md';
  }
  let { value = null, max = 100, label, tone = 'accent', size = 'md' }: Props = $props();
  const pct = $derived(value == null ? null : Math.max(0, Math.min(100, (value / max) * 100)));
</script>

<div
  class="track size-{size}"
  role="progressbar"
  aria-label={label}
  aria-valuemin={0}
  aria-valuemax={max}
  aria-valuenow={value ?? undefined}
  aria-busy={value == null || undefined}
>
  <div
    class="bar tone-{tone}"
    class:indeterminate={pct == null}
    style:width={pct == null ? undefined : `${pct}%`}
  ></div>
</div>

<style>
  .track {
    position: relative;
    width: 100%;
    height: 6px;
    border-radius: var(--radius-pill);
    background: var(--c-sunken);
    overflow: hidden;
  }
  .size-sm {
    height: 4px;
  }
  .bar {
    height: 100%;
    border-radius: inherit;
    transition: width var(--dur-slow) var(--ease-out);
  }
  .tone-accent {
    background: var(--c-accent);
  }
  .tone-ok {
    background: var(--c-ok);
  }
  .tone-danger {
    background: var(--c-danger);
  }
  .tone-warn {
    background: var(--c-warn);
  }
  .indeterminate {
    width: 35%;
    animation: slide 1.2s var(--ease-out) infinite;
  }
  @keyframes slide {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(300%);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .indeterminate {
      animation: none !important;
      width: 100%;
      opacity: 0.4;
    }
  }
</style>
