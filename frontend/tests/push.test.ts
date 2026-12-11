import { afterEach, describe, expect, it, vi } from 'vitest';
import { pushSupport, urlBase64ToUint8Array } from '../src/lib/push';

afterEach(() => vi.unstubAllGlobals());

describe('push support detection', () => {
  it('requires a secure context', () => {
    vi.stubGlobal('isSecureContext', false);
    expect(pushSupport()).toEqual({ supported: false, reason: 'insecure_context' });
  });

  it('requires service workers', () => {
    vi.stubGlobal('isSecureContext', true);
    expect(pushSupport()).toEqual({ supported: false, reason: 'no_service_worker' });
  });
});

describe('VAPID key decoding', () => {
  it('decodes URL-safe base64 without padding', () => {
    expect([...urlBase64ToUint8Array('AQID_-8')]).toEqual([1, 2, 3, 255, 239]);
  });
});
