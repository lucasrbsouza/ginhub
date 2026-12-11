<script lang="ts">
  import {
    LayoutDashboard,
    Boxes,
    ArrowUpCircle,
    Bell,
    Wrench,
    FolderGit2,
    History,
    Settings,
    Download,
    PanelLeftClose,
    PanelLeftOpen,
  } from '@lucide/svelte';
  import type { LucideIcon } from '@lucide/svelte';
  import Logo from '../lib/components/Logo.svelte';
  import { router, type RouteName } from '../lib/state/router.svelte';
  import { app } from '../lib/state/app.svelte';
  import { live } from '../lib/state/live.svelte';
  import { i18n, t } from '../lib/i18n/index.svelte';

  let { mobile = false, onnavigate }: { mobile?: boolean; onnavigate?: () => void } = $props();

  interface NavItem {
    route: RouteName;
    href: string;
    icon: LucideIcon;
    label: string;
    count?: number;
    tone?: 'accent' | 'warn' | 'danger';
  }

  const primary = $derived<NavItem[]>([
    { route: 'dashboard', href: '/', icon: LayoutDashboard, label: t('nav.dashboard') },
    {
      route: 'inventory',
      href: '/inventory',
      icon: Boxes,
      label: t('nav.inventory'),
      count: app.problems || undefined,
      tone: 'danger',
    },
    {
      route: 'updates',
      href: '/updates',
      icon: ArrowUpCircle,
      label: t('nav.updates'),
      count: app.updates || undefined,
      tone: 'warn',
    },
    {
      route: 'notifications',
      href: '/notifications',
      icon: Bell,
      label: t('nav.notifications'),
      count: app.unread || undefined,
      tone: 'accent',
    },
    { route: 'install', href: '/install', icon: Download, label: t('nav.install') },
  ]);
  const secondary = $derived<NavItem[]>([
    { route: 'tools', href: '/tools', icon: Wrench, label: t('nav.tools') },
    { route: 'projects', href: '/projects', icon: FolderGit2, label: t('nav.projects') },
    { route: 'history', href: '/history', icon: History, label: t('nav.history') },
    { route: 'settings', href: '/settings', icon: Settings, label: t('nav.settings') },
  ]);

  const collapsed = $derived(!mobile && app.sidebarCollapsed);
  const current = $derived(router.route.name === 'integration' ? 'inventory' : router.route.name);
</script>

