<script lang="ts">
  import { BellRing, BellOff, Send, Trash2, Pencil, Check, X, MonitorSmartphone } from '@lucide/svelte';
  import { onMount } from 'svelte';
  import { api } from '../api/client';
  import type { PushSubscription as Sub } from '../api/types';
  import Button from '../ds/Button.svelte';
  import IconButton from '../ds/IconButton.svelte';
  import Switch from '../ds/Switch.svelte';
  import Input from '../ds/Input.svelte';
  import Badge from '../ds/Badge.svelte';
  import Callout from '../ds/Callout.svelte';
  import Skeleton from '../ds/Skeleton.svelte';
  import ErrorState from '../ds/ErrorState.svelte';
  import DateValue from './DateValue.svelte';
  import { Resource } from '../utils/resource.svelte';
  import { app } from '../state/app.svelte';
  import { toasts } from '../state/toasts.svelte';
  import { t } from '../i18n/index.svelte';
  import { errorMessage } from '../utils/errors';
  import { disablePush, enablePush, permission, pushSupport, registeredId } from '../push';

  const support = pushSupport();
  let perm = $state(permission());
  let thisId = $state<string | null>(null);
  let busy = $state(false);

  const subs = new Resource((s) => api.get<{ items: Sub[] }>('/push/subscriptions', undefined, s));
  async function refresh() {
    subs.reload();
    perm = permission();
    thisId = support.supported ? await registeredId().catch(() => null) : null;
  }
  onMount(refresh);

  async function enable() {
    if (!app.meta?.vapid_public_key) return;
    busy = true;
    try {
      thisId = await enablePush(app.meta.vapid_public_key);
      toasts.success(t('push.enabled'), t('push.enabled_body'));
      await refresh();
    } catch (e) {
      const code = e instanceof Error ? e.message : '';
      perm = permission();
      if (code === 'permission_denied') toasts.error(t('push.denied_title'), t('push.denied_body'));
      else if (code === 'permission_dismissed') toasts.info(t('push.dismissed'));
      else toasts.error(t('push.enable_failed'), errorMessage(e));
    } finally {
      busy = false;
    }
  }

  async function disable() {
    busy = true;
    try {
      await disablePush();
      thisId = null;
      toasts.success(t('push.disabled'));
      await refresh();
    } catch (e) {
      toasts.error(t('push.disable_failed'), errorMessage(e));
    } finally {
      busy = false;
    }
  }

  async function test(id?: string) {
    try {
      await api.post('/push/test', id ? { subscription_id: id } : {});
      toasts.info(t('push.test_sent'), t('push.test_sent_body'));
      setTimeout(() => subs.reload(), 3000);
    } catch (e) {
      toasts.error(t('push.test_failed'), errorMessage(e));
    }
  }

  async function setEnabled(s: Sub, enabled: boolean) {
    try {
      await api.patch(`/push/subscriptions/${s.id}`, { enabled });
      subs.reload();
    } catch (e) {
      toasts.error(t('push.update_failed'), errorMessage(e));
    }
  }

  let editing = $state<string | null>(null);
  let label = $state('');
  async function rename(s: Sub) {
    try {
      await api.patch(`/push/subscriptions/${s.id}`, { label: label.trim() });
      editing = null;
      subs.reload();
    } catch (e) {
      toasts.error(t('push.update_failed'), errorMessage(e));
    }
  }

  async function remove(s: Sub) {
    try {
      if (s.id === thisId) await disablePush();
      else await api.del(`/push/subscriptions/${s.id}`);
      if (s.id === thisId) thisId = null;
      subs.reload();
    } catch (e) {
      toasts.error(t('push.update_failed'), errorMessage(e));
    }
  }
</script>

