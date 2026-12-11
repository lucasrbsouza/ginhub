/** Minimal history router (the backend serves index.html for unknown paths). */

export type RouteName =
  | 'dashboard'
  | 'inventory'
  | 'integration'
  | 'install'
  | 'updates'
  | 'notifications'
  | 'tools'
  | 'projects'
  | 'history'
  | 'settings'
  | 'not_found';

const ROUTES: [RouteName, string][] = [
  ['dashboard', '/'],
  ['inventory', '/inventory'],
  ['integration', '/integrations/:id'],
  ['install', '/install'],
  ['updates', '/updates'],
  ['notifications', '/notifications'],
  ['tools', '/tools'],
  ['projects', '/projects'],
  ['history', '/history'],
  ['settings', '/settings'],
];

export interface Match {
  name: RouteName;
  params: Record<string, string>;
}

export function matchPath(path: string): Match {
  const clean = path.replace(/\/+$/, '') || '/';
  for (const [name, pattern] of ROUTES) {
    const pp = pattern.split('/');
    const cp = clean.split('/');
    if (pp.length !== cp.length) continue;
    const params: Record<string, string> = {};
    let ok = true;
    for (let i = 0; i < pp.length; i++) {
      if (pp[i].startsWith(':')) {
        try {
          params[pp[i].slice(1)] = decodeURIComponent(cp[i]);
        } catch {
          ok = false;
        }
      } else if (pp[i] !== cp[i]) ok = false;
      if (!ok) break;
    }
    if (ok) return { name, params };
  }
  return { name: 'not_found', params: {} };
}

class Router {
  path = $state(typeof location !== 'undefined' ? location.pathname : '/');
  search = $state(typeof location !== 'undefined' ? location.search : '');
  route = $derived(matchPath(this.path));
  query = $derived(new URLSearchParams(this.search));

  constructor() {
    if (typeof window !== 'undefined') {
      window.addEventListener('popstate', () => this.sync());
    }
  }

  sync() {
    this.path = location.pathname;
    this.search = location.search;
  }

  navigate(to: string, opts: { replace?: boolean; keepScroll?: boolean } = {}) {
    const url = new URL(to, location.origin);
    if (url.origin !== location.origin) {
      location.href = to;
      return;
    }
    const target = url.pathname + url.search + url.hash;
    if (target === location.pathname + location.search + location.hash) return;
    if (opts.replace) history.replaceState(null, '', target);
    else history.pushState(null, '', target);
    const pathChanged = url.pathname !== this.path;
    this.sync();
    if (pathChanged && !opts.keepScroll) window.scrollTo({ top: 0 });
  }

  /** Updates query parameters (null removes) without adding history entries. */
  setQuery(params: Record<string, string | null | undefined>, opts: { push?: boolean } = {}) {
    const q = new URLSearchParams(location.search);
    for (const [k, v] of Object.entries(params)) {
      if (v === null || v === undefined || v === '') q.delete(k);
      else q.set(k, v);
    }
    const s = q.toString();
    this.navigate(location.pathname + (s ? `?${s}` : ''), { replace: !opts.push, keepScroll: true });
  }
}

export const router = new Router();

/** Intercepts same-origin link clicks so navigation stays client-side. */
export function interceptLinks(e: MouseEvent) {
  if (e.defaultPrevented || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
  const a = (e.target as Element | null)?.closest?.('a');
  if (!a || a.target || a.hasAttribute('download') || a.getAttribute('rel')?.includes('external')) return;
  const href = a.getAttribute('href');
  if (!href || !href.startsWith('/') || href.startsWith('//') || href.startsWith('/api/')) return;
  e.preventDefault();
  router.navigate(href);
}
