import type { Notification, ToolId } from '../api/types';
import { i18n } from '../i18n/index.svelte';
import { TOOL_IDS } from '../api/types';

const OP_KINDS = ['install', 'update', 'remove', 'enable', 'disable', 'rollback'];

/** Parameters prepared for display: tool ids become names, operation kinds
 * are translated, versions shortened. */
export function displayParams(n: Pick<Notification, 'params' | 'event_type'>): Record<string, string> {
  const out: Record<string, string> = { event: n.event_type };
  for (const [k, v] of Object.entries(n.params ?? {})) {
    if (v === null || v === undefined) continue;
    let s = typeof v === 'string' ? v : typeof v === 'number' || typeof v === 'boolean' ? String(v) : JSON.stringify(v);
    if (k === 'tool' && (TOOL_IDS as string[]).includes(s)) s = i18n.t(`tools.${s as ToolId}`);
    if (k === 'operation' && OP_KINDS.includes(s)) s = i18n.t(`operations.kinds.${s}`);
    if (k === 'scope' && (s === 'global' || s === 'local')) s = i18n.t(`scope.${s}`);
    if (k === 'check' && i18n.has(`jobs.names.${s}`)) s = i18n.t(`jobs.names.${s}`);
    if ((k === 'installed' || k === 'available' || k === 'pinned' || k === 'newest') && /^[0-9a-f]{12,40}$/i.test(s))
      s = s.slice(0, 7);
    out[k] = s;
  }
  for (const k of ['installed', 'available', 'latest']) if (!out[k]) out[k] = '?';
  return out;
}

export function notificationTitle(n: Pick<Notification, 'params' | 'event_type'>): string {
  const key = `events.${n.event_type}.title`;
  return i18n.has(key) ? i18n.t(key, displayParams(n)) : i18n.t('events.fallback.title', displayParams(n));
}

export function notificationBody(n: Pick<Notification, 'params' | 'event_type'>): string {
  // Older notifications stored "?" for an unknown installed version.
  const installed = (n.params as Record<string, unknown> | null)?.installed;
  const unknownInstalled = installed === null || installed === undefined || installed === '' || installed === '?';
  const variant = `events.${n.event_type}.body_unknown_installed`;
  if (unknownInstalled && i18n.has(variant)) return i18n.t(variant, displayParams(n));
  const key = `events.${n.event_type}.body`;
  return i18n.has(key) ? i18n.t(key, displayParams(n)) : i18n.t('events.fallback.body', displayParams(n));
}

/** In-app route for a notification's primary action. */
export function notificationRoute(n: Notification): string | null {
  return n.action?.route ?? (n.integration_id ? `/integrations/${n.integration_id}` : null);
}