<div class="push">
  <p class="intro">{t('push.intro')}</p>

  {#if !support.supported}
    <Callout tone="warn" title={t('push.unsupported_title')}>
      <p>{t(`push.unsupported.${support.reason}`)}</p>
    </Callout>
  {:else if perm === 'denied'}
    <Callout tone="warn" title={t('push.denied_title')}><p>{t('push.denied_body')}</p></Callout>
  {:else}
    <div class="this">
      <span class="ico" aria-hidden="true">
        {#if thisId}<BellRing size={20} />{:else}<BellOff size={20} />{/if}
      </span>
      <div class="this-text">
        <strong>{thisId ? t('push.this_on') : t('push.this_off')}</strong>
        <span class="muted small">{thisId ? t('push.this_on_body') : t('push.this_off_body')}</span>
      </div>
      {#if thisId}
        <Button icon={Send} onclick={() => test(thisId ?? undefined)}>{t('push.test')}</Button>
        <Button variant="ghost" loading={busy} onclick={disable}>{t('push.disable')}</Button>
      {:else}
        <Button variant="primary" icon={BellRing} loading={busy} onclick={enable}>{t('push.enable')}</Button>
      {/if}
    </div>
  {/if}

  <details class="limits">
    <summary>{t('push.limits_title')}</summary>
    <ul>
      <li>{t('push.limits.permission')}</li>
      <li>{t('push.limits.browser')}</li>
      <li>{t('push.limits.closed')}</li>
      <li>{t('push.limits.network')}</li>
      <li>{t('push.limits.secure')}</li>
      <li>{t('push.limits.os')}</li>
    </ul>
  </details>

  <h3>{t('push.devices')}</h3>
  {#if subs.error && !subs.data}
    <ErrorState compact error={subs.error} onretry={() => subs.reload()} />
  {:else if !subs.data}
    <Skeleton lines={2} />
  {:else if subs.data.items.length === 0}
    <p class="muted small">{t('push.no_devices')}</p>
  {:else}
    <ul class="devices">
      {#each subs.data.items as s (s.id)}
        <li>
          <MonitorSmartphone size={18} aria-hidden="true" class="dev-ico" />
          <div class="dev-main">
            {#if editing === s.id}
              <form class="rename" onsubmit={(e) => (e.preventDefault(), rename(s))}>
                <Input size="sm" bind:value={label} aria-label={t('push.device_name')} />
                <IconButton size="sm" type="submit" icon={Check} label={t('common.save')} />
                <IconButton size="sm" icon={X} label={t('common.cancel')} onclick={() => (editing = null)} />
              </form>
            {:else}
              <span class="dev-name">
                {s.label ?? s.endpoint_host}
                {#if s.id === thisId}<Badge tone="accent">{t('push.this_browser')}</Badge>{/if}
                {#if s.failure_count > 0}<Badge tone="warn">
                    {t('push.failures', { count: s.failure_count })}
                  </Badge>{/if}
              </span>
            {/if}
            <span class="muted small">
              {s.endpoint_host} · {t('push.added')}
              <DateValue iso={s.created_at} />
              {#if s.last_success_at}· {t('push.last_ok')} <DateValue iso={s.last_success_at} />{/if}
            </span>
          </div>
          <div class="dev-actions">
            <Switch
              checked={s.enabled}
              label={t('push.device_enabled', { name: s.label ?? s.endpoint_host })}
              hideLabel
              onchange={(v) => setEnabled(s, v)}
            />
            <IconButton size="sm" icon={Send} label={t('push.test')} disabled={!s.enabled} onclick={() => test(s.id)} />
            <IconButton
              size="sm"
              icon={Pencil}
              label={t('push.rename')}
              onclick={() => ((editing = s.id), (label = s.label ?? ''))}
            />
            <IconButton size="sm" icon={Trash2} tone="danger" label={t('push.remove')} onclick={() => remove(s)} />
          </div>
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .push {
    display: flex;
    flex-direction: column;
    gap: var(--s-4);
  }
  .intro {
    font-size: var(--text-sm);
    color: var(--c-ink-2);
    max-width: 80ch;
  }
  .this {
    display: flex;
    gap: var(--s-3);
    align-items: center;
    flex-wrap: wrap;
    padding: var(--s-4);
    border: 1px solid var(--c-line);
    border-radius: var(--radius-md);
    background: var(--c-raised);
  }
  .ico {
    color: var(--c-accent);
    display: grid;
  }
  .this-text {
    flex: 1;
    min-width: 200px;
    display: flex;
    flex-direction: column;
    font-size: var(--text-sm);
  }
  .small {
    font-size: var(--text-xs);
  }
  .limits summary {
    cursor: pointer;
    font-size: var(--text-sm);
    color: var(--c-ink-2);
  }
  .limits ul {
    margin: var(--s-2) 0 0;
    padding-left: 1.1em;
    font-size: var(--text-sm);
    color: var(--c-ink-2);
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-width: 80ch;
  }
  h3 {
    font-size: var(--text-md);
  }
  .devices {
    list-style: none;
    margin: 0;
    padding: 0;
    border: 1px solid var(--c-line);
    border-radius: var(--radius-md);
  }
  .devices li {
    display: flex;
    gap: var(--s-3);
    align-items: center;
    padding: var(--s-3) var(--s-4);
    flex-wrap: wrap;
  }
  .devices li + li {
    border-top: 1px solid var(--c-line);
  }
  .devices :global(.dev-ico) {
    color: var(--c-muted);
    flex: none;
  }
  .dev-main {
    flex: 1;
    min-width: 200px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .dev-name {
    display: flex;
    gap: var(--s-2);
    align-items: center;
    flex-wrap: wrap;
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
  }
  .dev-actions {
    display: flex;
    gap: 2px;
    align-items: center;
  }
  .rename {
    display: flex;
    gap: 4px;
    align-items: center;
  }
</style>
