<script lang="ts">
  import { X, CircleCheck, CircleAlert, Info, TriangleAlert } from '@lucide/svelte';
  import { toasts } from '../state/toasts.svelte';
  import { t } from '../i18n/index.svelte';

  const icons = { success: CircleCheck, error: CircleAlert, info: Info, warning: TriangleAlert };
</script>

<div class="region" aria-live="polite" aria-relevant="additions" role="region" aria-label={t('toasts.region')}>
  {#each toasts.items as toast (toast.id)}
    {@const Icon = icons[toast.kind]}
    <div
      class="toast kind-{toast.kind}"
      role={toast.kind === 'error' ? 'alert' : 'status'}
      onmouseenter={() => toasts.pause(toast.id)}
      onmouseleave={() => toasts.schedule(toast.id, 2500)}
      onfocusin={() => toasts.pause(toast.id)}
    >
      <span class="icon" aria-hidden="true"><Icon size={18} /></span>
      <div class="text">
        <p class="title">{toast.title}</p>
        {#if toast.body}<p class="body">{toast.body}</p>{/if}
        {#if toast.action}<a class="action" href={toast.action.href} onclick={() => toasts.dismiss(toast.id)}>
            {toast.action.label}
          </a>{/if}
      </div>
      <button type="button" class="close" aria-label={t('common.dismiss')} onclick={() => toasts.dismiss(toast.id)}>
        <X size={15} aria-hidden="true" />
      </button>
    </div>
  {/each}
</div>

<style>
  .region {
    position: fixed;
    right: var(--s-4);
    bottom: var(--s-4);
    z-index: var(--z-toast);
    display: flex;
    flex-direction: column;
    gap: var(--s-2);
    width: min(380px, calc(100vw - 2 * var(--s-4)));
    pointer-events: none;
  }
  .toast {
    pointer-events: auto;
    display: flex;
    gap: var(--s-3);
    align-items: flex-start;
    padding: var(--s-3) var(--s-3) var(--s-3) var(--s-4);
    background: var(--c-surface);
    border: 1px solid var(--c-line);
    border-radius: var(--radius-md);
    box-shadow: var(--shadow-pop);
    animation: in var(--dur-med) var(--ease-out);
  }
  .icon {
    flex: none;
    margin-top: 1px;
  }
  .kind-success .icon {
    color: var(--c-ok);
  }
  .kind-error .icon {
    color: var(--c-danger);
  }
  .kind-info .icon {
    color: var(--c-accent);
  }
  .kind-warning .icon {
    color: var(--c-warn);
  }
  .text {
    flex: 1;
    min-width: 0;
  }
  .title {
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
    line-height: 1.35;
  }
  .body {
    margin-top: 2px;
    font-size: var(--text-xs);
    color: var(--c-muted);
    overflow-wrap: anywhere;
  }
  .action {
    display: inline-block;
    margin-top: 6px;
    font-size: var(--text-xs);
    font-weight: var(--weight-semibold);
  }
  .close {
    flex: none;
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border: 0;
    border-radius: var(--radius-xs);
    background: none;
    color: var(--c-muted);
  }
  .close:hover {
    background: var(--c-sunken);
    color: var(--c-ink);
  }
  @keyframes in {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
  }
  @media (max-width: 640px) {
    .region {
      right: var(--s-3);
      left: var(--s-3);
      bottom: calc(var(--s-3) + env(safe-area-inset-bottom));
      width: auto;
    }
  }
</style>
