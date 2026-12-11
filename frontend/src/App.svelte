<script lang="ts">
  import { onMount } from 'svelte';
  import AppShell from './layouts/AppShell.svelte';
  import AuthScreen from './pages/AuthScreen.svelte';
  import Dashboard from './pages/Dashboard.svelte';
  import Inventory from './pages/Inventory.svelte';
  import IntegrationPage from './pages/Integration.svelte';
  import Install from './pages/Install.svelte';
  import Updates from './pages/Updates.svelte';
  import Notifications from './pages/Notifications.svelte';
  import Tools from './pages/Tools.svelte';
  import Projects from './pages/Projects.svelte';
  import HistoryPage from './pages/History.svelte';
  import Settings from './pages/Settings.svelte';
  import NotFound from './pages/NotFound.svelte';
  import Spinner from './lib/ds/Spinner.svelte';
  import { router, interceptLinks } from './lib/state/router.svelte';
  import { app, trackCounts } from './lib/state/app.svelte';
  import { live } from './lib/state/live.svelte';
  import { toasts } from './lib/state/toasts.svelte';
  import { theme } from './lib/state/theme.svelte';
  import { i18n, t } from './lib/i18n/index.svelte';
  import { notificationTitle, notificationBody, notificationRoute } from './lib/utils/notifications';
  import { registerServiceWorker } from './lib/push';
  import { api } from './lib/api/client';
  import type { HubSettings } from './lib/api/types';

  let ready = $state(false);

  onMount(() => {
    theme.apply();
    i18n.setLocale(i18n.locale);
    (async () => {
      await app.loadMeta();
      ready = true;
      if (app.needsAuth) return;
      live.connect();
      // Keep the service worker registered so pushes keep arriving.
      if ('serviceWorker' in navigator && Notification?.permission === 'granted') registerServiceWorker();
      // Optional "check on open" (Settings → Updates).
      try {
        const s = await api.get<HubSettings>('/settings');
        const last = Number(localStorage.getItem('ginhub.lastOpenCheck') ?? 0);
        if (s.check_on_open && Date.now() - last > s.check_on_open_min_minutes * 60_000) {
          localStorage.setItem('ginhub.lastOpenCheck', String(Date.now()));
          await api.post('/updates/check', {});
        }
      } catch {
        /* optional */
      }
    })();

    // Navigation requested by the service worker (click on an OS notification).
    const onMessage = (e: MessageEvent) => {
      if (e.data?.type === 'navigate' && typeof e.data.url === 'string') router.navigate(e.data.url);
      if (e.data?.type === 'push') live.notifications++;
    };
    navigator.serviceWorker?.addEventListener('message', onMessage);

    const off = live.on((e) => {
      const n = live.newNotification(e);
      if (n && (n.priority === 'high' || n.priority === 'critical' || router.route.name !== 'notifications')) {
        const route = notificationRoute(n);
        toasts.push({
          kind: n.priority === 'critical' || n.priority === 'high' ? 'warning' : 'info',
          title: notificationTitle(n),
          body: notificationBody(n),
          action: route ? { label: t('notifications.open'), href: route } : undefined,
        });
      }
    });
    return () => {
      off();
      navigator.serviceWorker?.removeEventListener('message', onMessage);
    };
  });

  trackCounts();

  // Document title reflects the page and unread count.
  $effect(() => {
    const name = router.route.name;
    const page =
      name === 'integration' ? t('nav.inventory') : name === 'not_found' ? t('notfound.title') : t(`nav.${name}`);
    document.title = `${app.unread ? `(${app.unread}) ` : ''}${page} — GinHub`;
  });

  // Move focus to the main region after client-side navigation (screen readers).
  let firstRender = true;
  $effect(() => {
    void router.path;
    if (firstRender) {
      firstRender = false;
      return;
    }
    queueMicrotask(() => document.getElementById('main')?.focus({ preventScroll: true }));
  });
</script>

<svelte:document onclick={interceptLinks} />

{#if !ready}
  <div class="boot" aria-busy="true"><Spinner size={22} label={t('common.loading')} /></div>
{:else if app.needsAuth}
  <AuthScreen />
{:else}
  <AppShell>
    {#key router.route.name === 'integration' ? `integration:${router.route.params.id}` : router.route.name}
      {#if router.route.name === 'dashboard'}<Dashboard />
      {:else if router.route.name === 'inventory'}<Inventory />
      {:else if router.route.name === 'integration'}<IntegrationPage id={router.route.params.id} />
      {:else if router.route.name === 'install'}<Install />
      {:else if router.route.name === 'updates'}<Updates />
      {:else if router.route.name === 'notifications'}<Notifications />
      {:else if router.route.name === 'tools'}<Tools />
      {:else if router.route.name === 'projects'}<Projects />
      {:else if router.route.name === 'history'}<HistoryPage />
      {:else if router.route.name === 'settings'}<Settings />
      {:else}<NotFound />{/if}
    {/key}
  </AppShell>
{/if}

<style>
  .boot {
    min-height: 100dvh;
    display: grid;
    place-items: center;
    color: var(--c-muted);
  }
</style>
