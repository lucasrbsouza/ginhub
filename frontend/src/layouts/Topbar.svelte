<script lang="ts">
  import { Menu as MenuIcon, Search, Bell, Sun, Moon, Monitor, Languages } from '@lucide/svelte';
  import IconButton from '../lib/ds/IconButton.svelte';
  import Menu from '../lib/ds/Menu.svelte';
  import { app } from '../lib/state/app.svelte';
  import { theme, type ThemePref } from '../lib/state/theme.svelte';
  import { router } from '../lib/state/router.svelte';
  import { i18n, LOCALES, t, type Locale } from '../lib/i18n/index.svelte';
  import { debounce } from '../lib/utils/format';

  let { onmenu }: { onmenu: () => void } = $props();

  let query = $state(router.route.name === 'inventory' ? (router.query.get('q') ?? '') : '');
  let input: HTMLInputElement | undefined = $state();

  const go = debounce((q: string) => {
    if (router.route.name === 'inventory') router.setQuery({ q: q || null, page: null });
    else if (q) router.navigate(`/inventory?q=${encodeURIComponent(q)}`);
  }, 250);

  $effect(() => {
    // Keep the field in sync when the inventory query changes elsewhere.
    if (router.route.name === 'inventory') {
      const q = router.query.get('q') ?? '';
      if (document.activeElement !== input) query = q;
    }
  });

  function onkey(e: KeyboardEvent) {
    const target = e.target as HTMLElement;
    const typing = target.closest('input, textarea, select, [contenteditable="true"]');
    if ((e.key === 'k' && (e.ctrlKey || e.metaKey)) || (e.key === '/' && !typing)) {
      e.preventDefault();
      input?.focus();
      input?.select();
    }
  }

  const themeIcon = $derived(theme.pref === 'dark' ? Moon : theme.pref === 'light' ? Sun : Monitor);
  const themeItems = $derived(
    (['light', 'dark', 'system'] as ThemePref[]).map((p) => ({
      id: p,
      label: t(`theme.${p}`) + (theme.pref === p ? ` ✓` : ''),
      icon: p === 'dark' ? Moon : p === 'light' ? Sun : Monitor,
      onselect: () => theme.set(p),
    })),
  );
  const langItems = $derived(
    LOCALES.map((l) => ({
      id: l.id,
      label: l.label + (i18n.locale === l.id ? ' ✓' : ''),
      onselect: () => i18n.setLocale(l.id as Locale),
    })),
  );
</script>

<svelte:window onkeydown={onkey} />

<header class="top">
  <div class="left">
    <span class="menu-btn"
      ><IconButton icon={MenuIcon} label={t('nav.open_menu')} onclick={onmenu} tooltip={false} /></span
    >
    <form
      class="search"
      role="search"
      onsubmit={(e) => {
        e.preventDefault();
        go(query);
      }}
    >
      <label class="sr-only" for="global-search">{t('search.label')}</label>
      <Search size={16} aria-hidden="true" class="search-icon" />
      <input
        id="global-search"
        bind:this={input}
        bind:value={query}
        type="search"
        autocomplete="off"
        spellcheck="false"
        placeholder={t('search.placeholder')}
        oninput={() => go(query)}
      />
      <kbd class="hint" aria-hidden="true">/</kbd>
    </form>
  </div>
  <div class="right">
    <Menu items={langItems} label={t('language.label')}>
      {#snippet trigger({ props })}
        <IconButton icon={Languages} label={t('language.label')} tipAlign="end" {...props} />
      {/snippet}
    </Menu>
    <Menu items={themeItems} label={t('theme.label')}>
      {#snippet trigger({ props })}
        <IconButton icon={themeIcon} label={t('theme.label')} tipAlign="end" {...props} />
      {/snippet}
    </Menu>
    <IconButton
      icon={Bell}
      href="/notifications"
      label={app.unread ? t('nav.notifications_unread', { count: app.unread }) : t('nav.notifications')}
      badge={app.unread ? (app.unread > 99 ? '99+' : app.unread) : null}
      tipAlign="end"
    />
  </div>
</header>

<style>
  .top {
    position: sticky;
    top: 0;
    z-index: var(--z-sticky);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--s-3);
    height: var(--topbar-h);
    padding: 0 var(--s-6);
    background: color-mix(in srgb, var(--c-canvas) 88%, transparent);
    backdrop-filter: blur(10px);
    border-bottom: 1px solid var(--c-line);
  }
  .left {
    display: flex;
    align-items: center;
    gap: var(--s-2);
    flex: 1;
    min-width: 0;
  }
  .right {
    display: flex;
    align-items: center;
    gap: 2px;
  }
  .menu-btn {
    display: none;
  }
  .search {
    position: relative;
    display: flex;
    align-items: center;
    width: min(460px, 100%);
  }
  .search :global(.search-icon) {
    position: absolute;
    left: 11px;
    color: var(--c-muted);
    pointer-events: none;
  }
  .search input {
    width: 100%;
    height: 36px;
    padding: 0 34px 0 34px;
    border: 1px solid var(--c-line);
    border-radius: var(--radius-sm);
    background: var(--c-surface);
    font-size: var(--text-sm);
  }
  .search input::placeholder {
    color: var(--c-faint);
  }
  .search input:hover {
    border-color: var(--c-line-strong);
  }
  .search input:focus-visible {
    border-color: var(--c-accent);
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--c-accent) 25%, transparent);
  }
  .search input::-webkit-search-cancel-button {
    display: none;
  }
  .hint {
    position: absolute;
    right: 8px;
    padding: 0 6px;
    border: 1px solid var(--c-line);
    border-radius: 4px;
    font-size: 11px;
    color: var(--c-muted);
    line-height: 18px;
  }
  .search:focus-within .hint {
    display: none;
  }
  @media (max-width: 1024px) {
    .menu-btn {
      display: inline-flex;
    }
    .top {
      padding: 0 var(--s-3);
    }
  }
  @media (max-width: 640px) {
    .hint {
      display: none;
    }
    .search input {
      font-size: 16px;
      padding-right: var(--s-3);
    }
  }
</style>
