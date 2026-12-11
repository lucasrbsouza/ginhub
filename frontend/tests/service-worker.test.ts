import { describe, expect, it, vi } from 'vitest';
import fs from 'node:fs';
import path from 'node:path';

const source = fs.readFileSync(path.resolve(__dirname, '../public/sw.js'), 'utf8');

function loadWorker() {
  const handlers: Record<string, (e: unknown) => void> = {};
  const windows: { url: string; focus: ReturnType<typeof vi.fn>; postMessage: ReturnType<typeof vi.fn> }[] = [];
  const self = {
    location: { origin: 'http://localhost:8484' },
    addEventListener: (type: string, fn: (e: unknown) => void) => (handlers[type] = fn),
    skipWaiting: vi.fn(),
    registration: { showNotification: vi.fn().mockResolvedValue(undefined), pushManager: { subscribe: vi.fn() } },
    clients: { claim: vi.fn(), matchAll: vi.fn(async () => windows), openWindow: vi.fn() },
  };
  new Function('self', source)(self);
  return { self, handlers, windows };
}

async function dispatch(handler: (e: unknown) => void, extra: Record<string, unknown>) {
  let pending: Promise<unknown> = Promise.resolve();
  handler({ ...extra, waitUntil: (p: Promise<unknown>) => (pending = p) });
  await pending;
}

describe('service worker', () => {
  it('shows a system notification for a push message', async () => {
    const { self, handlers } = loadWorker();
    const payload = {
      id: 'n1',
      title: 'Claude Code — New update available',
      body: '2.0',
      priority: 'critical',
      url: '/tools?tool=claude_code',
      tag: 'tool:claude_code',
    };
    await dispatch(handlers.push, { data: { json: () => payload, text: () => JSON.stringify(payload) } });
    expect(self.registration.showNotification).toHaveBeenCalledOnce();
    const [title, options] = self.registration.showNotification.mock.calls[0];
    expect(title).toBe(payload.title);
    expect(options).toMatchObject({
      body: '2.0',
      tag: 'tool:claude_code',
      requireInteraction: true,
      data: { url: '/tools?tool=claude_code', id: 'n1' },
    });
  });

  it('falls back to text payloads', async () => {
    const { self, handlers } = loadWorker();
    await dispatch(handlers.push, {
      data: {
        json: () => {
          throw new Error('x');
        },
        text: () => 'plain',
      },
    });
    expect(self.registration.showNotification.mock.calls[0][0]).toBe('GinHub');
    expect(self.registration.showNotification.mock.calls[0][1].body).toBe('plain');
  });

  it('opens GinHub on the related screen when clicked', async () => {
    const { self, handlers } = loadWorker();
    const close = vi.fn();
    await dispatch(handlers.notificationclick, { notification: { close, data: { url: '/updates' } } });
    expect(close).toHaveBeenCalled();
    expect(self.clients.openWindow).toHaveBeenCalledWith('http://localhost:8484/updates');
  });

  it('focuses an open GinHub window instead of opening another', async () => {
    const { self, handlers, windows } = loadWorker();
    windows.push({ url: 'http://localhost:8484/', focus: vi.fn(), postMessage: vi.fn() });
    await dispatch(handlers.notificationclick, {
      notification: { close: vi.fn(), data: { url: '/notifications?id=1' } },
    });
    expect(windows[0].focus).toHaveBeenCalled();
    expect(windows[0].postMessage).toHaveBeenCalledWith({ type: 'navigate', url: '/notifications?id=1' });
    expect(self.clients.openWindow).not.toHaveBeenCalled();
  });

  it('never navigates to another origin', async () => {
    const { self, handlers } = loadWorker();
    await dispatch(handlers.notificationclick, {
      notification: { close: vi.fn(), data: { url: 'https://evil.example/' } },
    });
    expect(self.clients.openWindow).not.toHaveBeenCalled();
  });
});
