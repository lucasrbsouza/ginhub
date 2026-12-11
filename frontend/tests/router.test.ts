import { describe, expect, it } from 'vitest';
import { matchPath } from '../src/lib/state/router.svelte';

describe('matchPath', () => {
  it('matches static routes', () => {
    expect(matchPath('/').name).toBe('dashboard');
    expect(matchPath('/inventory').name).toBe('inventory');
    expect(matchPath('/settings/').name).toBe('settings');
  });

  it('extracts parameters', () => {
    expect(matchPath('/integrations/abc%20def')).toEqual({ name: 'integration', params: { id: 'abc def' } });
  });

  it('returns not_found for unknown paths and bad encodings', () => {
    expect(matchPath('/nope').name).toBe('not_found');
    expect(matchPath('/integrations/%E0%A4%A').name).toBe('not_found');
    expect(matchPath('/integrations/a/b').name).toBe('not_found');
  });
});
