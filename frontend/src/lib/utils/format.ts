/** Formatting helpers that do not depend on the locale. */

export function shortSha(sha: string | null | undefined, n = 7): string {
  if (!sha) return '';
  return /^[0-9a-f]{12,40}$/i.test(sha) ? sha.slice(0, n) : sha;
}

/** Displays a version or, for commit-based installs, a short commit. */
export function versionLabel(version: string | null | undefined, commit?: string | null): string | null {
  if (version) return shortSha(version, 12);
  if (commit) return shortSha(commit, 7);
  return null;
}

/** Replaces the home directory prefix with `~`. */
export function tildePath(path: string | null | undefined, home: string | null | undefined): string {
  if (!path) return '';
  if (home && (path === home || path.startsWith(home.endsWith('/') ? home : `${home}/`)))
    return `~${path.slice(home.length)}`;
  return path;
}

export function bytes(n: number | null | undefined, locale = 'pt-BR'): string {
  if (n == null) return '—';
  const units = ['byte', 'kilobyte', 'megabyte', 'gigabyte'] as const;
  let v = n;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return new Intl.NumberFormat(locale, {
    style: 'unit',
    unit: units[i],
    unitDisplay: 'short',
    maximumFractionDigits: i === 0 ? 0 : 1,
  }).format(v);
}

/** Repository display name: owner/repo for GitHub-like URLs. */
export function repoLabel(url: string | null | undefined): string {
  if (!url) return '';
  try {
    const u = new URL(url);
    if (u.protocol === 'file:') return u.pathname;
    return `${u.host === 'github.com' ? '' : `${u.host}/`}${u.pathname.replace(/^\//, '').replace(/\.git$/, '')}`;
  } catch {
    return url;
  }
}

/** Browser URL for a repository (git URLs → https). */
export function repoHref(url: string | null | undefined): string | null {
  if (!url) return null;
  try {
    const u = new URL(url);
    if (u.protocol !== 'https:' && u.protocol !== 'http:') return null;
    u.pathname = u.pathname.replace(/\.git$/, '');
    return u.toString();
  } catch {
    return null;
  }
}

export function debounce<T extends unknown[]>(fn: (...args: T) => void, ms: number) {
  let timer: ReturnType<typeof setTimeout> | undefined;
  return (...args: T) => {
    clearTimeout(timer);
    timer = setTimeout(() => fn(...args), ms);
  };
}

export function hasSelection<T>(set: Set<T>, items: T[]): 'none' | 'some' | 'all' {
  if (items.length === 0) return 'none';
  const n = items.filter((i) => set.has(i)).length;
  return n === 0 ? 'none' : n === items.length ? 'all' : 'some';
}
