import ptBR from './locales/pt-BR.json';
import enUS from './locales/en-US.json';

export type Locale = 'pt-BR' | 'en-US';
export const LOCALES: { id: Locale; label: string }[] = [
  { id: 'pt-BR', label: 'Português (Brasil)' },
  { id: 'en-US', label: 'English (US)' },
];

type Dict = { [key: string]: string | Dict };
const dictionaries: Record<Locale, Dict> = { 'pt-BR': ptBR as Dict, 'en-US': enUS as Dict };
const STORAGE_KEY = 'ginhub.lang';

export type Params = Record<string, string | number | null | undefined>;

function initialLocale(): Locale {
  try {
    const saved = localStorage.getItem(STORAGE_KEY);
    if (saved === 'pt-BR' || saved === 'en-US') return saved;
  } catch {
    /* storage unavailable */
  }
  if (typeof navigator !== 'undefined' && navigator.language?.toLowerCase().startsWith('pt')) return 'pt-BR';
  if (typeof navigator !== 'undefined' && navigator.language) return 'en-US';
  return 'pt-BR';
}

export function lookup(dict: Dict, key: string): string | Dict | undefined {
  let node: string | Dict | undefined = dict;
  for (const part of key.split('.')) {
    if (node === undefined || typeof node === 'string') return undefined;
    node = node[part];
  }
  return node;
}

export function interpolate(text: string, params?: Params): string {
  if (!params) return text;
  return text.replace(/\{(\w+)\}/g, (m, name: string) => {
    const v = params[name];
    return v === undefined || v === null ? m : String(v);
  });
}

/** Translates `key` in `locale`. Plural keys are objects with Intl plural
 * categories (`one`, `other`, optionally `zero`) selected by `params.count`. */
export function translate(locale: Locale, key: string, params?: Params): string {
  let node = lookup(dictionaries[locale], key);
  if (node === undefined && locale !== 'pt-BR') node = lookup(dictionaries['pt-BR'], key);
  if (node === undefined) return key;
  if (typeof node !== 'string') {
    const count = Number(params?.count ?? 0);
    const category = count === 0 && typeof node.zero === 'string' ? 'zero' : new Intl.PluralRules(locale).select(count);
    const chosen = node[category] ?? node.other;
    if (typeof chosen !== 'string') return key;
    node = chosen;
  }
  return interpolate(node, {
    ...params,
    count: params?.count != null ? formatNumber(locale, Number(params.count)) : undefined,
  });
}

export function hasKey(locale: Locale, key: string): boolean {
  return lookup(dictionaries[locale], key) !== undefined;
}

function formatNumber(locale: Locale, n: number): string {
  return new Intl.NumberFormat(locale).format(n);
}

class I18n {
  locale = $state<Locale>(initialLocale());

  setLocale(locale: Locale) {
    this.locale = locale;
    try {
      localStorage.setItem(STORAGE_KEY, locale);
    } catch {
      /* ignore */
    }
    document.documentElement.setAttribute('lang', locale === 'en-US' ? 'en' : 'pt-BR');
  }

  t = (key: string, params?: Params): string => translate(this.locale, key, params);

  has = (key: string): boolean => hasKey(this.locale, key);

  number = (n: number | null | undefined): string => (n == null ? '—' : formatNumber(this.locale, n));

  /** Absolute date and time in the user's locale. */
  dateTime = (
    iso: string | null | undefined,
    opts: Intl.DateTimeFormatOptions = { dateStyle: 'medium', timeStyle: 'short' },
  ) => {
    if (!iso) return '—';
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return '—';
    return new Intl.DateTimeFormat(this.locale, opts).format(d);
  };

  date = (iso: string | null | undefined) => this.dateTime(iso, { dateStyle: 'medium' });

  /** "3 minutes ago" / "in 2 hours". */
  relative = (iso: string | null | undefined, now: number = Date.now()): string => {
    if (!iso) return '—';
    const t = new Date(iso).getTime();
    if (Number.isNaN(t)) return '—';
    const diff = (t - now) / 1000;
    const abs = Math.abs(diff);
    const rtf = new Intl.RelativeTimeFormat(this.locale, { numeric: 'auto' });
    if (abs < 45) return rtf.format(0, 'second');
    if (abs < 3600) return rtf.format(Math.round(diff / 60), 'minute');
    if (abs < 86400) return rtf.format(Math.round(diff / 3600), 'hour');
    if (abs < 86400 * 30) return rtf.format(Math.round(diff / 86400), 'day');
    if (abs < 86400 * 365) return rtf.format(Math.round(diff / (86400 * 30)), 'month');
    return rtf.format(Math.round(diff / (86400 * 365)), 'year');
  };

  /** "Today", "Yesterday" or a full date, for grouping lists by day. */
  dayLabel = (iso: string, now: Date = new Date()): string => {
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return '—';
    const start = (x: Date) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
    const days = Math.round((start(now) - start(d)) / 86400000);
    if (days === 0) return this.t('dates.today');
    if (days === 1) return this.t('dates.yesterday');
    return new Intl.DateTimeFormat(this.locale, { dateStyle: 'full' }).format(d);
  };

  duration = (secs: number): string => {
    const units: [number, Intl.NumberFormatOptions['unit']][] = [
      [86400, 'day'],
      [3600, 'hour'],
      [60, 'minute'],
    ];
    for (const [size, unit] of units) {
      if (secs >= size && secs % size === 0) {
        return new Intl.NumberFormat(this.locale, { style: 'unit', unit, unitDisplay: 'long' }).format(secs / size);
      }
    }
    return new Intl.NumberFormat(this.locale, { style: 'unit', unit: 'minute', unitDisplay: 'long' }).format(
      Math.round(secs / 60),
    );
  };
}

export const i18n = new I18n();
export const t = i18n.t;
