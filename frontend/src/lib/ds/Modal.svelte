<script lang="ts">
  import type { Snippet } from 'svelte';
  import { X } from '@lucide/svelte';
  import { t } from '../i18n/index.svelte';

  interface Props {
    open?: boolean;
    title: string;
    description?: string;
    size?: 'sm' | 'md' | 'lg' | 'xl';
    variant?: 'modal' | 'drawer';
    dismissible?: boolean;
    onclose?: () => void;
    children: Snippet;
    footer?: Snippet;
  }

  let {
    open = $bindable(false),
    title,
    description,
    size = 'md',
    variant = 'modal',
    dismissible = true,
    onclose,
    children,
    footer,
  }: Props = $props();

  let dialog: HTMLDialogElement | undefined = $state();
  const titleId = `dlg-${Math.random().toString(36).slice(2, 8)}`;

  $effect(() => {
    if (!dialog) return;
    if (open && !dialog.open) dialog.showModal();
    else if (!open && dialog.open) dialog.close();
  });

  function close() {
    if (!dismissible) return;
    open = false;
    onclose?.();
  }

  function oncancel(e: Event) {
    e.preventDefault();
    close();
  }

  function onclick(e: MouseEvent) {
    // Click on the backdrop (outside the panel) closes.
    if (e.target === dialog) close();
  }
</script>

<dialog
  bind:this={dialog}
  class="dlg dlg-{variant} dlg-{size}"
  aria-labelledby={titleId}
  {oncancel}
  {onclick}
  onclose={() => {
    if (open) {
      open = false;
      onclose?.();
    }
  }}
>
  {#if open}
    <div class="panel">
      <header class="head">
        <div class="titles">
          <h2 id={titleId}>{title}</h2>
          {#if description}<p class="desc">{description}</p>{/if}
        </div>
        {#if dismissible}
          <button type="button" class="close" aria-label={t('common.close')} onclick={close}>
            <X size={18} aria-hidden="true" />
          </button>
        {/if}
      </header>
      <div class="body">
        {@render children()}
      </div>
      {#if footer}
        <footer class="foot">{@render footer()}</footer>
      {/if}
    </div>
  {/if}
</dialog>

<style>
  .dlg {
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--c-ink);
    max-width: calc(100vw - 32px);
    max-height: calc(100dvh - 32px);
    overflow: visible;
  }
  .dlg::backdrop {
    background: var(--scrim);
    animation: fade var(--dur-med) var(--ease-out);
  }
  .panel {
    display: flex;
    flex-direction: column;
    max-height: calc(100dvh - 32px);
    background: var(--c-surface);
    border: 1px solid var(--c-line);
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-pop);
    overflow: hidden;
  }
  .dlg-modal[open] .panel {
    animation: rise var(--dur-med) var(--ease-out);
  }
  .dlg-sm {
    width: 440px;
  }
  .dlg-md {
    width: 600px;
  }
  .dlg-lg {
    width: 820px;
  }
  .dlg-xl {
    width: 1080px;
  }

  .dlg-drawer {
    margin: 0 0 0 auto;
    height: 100dvh;
    max-height: 100dvh;
    max-width: 100vw;
  }
  .dlg-drawer .panel {
    height: 100dvh;
    max-height: 100dvh;
    border-radius: 0;
    border-width: 0 0 0 1px;
  }
  .dlg-drawer[open] .panel {
    animation: slide var(--dur-slow) var(--ease-out);
  }
  .dlg-drawer.dlg-md {
    width: 520px;
  }
  .dlg-drawer.dlg-lg {
    width: 720px;
  }

  .head {
    display: flex;
    align-items: flex-start;
    gap: var(--s-3);
    padding: var(--s-5) var(--s-6) var(--s-4);
    border-bottom: 1px solid var(--c-line);
  }
  .titles {
    flex: 1;
    min-width: 0;
  }
  h2 {
    font-size: var(--text-xl);
  }
  .desc {
    margin-top: 4px;
    color: var(--c-muted);
    font-size: var(--text-sm);
  }
  .close {
    flex: none;
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    margin: -4px -8px 0 0;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--c-muted);
  }
  .close:hover {
    background: var(--c-sunken);
    color: var(--c-ink);
  }
  .body {
    padding: var(--s-5) var(--s-6);
    overflow-y: auto;
    overscroll-behavior: contain;
    flex: 1;
    min-height: 0;
  }
  .foot {
    display: flex;
    justify-content: flex-end;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--s-2);
    padding: var(--s-4) var(--s-6);
    border-top: 1px solid var(--c-line);
    background: var(--c-raised);
  }

  @media (max-width: 640px) {
    .dlg-modal {
      margin: auto 0 0;
      width: 100vw;
      max-width: 100vw;
      max-height: 92dvh;
    }
    .dlg-modal .panel {
      max-height: 92dvh;
      border-radius: var(--radius-lg) var(--radius-lg) 0 0;
      border-width: 1px 0 0;
    }
    .dlg-modal[open] .panel {
      animation: up var(--dur-slow) var(--ease-out);
    }
    .head,
    .body {
      padding-left: var(--s-4);
      padding-right: var(--s-4);
    }
    .foot {
      padding: var(--s-3) var(--s-4) calc(var(--s-3) + env(safe-area-inset-bottom));
    }
    .foot :global(.btn) {
      flex: 1;
    }
  }

  @keyframes fade {
    from {
      opacity: 0;
    }
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(8px) scale(0.985);
    }
  }
  @keyframes slide {
    from {
      transform: translateX(24px);
      opacity: 0;
    }
  }
  @keyframes up {
    from {
      transform: translateY(40px);
      opacity: 0;
    }
  }
</style>
