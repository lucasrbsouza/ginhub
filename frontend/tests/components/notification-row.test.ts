import { describe, expect, it } from 'vitest';
import { render, screen } from '@testing-library/svelte';
import NotificationRow from '../../src/lib/components/NotificationRow.svelte';
import { i18n } from '../../src/lib/i18n/index.svelte';
import type { Notification } from '../../src/lib/api/types';

const base = {
  id: 'n1',
  event_type: 'tool_update_available',
  category: 'tools',
  priority: 'high',
  params: { tool: 'claude_code', installed: '1.0.0', latest: '1.2.0' },
  tool: 'claude_code',
  integration_id: null,
  integration_name: null,
  project_name: null,
  occurrences: 1,
  created_at: new Date().toISOString(),
  last_seen_at: new Date().toISOString(),
  read_at: null,
  archived_at: null,
  action: { kind: 'view_tool', route: '/tools?tool=claude_code', url: null },
} as unknown as Notification;

describe('NotificationRow', () => {
  it('shows the localized title and marks unread items for screen readers', () => {
    i18n.setLocale('pt-BR');
    render(NotificationRow, { props: { notification: base } });
    expect(screen.getByText('Claude Code — Nova atualização disponível')).toBeTruthy();
    expect(screen.getByText('Não lida')).toBeTruthy();
  });

  it('does not mark read items as unread', () => {
    i18n.setLocale('en-US');
    render(NotificationRow, { props: { notification: { ...base, read_at: new Date().toISOString() } } });
    expect(screen.queryByText('Unread')).toBeNull();
  });
});
