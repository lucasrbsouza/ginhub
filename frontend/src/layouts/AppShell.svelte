<script lang="ts">
  import type { Snippet } from 'svelte';
  import { WifiOff, X } from '@lucide/svelte';
  import Sidebar from './Sidebar.svelte';
  import Topbar from './Topbar.svelte';
  import Toasts from '../lib/ds/Toasts.svelte';
  import { app } from '../lib/state/app.svelte';
  import { live } from '../lib/state/live.svelte';
  import { router } from '../lib/state/router.svelte';
  import { t } from '../lib/i18n/index.svelte';

  let { children }: { children: Snippet } = $props();
  let drawer: HTMLDialogElement | undefined = $state();

  function openNav() {
    app.mobileNavOpen = true;
    drawer?.showModal();
  }
  function closeNav() {
    app.mobileNavOpen = false;
    drawer?.close();
  }

  // Close the mobile navigation after navigating.
  $effect(() => {
    void router.path;
    if (drawer?.open) closeNav();
  });

  const disconnected = $derived(app.backendDown || live.state === 'offline' || live.state === 'reconnecting');
</script>

<a class="skip-link" href="#main">{t('nav.skip')}</a>

<div class="shell" class:collapsed={app.sidebarCollapsed}>
  <aside class="side">
    <Sidebar />
  </aside>

  <dialog
    class="nav-drawer"
    bind:this={drawer}
    aria-label={t('nav.label')}
    onclose={() => (app.mobileNavOpen = false)}
    onclick={(e) => {
      if (e.target === drawer) closeNav();
    }}
  >
    <div class="drawer-panel">
      <button type="button" class="drawer-close" aria-label={t('common.close')} onclick={closeNav}>
        <X size={18} aria-hidden="true" />
      </button>
      <Sidebar mobile onnavigate={closeNav} />
    </div>
  </dialog>

  <div class="main-col">
    <Topbar onmenu={openNav} />
    {#if !app.online}
      <div class="banner" role="status"><WifiOff size={16} aria-hidden="true" />{t('connection.browser_offline')}</div>
    {:else if disconnected}
      <div class="banner" role="status"><WifiOff size={16} aria-hidden="true" />{t('connection.server_lost')}</div>
    {/if}
    <main id="main" tabindex="-1">
      {@render children()}
    </main>
  </div>
</div>

<Toasts />

<style>
  .shell {
    display: grid;
    grid-template-columns: var(--sidebar-w) minmax(0, 1fr);
    min-height: 100dvh;
    transition: grid-template-columns var(--dur-med) var(--ease-out);
  }
  .shell.collapsed {
    grid-template-columns: var(--sidebar-w-collapsed) minmax(0, 1fr);
  }
  .side {
    position: sticky;
    top: 0;
    height: 100dvh;
    border-right: 1px solid var(--c-line);
    background: var(--c-canvas);
  }
  .main-col {
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  main {
    flex: 1;
    width: 100%;
    max-width: var(--content-max);
    margin: 0 auto;
    padding: var(--s-8) var(--s-8) var(--s-16);
  }
  main:focus {
    outline: none;
  }
  .banner {
    display: flex;
    align-items: center;
    gap: var(--s-2);
    padding: var(--s-2) var(--s-6);
    background: var(--c-warn-soft);
    color: var(--c-warn);
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
    border-bottom: 1px solid color-mix(in srgb, var(--c-warn) 30%, transparent);
  }

  .nav-drawer {
    padding: 0;
    margin: 0;
    border: 0;
    width: min(300px, 86vw);
    max-width: none;
    height: 100dvh;
    max-height: 100dvh;
    background: var(--c-canvas);
    color: var(--c-ink);
  }
  .nav-drawer::backdrop {
    background: var(--scrim);
  }
  .nav-drawer[open] .drawer-panel {
    animation: slide-in var(--dur-slow) var(--ease-out);
  }
  .drawer-panel {
    position: relative;
    height: 100%;
    border-right: 1px solid var(--c-line);
  }
  .drawer-close {
    position: absolute;
    top: 14px;
    right: 10px;
    z-index: 1;
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--c-muted);
  }
  @keyframes slide-in {
    from {
      transform: translateX(-24px);
      opacity: 0;
    }
  }

  @media (min-width: 1800px) {
    main {
      max-width: 1600px;
    }
  }
  @media (max-width: 1024px) {
    .shell,
    .shell.collapsed {
      grid-template-columns: minmax(0, 1fr);
    }
    .side {
      display: none;
    }
    main {
      padding: var(--s-6) var(--s-5) var(--s-12);
    }
  }
  @media (max-width: 640px) {
    main {
      padding: var(--s-5) var(--s-4) var(--s-12);
    }
    .banner {
      padding: var(--s-2) var(--s-4);
    }
  }
</style>