<nav class="sb" class:collapsed aria-label={t('nav.label')}>
  <div class="brand">
    <a href="/" class="brand-link" aria-label={t('nav.home')} onclick={onnavigate}><Logo compact={collapsed} /></a>
  </div>

  {#snippet list(items: NavItem[])}
    <ul>
      {#each items as item (item.route)}
        <li>
          <a
            href={item.href}
            class="item"
            aria-current={current === item.route ? 'page' : undefined}
            title={collapsed ? item.label : undefined}
            onclick={onnavigate}
          >
            <item.icon size={18} aria-hidden="true" />
            <span class="label">{item.label}</span>
            {#if item.count}
              <span class="count tone-{item.tone} num" aria-label={t('nav.count', { count: item.count })}>
                {i18n.number(item.count)}
              </span>
            {/if}
          </a>
        </li>
      {/each}
    </ul>
  {/snippet}

  {@render list(primary)}
  <div class="sep" role="presentation"></div>
  {@render list(secondary)}

  <div class="foot">
    <p class="conn conn-{live.state}" title={t(`connection.${live.state}`)}>
      <span class="dot" aria-hidden="true"></span>
      <span class="label">{t(`connection.${live.state}`)}</span>
    </p>
    {#if !mobile}
      <button
        type="button"
        class="collapse"
        onclick={() => app.toggleSidebar()}
        aria-label={collapsed ? t('nav.expand') : t('nav.collapse')}
        aria-expanded={!collapsed}
      >
        {#if collapsed}<PanelLeftOpen size={18} aria-hidden="true" />{:else}<PanelLeftClose
            size={18}
            aria-hidden="true"
          />{/if}
        <span class="label">{t('nav.collapse')}</span>
      </button>
    {/if}
  </div>
</nav>

<style>
  .sb {
    display: flex;
    flex-direction: column;
    height: 100%;
    padding: var(--s-3);
    gap: var(--s-1);
    overflow-y: auto;
    overflow-x: hidden;
  }
  .brand {
    display: flex;
    align-items: center;
    height: 44px;
    padding: 0 var(--s-2);
    margin-bottom: var(--s-3);
  }
  .brand-link {
    text-decoration: none;
    border-radius: var(--radius-sm);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .item {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--s-3);
    height: 38px;
    padding: 0 var(--s-3);
    border-radius: var(--radius-sm);
    color: var(--c-ink-2);
    text-decoration: none;
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    white-space: nowrap;
  }
  .item :global(svg) {
    flex: none;
    color: var(--c-muted);
  }
  .item:hover {
    background: var(--c-sunken);
    color: var(--c-ink);
  }
  .item[aria-current='page'] {
    background: var(--c-surface);
    color: var(--c-ink);
    font-weight: var(--weight-semibold);
    box-shadow:
      var(--shadow-raise),
      inset 0 0 0 1px var(--c-line);
  }
  .item[aria-current='page']::before {
    content: '';
    position: absolute;
    left: -12px;
    top: 9px;
    bottom: 9px;
    width: 3px;
    border-radius: 0 3px 3px 0;
    background: var(--c-accent);
  }
  .item[aria-current='page'] :global(svg) {
    color: var(--c-accent);
  }
  .label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .count {
    min-width: 22px;
    padding: 0 6px;
    border-radius: var(--radius-pill);
    font-size: 11.5px;
    font-weight: var(--weight-bold);
    line-height: 19px;
    text-align: center;
  }
  .tone-accent {
    background: var(--c-accent-soft);
    color: var(--c-accent-soft-ink);
  }
  .tone-warn {
    background: var(--c-warn-soft);
    color: var(--c-warn);
  }
  .tone-danger {
    background: var(--c-danger-soft);
    color: var(--c-danger);
  }
  .sep {
    height: 1px;
    margin: var(--s-3) var(--s-2);
    background: var(--c-line);
  }
  .foot {
    margin-top: auto;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding-top: var(--s-4);
  }
  .conn {
    display: flex;
    align-items: center;
    gap: var(--s-3);
    padding: 6px var(--s-3);
    font-size: var(--text-xs);
    color: var(--c-muted);
    white-space: nowrap;
  }
  .dot {
    flex: none;
    width: 8px;
    height: 8px;
    margin: 0 5px;
    border-radius: 50%;
    background: var(--c-line-strong);
  }
  .conn-open .dot {
    background: var(--c-ok);
  }
  .conn-reconnecting .dot,
  .conn-connecting .dot {
    background: var(--c-warn);
  }
  .conn-offline .dot {
    background: var(--c-danger);
  }
  .collapse {
    display: flex;
    align-items: center;
    gap: var(--s-3);
    height: 36px;
    padding: 0 var(--s-3);
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--c-muted);
    font-size: var(--text-xs);
    white-space: nowrap;
  }
  .collapse:hover {
    background: var(--c-sunken);
    color: var(--c-ink);
  }

  .collapsed .label,
  .collapsed .count {
    display: none;
  }
  .collapsed .item,
  .collapsed .collapse,
  .collapsed .conn {
    justify-content: center;
    padding: 0;
  }
  .collapsed .brand {
    justify-content: center;
    padding: 0;
  }
  .collapsed .item {
    width: 44px;
    margin: 0 auto;
  }
  .collapsed .item[aria-current='page']::before {
    left: -12px;
  }
  /* Collapsed: show the badge as a small dot on the icon. */
  .collapsed .item:has(.count)::after {
    content: '';
    position: absolute;
    top: 8px;
    right: 9px;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--c-accent);
    box-shadow: 0 0 0 2px var(--c-canvas);
  }
  @media (pointer: coarse) {
    .item {
      height: var(--touch-min);
    }
  }
</style>
