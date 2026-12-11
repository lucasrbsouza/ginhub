import { describe, expect, it } from 'vitest';
import { i18n } from '../src/lib/i18n/index.svelte';
import { displayParams, notificationBody, notificationTitle, notificationRoute } from '../src/lib/utils/notifications';
import type { Notification } from '../src/lib/api/types';

const n = (event_type: string, params: Record<string, unknown>) =>
  ({ event_type, params }) as Pick<Notification, 'event_type' | 'params'>;

describe('notification texts', () => {
  it('renders titles and bodies in Portuguese and English', () => {
    const ev = n('integration_update_available', {
      name: 'caveman',
      tool: 'codex',
      installed: '0123456789abcdef0123',
      available: 'v1.2.0',
    });
    i18n.setLocale('pt-BR');
    expect(notificationTitle(ev)).toBe('caveman — Nova versão encontrada');
    expect(notificationBody(ev)).toBe('OpenAI Codex: 0123456 → v1.2.0');
    i18n.setLocale('en-US');
    expect(notificationTitle(ev)).toBe('caveman — New version found');
  });

  it('translates operation kinds and scopes inside parameters', () => {
    i18n.setLocale('pt-BR');
    const p = displayParams(n('operation_failed', { operation: 'update', scope: 'local', tool: 'opencode' }));
    expect(p).toMatchObject({ operation: 'Atualização', scope: 'Local', tool: 'OpenCode' });
  });

  it('uses a generic text for unknown event types', () => {
    i18n.setLocale('en-US');
    expect(notificationBody(n('something_new', {}))).toBe('New event: something_new');
  });

  it('routes to the action screen or the integration', () => {
    expect(
      notificationRoute({
        action: { kind: 'view_tool', route: '/tools?tool=codex', url: null },
        integration_id: 'x',
      } as unknown as Notification),
    ).toBe('/tools?tool=codex');
    expect(notificationRoute({ action: null, integration_id: 'abc' } as unknown as Notification)).toBe(
      '/integrations/abc',
    );
  });
});

describe('update notification without a known installed version', () => {
  it('does not show a question mark', () => {
    i18n.setLocale('en-US');
    expect(
      notificationBody(
        n('integration_update_available', { tool: 'codex', name: 'x', installed: null, available: 'abc1234' }),
      ),
    ).toBe('OpenAI Codex: version abc1234 is available');
    // Notifications stored by older versions carry "?".
    expect(
      notificationBody(
        n('integration_update_available', { tool: 'codex', name: 'x', installed: '?', available: 'abc1234' }),
      ),
    ).not.toContain('?');
    i18n.setLocale('pt-BR');
    expect(
      notificationBody(n('integration_update_available', { tool: 'codex', name: 'x', available: 'abc1234' })),
    ).toBe('OpenAI Codex: versão abc1234 disponível');
  });
});
