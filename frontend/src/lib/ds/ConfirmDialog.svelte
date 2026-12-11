<script lang="ts">
  import type { Snippet } from 'svelte';
  import Modal from './Modal.svelte';
  import Button from './Button.svelte';
  import { t } from '../i18n/index.svelte';

  interface Props {
    open?: boolean;
    title: string;
    message?: string;
    confirmLabel: string;
    tone?: 'primary' | 'danger';
    busy?: boolean;
    onconfirm: () => void | Promise<void>;
    oncancel?: () => void;
    children?: Snippet;
  }

  let {
    open = $bindable(false),
    title,
    message,
    confirmLabel,
    tone = 'primary',
    busy = false,
    onconfirm,
    oncancel,
    children,
  }: Props = $props();
</script>

<Modal bind:open {title} size="sm" onclose={oncancel}>
  {#if message}<p>{message}</p>{/if}
  {@render children?.()}
  {#snippet footer()}
    <Button
      variant="ghost"
      onclick={() => {
        open = false;
        oncancel?.();
      }}
    >
      {t('common.cancel')}
    </Button>
    <Button variant={tone === 'danger' ? 'danger' : 'primary'} loading={busy} onclick={() => onconfirm()}>
      {confirmLabel}
    </Button>
  {/snippet}
</Modal>
