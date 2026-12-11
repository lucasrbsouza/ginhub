import { describe, expect, it } from 'vitest';
import { parseMarkdown, parseInline, safeHref } from '../src/lib/utils/markdown';

describe('safeHref', () => {
  it('accepts absolute http(s) links', () => {
    expect(safeHref('https://example.com/a')).toBe('https://example.com/a');
    expect(safeHref('http://example.com')).toBe('http://example.com/');
  });

  it('rejects scripts, data URLs and relative links', () => {
    expect(safeHref('javascript:alert(1)')).toBeNull();
    expect(safeHref('JaVaScRiPt:alert(1)')).toBeNull();
    expect(safeHref('data:text/html,<script>alert(1)</script>')).toBeNull();
    expect(safeHref('docs/README.md')).toBeNull();
    expect(safeHref('/etc/passwd')).toBeNull();
  });
});

describe('parseMarkdown', () => {
  it('parses headings, lists and code', () => {
    const blocks = parseMarkdown('# Title\n\nSome *text*.\n\n- one\n- two\n\n```sh\nnpm i\n```');
    expect(blocks.map((b) => b.t)).toEqual(['h', 'p', 'ul', 'code']);
    expect(blocks[3]).toMatchObject({ t: 'code', lang: 'sh', v: 'npm i' });
  });

  it('skips YAML frontmatter', () => {
    const blocks = parseMarkdown('---\nname: x\n---\n# Hello');
    expect(blocks).toHaveLength(1);
    expect(blocks[0]).toMatchObject({ t: 'h', level: 1 });
  });

  it('keeps raw HTML as text', () => {
    const blocks = parseMarkdown('<script>alert(1)</script>');
    expect(JSON.stringify(blocks)).toContain('<script>');
    expect(blocks[0].t).toBe('p');
  });

  it('parses tables', () => {
    const blocks = parseMarkdown('| a | b |\n|---|---|\n| 1 | 2 |');
    expect(blocks[0]).toMatchObject({ t: 'table' });
  });
});

describe('parseInline', () => {
  it('parses links, code and emphasis', () => {
    const inl = parseInline('see [docs](https://x.dev) and `code` **bold**');
    expect(inl.map((i) => i.t)).toEqual(['text', 'link', 'text', 'code', 'text', 'strong']);
  });
});
