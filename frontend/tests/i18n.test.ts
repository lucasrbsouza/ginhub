import { describe, expect, it } from 'vitest';
import fs from 'node:fs';
import path from 'node:path';
import ptBR from '../src/lib/i18n/locales/pt-BR.json';
import enUS from '../src/lib/i18n/locales/en-US.json';
import { translate, hasKey, interpolate } from '../src/lib/i18n/index.svelte';

type Dict = { [k: string]: string | Dict };
const isPlural = (v: unknown): v is Record<string, string> =>
  !!v &&
  typeof v === 'object' &&
  'other' in (v as object) &&
  Object.keys(v as object).every((k) => ['zero', 'one', 'other'].includes(k));

function leaves(d: Dict, prefix = ''): string[] {
  return Object.entries(d).flatMap(([k, v]) => {
    const p = prefix ? `${prefix}.${k}` : k;
    return typeof v === 'string' || isPlural(v) ? [p] : leaves(v as Dict, p);
  });
}

function sourceKeys(): string[] {
  const files: string[] = [];
  const walk = (dir: string) => {
    for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
      const p = path.join(dir, e.name);
      if (e.isDirectory()) walk(p);
      else if (/\.(svelte|ts)$/.test(e.name)) files.push(p);
    }
  };
  walk(path.resolve(__dirname, '../src'));
  const keys = new Set<string>();
  for (const f of files) {
    const src = fs.readFileSync(f, 'utf8');
    for (const m of src.matchAll(/(?<![\w.])(?:t|i18n\.t|i18n\.has)\(\s*'([a-z0-9_.]+)'/g)) keys.add(m[1]);
  }
  return [...keys];
}

describe('translation files', () => {
  const pt = leaves(ptBR as Dict);
  const en = leaves(enUS as Dict);

  it('have the same keys in both languages', () => {
    expect(pt.filter((k) => !en.includes(k))).toEqual([]);
    expect(en.filter((k) => !pt.includes(k))).toEqual([]);
  });

  it('cover every literal key used by the code', () => {
    const missing = sourceKeys().filter((k) => !hasKey('pt-BR', k) || !hasKey('en-US', k));
    expect(missing).toEqual([]);
  });

  it('use the same placeholders in both languages', () => {
    const placeholders = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();
    const lookup = (d: Dict, k: string) => k.split('.').reduce<unknown>((n, p) => (n as Dict)?.[p], d);
    const diff: string[] = [];
    for (const k of pt) {
      const a = lookup(ptBR as Dict, k);
      const b = lookup(enUS as Dict, k);
      const sa = typeof a === 'string' ? a : (a as Record<string, string>).other;
      const sb = typeof b === 'string' ? b : (b as Record<string, string>).other;
      if (placeholders(sa).join() !== placeholders(sb).join()) diff.push(k);
    }
    expect(diff).toEqual([]);
  });

  it('have no empty strings', () => {
    const empty = (d: Dict, p = ''): string[] =>
      Object.entries(d).flatMap(([k, v]) =>
        typeof v === 'string' ? (v.trim() ? [] : [`${p}${k}`]) : empty(v as Dict, `${p}${k}.`),
      );
    expect(empty(ptBR as Dict)).toEqual([]);
    expect(empty(enUS as Dict)).toEqual([]);
  });
});

describe('translate', () => {
  it('interpolates parameters and keeps unknown ones', () => {
    expect(interpolate('{a} and {b}', { a: 1 })).toBe('1 and {b}');
  });

  it('selects plural forms per locale', () => {
    expect(translate('en-US', 'notifications.total', { count: 1 })).toBe('1 notification');
    expect(translate('en-US', 'notifications.total', { count: 3 })).toBe('3 notifications');
    expect(translate('pt-BR', 'notifications.total', { count: 1 })).toBe('1 notificação');
    // Portuguese uses the plural for zero.
    expect(translate('pt-BR', 'notifications.total', { count: 0 })).toBe('0 notificações');
  });

  it('formats counts with the locale separators', () => {
    expect(translate('pt-BR', 'notifications.total', { count: 1234 })).toBe('1.234 notificações');
    expect(translate('en-US', 'notifications.total', { count: 1234 })).toBe('1,234 notifications');
  });

  it('falls back to the key when it does not exist', () => {
    expect(translate('en-US', 'does.not.exist')).toBe('does.not.exist');
  });

  it('renders event titles in both languages', () => {
    expect(translate('pt-BR', 'events.tool_update_available.title', { tool: 'Claude Code' })).toBe(
      'Claude Code — Nova atualização disponível',
    );
    expect(translate('en-US', 'events.tool_update_available.title', { tool: 'Claude Code' })).toBe(
      'Claude Code — New update available',
    );
  });
});
