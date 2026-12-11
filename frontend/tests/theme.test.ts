import { beforeEach, describe, expect, it, vi } from 'vitest';
import fs from 'node:fs';
import path from 'node:path';

const init = fs.readFileSync(path.resolve(__dirname, '../public/theme-init.js'), 'utf8');

function runInit(systemDark: boolean) {
  window.matchMedia = vi.fn().mockImplementation((q: string) => ({
    matches: q.includes('dark') && systemDark,
    media: q,
    addEventListener() {},
    removeEventListener() {},
  })) as never;
  new Function(init)();
  return document.documentElement;
}

beforeEach(() => {
  localStorage.clear();
  document.documentElement.removeAttribute('data-theme');
});

describe('theme bootstrap (no flash of the wrong theme)', () => {
  it('follows the system preference by default', () => {
    expect(runInit(true).getAttribute('data-theme')).toBe('dark');
    expect(runInit(false).getAttribute('data-theme')).toBe('light');
    expect(document.documentElement.getAttribute('data-theme-pref')).toBe('system');
  });

  it('applies a saved light or dark choice regardless of the system', () => {
    localStorage.setItem('ginhub.theme', 'light');
    expect(runInit(true).getAttribute('data-theme')).toBe('light');
    localStorage.setItem('ginhub.theme', 'dark');
    expect(runInit(false).getAttribute('data-theme')).toBe('dark');
  });

  it('sets the document language from the saved choice', () => {
    localStorage.setItem('ginhub.lang', 'en-US');
    expect(runInit(false).getAttribute('lang')).toBe('en');
  });
});

describe('theme state', () => {
  it('persists and applies the chosen theme', async () => {
    const { theme } = await import('../src/lib/state/theme.svelte');
    theme.set('dark');
    expect(localStorage.getItem('ginhub.theme')).toBe('dark');
    expect(document.documentElement.getAttribute('data-theme')).toBe('dark');
    theme.set('light');
    expect(document.documentElement.getAttribute('data-theme')).toBe('light');
    theme.set('system');
    expect(document.documentElement.getAttribute('data-theme-pref')).toBe('system');
  });
});

describe('design tokens', () => {
  const css = fs.readFileSync(path.resolve(__dirname, '../src/styles/tokens.css'), 'utf8');
  const block = (selector: string) => {
    const i = css.indexOf(selector);
    return i < 0 ? '' : css.slice(i, css.indexOf('}', i));
  };
  const tokens = (s: string) =>
    Object.fromEntries([...s.matchAll(/(--c-[\w-]+)\s*:\s*(#[0-9a-f]{6})/gi)].map((m) => [m[1], m[2]]));
  const light = tokens(block(":root[data-theme='light']"));
  const dark = tokens(block(":root[data-theme='dark']"));

  const luminance = (hex: string) => {
    const [r, g, b] = [1, 3, 5]
      .map((i) => parseInt(hex.slice(i, i + 2), 16) / 255)
      .map((c) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  };
  const contrast = (a: string, b: string) => {
    const [x, y] = [luminance(a), luminance(b)].sort((m, n) => n - m);
    return (x + 0.05) / (y + 0.05);
  };

  it('define every color token in both themes', () => {
    expect(Object.keys(light).length).toBeGreaterThan(20);
    expect(Object.keys(light).filter((n) => !(n in dark))).toEqual([]);
  });

  // WCAG 2.2 AA: 4.5:1 for normal text.
  const pairs: [string, string][] = [
    ['--c-ink', '--c-canvas'],
    ['--c-ink', '--c-surface'],
    ['--c-ink-2', '--c-surface'],
    ['--c-muted', '--c-surface'],
    ['--c-muted', '--c-canvas'],
    ['--c-faint', '--c-surface'],
    ['--c-accent', '--c-surface'],
    ['--c-accent-ink', '--c-accent'],
    ['--c-accent-soft-ink', '--c-accent-soft'],
    ['--c-ok', '--c-surface'],
    ['--c-warn', '--c-surface'],
    ['--c-danger', '--c-surface'],
  ];
  for (const [name, theme] of [
    ['light', light],
    ['dark', dark],
  ] as const) {
    it(`meets AA text contrast in the ${name} theme`, () => {
      const failing = pairs
        .filter(([fg, bg]) => contrast(theme[fg], theme[bg]) < 4.5)
        .map(([fg, bg]) => `${fg} on ${bg}: ${contrast(theme[fg], theme[bg]).toFixed(2)}`);
      expect(failing).toEqual([]);
    });
  }
});
