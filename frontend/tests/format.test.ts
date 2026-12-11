import { describe, expect, it } from 'vitest';
import { shortSha, versionLabel, tildePath, bytes, repoLabel, repoHref, hasSelection } from '../src/lib/utils/format';

describe('format helpers', () => {
  it('shortens commit hashes only', () => {
    expect(shortSha('0123456789abcdef0123')).toBe('0123456');
    expect(shortSha('v1.2.3')).toBe('v1.2.3');
    expect(versionLabel(null, 'abcdefabcdefabcdef')).toBe('abcdefa');
    expect(versionLabel(null, null)).toBeNull();
  });

  it('replaces the home prefix with ~', () => {
    expect(tildePath('/home/u/.claude/skills', '/home/u')).toBe('~/.claude/skills');
    expect(tildePath('/home/user2/x', '/home/u')).toBe('/home/user2/x');
  });

  it('formats sizes per locale', () => {
    expect(bytes(512, 'en-US')).toBe('512 byte');
    expect(bytes(2048, 'en-US')).toBe('2 kB');
    expect(bytes(null)).toBe('—');
  });

  it('labels and links repositories safely', () => {
    expect(repoLabel('https://github.com/owner/repo.git')).toBe('owner/repo');
    expect(repoLabel('https://gitlab.com/g/r')).toBe('gitlab.com/g/r');
    expect(repoHref('https://github.com/owner/repo.git')).toBe('https://github.com/owner/repo');
    expect(repoHref('javascript:alert(1)')).toBeNull();
  });

  it('computes selection state', () => {
    expect(hasSelection(new Set(), [1, 2])).toBe('none');
    expect(hasSelection(new Set([1]), [1, 2])).toBe('some');
    expect(hasSelection(new Set([1, 2]), [1, 2])).toBe('all');
  });
});
