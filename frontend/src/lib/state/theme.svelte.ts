export type ThemePref = 'light' | 'dark' | 'system';
const KEY = 'ginhub.theme';

function readPref(): ThemePref {
  try {
    const v = localStorage.getItem(KEY);
    if (v === 'light' || v === 'dark' || v === 'system') return v;
  } catch {
    /* ignore */
  }
  return 'system';
}

const media =
  typeof window !== 'undefined' && window.matchMedia ? window.matchMedia('(prefers-color-scheme: dark)') : null;

class Theme {
  pref = $state<ThemePref>(readPref());
  systemDark = $state<boolean>(media?.matches ?? false);
  resolved = $derived<'light' | 'dark'>(this.pref === 'system' ? (this.systemDark ? 'dark' : 'light') : this.pref);

  constructor() {
    media?.addEventListener('change', (e) => {
      this.systemDark = e.matches;
      this.apply();
    });
  }

  set(pref: ThemePref) {
    this.pref = pref;
    try {
      localStorage.setItem(KEY, pref);
    } catch {
      /* ignore */
    }
    this.apply();
  }

  apply() {
    const root = document.documentElement;
    const resolved = this.pref === 'system' ? (this.systemDark ? 'dark' : 'light') : this.pref;
    root.setAttribute('data-theme', resolved);
    root.setAttribute('data-theme-pref', this.pref);
  }
}

export const theme = new Theme();
