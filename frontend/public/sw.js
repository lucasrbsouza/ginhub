/* GinHub service worker: receives Web Push messages and shows them as
 * operating-system notifications, even when no GinHub page is open.
 * It does not cache the application (GinHub needs its local server anyway). */

const ICON = '/icons/icon-192.png';
const BADGE = '/icons/badge-96.png';

self.addEventListener('install', () => self.skipWaiting());
self.addEventListener('activate', (event) => event.waitUntil(self.clients.claim()));

function parsePayload(event) {
  if (!event.data) return null;
  try {
    return event.data.json();
  } catch (e) {
    return { title: 'GinHub', body: event.data.text() };
  }
}

self.addEventListener('push', (event) => {
  const data = parsePayload(event) || { title: 'GinHub', body: '' };
  const priority = data.priority || 'medium';
  const options = {
    body: data.body || '',
    tag: data.tag || data.id || undefined,
    icon: ICON,
    badge: BADGE,
    lang: data.lang || undefined,
    timestamp: data.created_at ? Date.parse(data.created_at) : Date.now(),
    renotify: Boolean(data.tag) && (priority === 'high' || priority === 'critical'),
    requireInteraction: priority === 'critical',
    data: { url: data.url || '/notifications', id: data.id || null },
  };
  event.waitUntil(
    (async () => {
      await self.registration.showNotification(data.title || 'GinHub', options);
      // Let open pages refresh their notification center.
      const windows = await self.clients.matchAll({ type: 'window', includeUncontrolled: true });
      for (const client of windows) client.postMessage({ type: 'push', id: data.id || null });
    })(),
  );
});

self.addEventListener('notificationclick', (event) => {
  event.notification.close();
  const target = new URL((event.notification.data && event.notification.data.url) || '/', self.location.origin);
  // Only navigate within GinHub.
  if (target.origin !== self.location.origin) return;
  event.waitUntil(
    (async () => {
      const windows = await self.clients.matchAll({ type: 'window', includeUncontrolled: true });
      for (const client of windows) {
        if (new URL(client.url).origin === self.location.origin && 'focus' in client) {
          await client.focus();
          client.postMessage({ type: 'navigate', url: target.pathname + target.search });
          return;
        }
      }
      await self.clients.openWindow(target.href);
    })(),
  );
});

// The push service rotated the subscription: subscribe again with the same
// server key and tell the backend about the new endpoint.
self.addEventListener('pushsubscriptionchange', (event) => {
  event.waitUntil(
    (async () => {
      const old = event.oldSubscription;
      const key = old && old.options && old.options.applicationServerKey;
      if (!key) return;
      const sub =
        event.newSubscription ||
        (await self.registration.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: key }));
      const json = sub.toJSON();
      await fetch('/api/push/subscriptions', {
        method: 'POST',
        credentials: 'same-origin',
        headers: { 'Content-Type': 'application/json', 'X-GinHub-Request': '1' },
        body: JSON.stringify({ endpoint: json.endpoint, keys: json.keys, label: 'Renewed subscription' }),
      });
    })(),
  );
});
