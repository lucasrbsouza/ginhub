import { afterEach, describe, expect, it, vi } from 'vitest';
import { api, ApiError, buildQuery } from '../src/lib/api/client';

afterEach(() => vi.unstubAllGlobals());

describe('buildQuery', () => {
  it('skips empty values and joins arrays', () => {
    expect(buildQuery({ q: 'x', tool: ['codex', 'opencode'], empty: '', none: null, page: 2 })).toBe(
      '?q=x&tool=codex%2Copencode&page=2',
    );
    expect(buildQuery({})).toBe('');
  });
});

describe('api client', () => {
  it('sends the CSRF header only on mutations', async () => {
    const fetchMock = vi.fn().mockImplementation(async () => new Response('{"ok":true}', { status: 200 }));
    vi.stubGlobal('fetch', fetchMock);
    await api.get('/x');
    await api.post('/y', { a: 1 });
    expect(fetchMock.mock.calls[0][1].headers['X-GinHub-Request']).toBeUndefined();
    expect(fetchMock.mock.calls[1][1].headers['X-GinHub-Request']).toBe('1');
    expect(fetchMock.mock.calls[1][1].body).toBe('{"a":1}');
  });

  it('turns error responses into ApiError with the server code', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn().mockResolvedValue(new Response('{"error":{"code":"plan_expired","message":"expired"}}', { status: 410 })),
    );
    await expect(api.post('/z')).rejects.toMatchObject({ status: 410, code: 'plan_expired' });
  });

  it('reports network failures', async () => {
    vi.stubGlobal('fetch', vi.fn().mockRejectedValue(new TypeError('failed')));
    const err = (await api.get('/z').catch((e: unknown) => e)) as ApiError;
    expect(err).toBeInstanceOf(ApiError);
    expect(err.isNetwork).toBe(true);
  });
});
