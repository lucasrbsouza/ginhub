/** Web Push: service worker registration and subscription management. */

import { api } from './api/client';

export type PushSupport =
  | { supported: true }
  | { supported: false; reason: 'insecure_context' | 'no_service_worker' | 'no_push' | 'no_notifications' };

export function pushSupport(): PushSupport {
  if (typeof window === 'undefined') return { supported: false, reason: 'no_service_worker' };
  if (!window.isSecureContext) return { supported: false, reason: 'insecure_context' };
  if (!('serviceWorker' in navigator)) return { supported: false, reason: 'no_service_worker' };
  if (!('PushManager' in window)) return { supported: false, reason: 'no_push' };
  if (!('Notification' in window)) return { supported: false, reason: 'no_notifications' };
  return { supported: true };
}

export function permission(): NotificationPermission | 'unsupported' {
  return typeof Notification === 'undefined' ? 'unsupported' : Notification.permission;
}

export function urlBase64ToUint8Array(base64: string): Uint8Array<ArrayBuffer> {
  const padding = '='.repeat((4 - (base64.length % 4)) % 4);
  const raw = atob((base64 + padding).replace(/-/g, '+').replace(/_/g, '/'));
  const out = new Uint8Array(new ArrayBuffer(raw.length));
  for (let i = 0; i < raw.length; i++) out[i] = raw.charCodeAt(i);
  return out;
}

export async function registerServiceWorker(): Promise<ServiceWorkerRegistration | null> {
  if (!('serviceWorker' in navigator)) return null;
  try {
    return await navigator.serviceWorker.register('/sw.js', { scope: '/' });
  } catch {
    return null;
  }
}

/** The browser's current push subscription, if any. */
export async function currentSubscription(): Promise<PushSubscription | null> {
  if (pushSupport().supported !== true) return null;
  const reg = await navigator.serviceWorker.getRegistration('/');
  return (await reg?.pushManager.getSubscription()) ?? null;
}

/** Id of this browser's subscription stored in the backend, if registered. */
export async function registeredId(): Promise<string | null> {
  const sub = await currentSubscription();
  if (!sub) return null;
  const res = await api.post<{ id: string | null }>('/push/subscriptions/lookup', { endpoint: sub.endpoint });
  return res.id;
}

function defaultLabel(): string {
  const ua = navigator.userAgent;
  const browser = /Edg\//.test(ua)
    ? 'Edge'
    : /Firefox\//.test(ua)
      ? 'Firefox'
      : /Chrome\//.test(ua)
        ? 'Chrome'
        : /Safari\//.test(ua)
          ? 'Safari'
          : 'Browser';
  const os = /Android/.test(ua)
    ? 'Android'
    : /iPhone|iPad/.test(ua)
      ? 'iOS'
      : /Mac OS X/.test(ua)
        ? 'macOS'
        : /Windows/.test(ua)
          ? 'Windows'
          : /Linux/.test(ua)
            ? 'Linux'
            : '';
  return os ? `${browser} — ${os}` : browser;
}

/** Asks for permission (must run from a user gesture), subscribes and stores
 * the subscription in the backend. */
export async function enablePush(vapidPublicKey: string, label?: string): Promise<string> {
  const support = pushSupport();
  if (support.supported !== true) throw new Error(support.reason);
  const result = await Notification.requestPermission();
  if (result !== 'granted') throw new Error(result === 'denied' ? 'permission_denied' : 'permission_dismissed');
  const reg = (await registerServiceWorker()) ?? (await navigator.serviceWorker.ready);
  await navigator.serviceWorker.ready;
  let sub = await reg.pushManager.getSubscription();
  const key = urlBase64ToUint8Array(vapidPublicKey);
  if (sub) {
    // A subscription created with another server key cannot be reused.
    const existing = sub.options.applicationServerKey;
    const same = existing && new Uint8Array(existing).every((b, i) => b === key[i]);
    if (!same) {
      await sub.unsubscribe();
      sub = null;
    }
  }
  sub ??= await reg.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: key });
  const json = sub.toJSON();
  const res = await api.post<{ id: string }>('/push/subscriptions', {
    endpoint: json.endpoint,
    keys: { p256dh: json.keys?.p256dh, auth: json.keys?.auth },
    label: label ?? defaultLabel(),
  });
  return res.id;
}

/** Unsubscribes this browser and removes it from the backend. */
export async function disablePush(): Promise<void> {
  const sub = await currentSubscription();
  if (!sub) return;
  const id = await api
    .post<{ id: string | null }>('/push/subscriptions/lookup', { endpoint: sub.endpoint })
    .then((r) => r.id);
  await sub.unsubscribe();
  if (id) await api.del(`/push/subscriptions/${id}`);
}
