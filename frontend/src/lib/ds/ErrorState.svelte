<script lang="ts">
  import { CircleAlert, WifiOff, Lock } from '@lucide/svelte';
  import Button from './Button.svelte';
  import { ApiError } from '../api/client';
  import { t } from '../i18n/index.svelte';
  import { errorMessage } from '../utils/errors';

  interface Props {
    error: unknown;
    title?: string;
    onretry?: () => void;
    compact?: boolean;
  }
  let { error, title, onretry, compact = false }: Props = $props();
  const api = $derived(error instanceof ApiError ? error : null);
  const Icon = $derived(api?.isNetwork ? WifiOff : api?.status === 401 || api?.status === 403 ? Lock : CircleAlert);
  const heading = $derived(
    title ??
      (api?.isNetwork
        ? t('errors.offline_title')
        : api?.status === 401 || api?.status === 403
          ? t('errors.forbidden_title')
          : api?.status === 404
            ? t('errors.not_found_title')
            : t('errors.generic_title')),
  );
</script>

<div class="err" class:compact role="alert">
  <span class="icon" aria-hidden="true"><Icon size={20} /></span>
  <div class="text">
    <h3>{heading}</h3>
    <p>{errorMessage(error)}</p>
    {#if onretry}
      <div class="actions"><Button size="sm" onclick={onretry}>{t('common.retry')}</Button></div>
    {/if}
  </div>
</div>

<style>
  .err {
    display: flex;
    gap: var(--s-3);
    padding: var(--s-6);
    border: 1px solid color-mix(in srgb, var(--c-danger) 30%, var(--c-line));
    border-radius: var(--radius-md);
    background: var(--c-danger-soft);
    max-width: 72ch;
  }
  .compact {
    padding: var(--s-3) var(--s-4);
  }
  .icon {
    color: var(--c-danger);
    flex: none;
    margin-top: 2px;
  }
  .text {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  h3 {
    font-size: var(--text-md);
  }
  p {
    font-size: var(--text-sm);
    color: var(--c-ink-2);
    overflow-wrap: anywhere;
  }
  .actions {
    margin-top: var(--s-2);
  }
</style>
