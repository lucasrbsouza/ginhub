/** Application-wide state: server metadata, badge counts and connectivity. */

import { api, ApiError, onApiError } from '../api/client';
import type { InventorySummary, Meta, NotificationCounts } from '../api/types';
import { live } from './live.svelte';

class AppState {
  meta = $state<Meta | null>(null);
  metaError = $state<ApiError | null>(null);
  needsAuth = $state(false);
  backendDown = $state(false);
  unread = $state(0);
  critical = $state(0);
  updates = $state(0);
  problems = $state(0);
  online = $state(typeof navigator === 'undefined' ? true : navigator.onLine);
  sidebarCollapsed = $state(
    typeof document !== 'undefined' && document.documentElement.getAttribute('data-sidebar') === 'collapsed',
  );
  mobileNavOpen = $state(false);

  constructor() {
    onApiError((e) => {
      if (e.status === 401) this.needsAuth = true;
      if (e.isNetwork) this.backendDown = true;
    });
    if (typeof window !== 'undefined') {
      window.addEventListener('online', () => (this.online = true));
      window.addEventListener('offline', () => (this.online = false));
    }
  }

  async loadMeta() {
    try {
      this.meta = await api.get<Meta>('/meta');
      this.metaError = null;
      this.backendDown = false;
      this.needsAuth = this.meta.access_token_required && !this.meta.authenticated;
    } catch (e) {
      this.metaError = e as ApiError;
    }
  }

  async refreshCounts() {
    if (this.needsAuth) return;
    try {
      const [n, inv] = await Promise.all([
        api.get<NotificationCounts>('/notifications/counts'),
        api.get<InventorySummary>('/inventory/summary'),
      ]);
      this.unread = n.unread;
      this.critical = (n.by_priority.critical ?? 0) + (n.by_priority.high ?? 0);
      this.updates = inv.updates_available;
      this.problems = inv.problems;
      this.backendDown = false;
    } catch {
      /* reported through onApiError */
    }
  }

  toggleSidebar() {
    this.sidebarCollapsed = !this.sidebarCollapsed;
    document.documentElement.toggleAttribute('data-sidebar', false);
    if (this.sidebarCollapsed) document.documentElement.setAttribute('data-sidebar', 'collapsed');
    try {
      localStorage.setItem('ginhub.sidebar', this.sidebarCollapsed ? 'collapsed' : 'expanded');
    } catch {
      /* ignore */
    }
  }
}

export const app = new AppState();

/** Recompute badge counts when the backend reports changes. */
export function trackCounts() {
  $effect(() => {
    void live.notifications;
    void live.inventory;
    void app.refreshCounts();
  });
}
