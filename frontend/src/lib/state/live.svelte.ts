/** Real-time connection (Server-Sent Events) and data invalidation.
 *
 * Pages read the counters below inside `$effect`s; when the backend reports
 * a change, the matching counter increments and the page refetches. */

import type { Batch, HubEvent, Notification, Operation } from '../api/types';

export type ConnState = 'connecting' | 'open' | 'reconnecting' | 'offline';

type Handler = (e: HubEvent) => void;

class Live {
  state = $state<ConnState>('connecting');
  inventory = $state(0);
  notifications = $state(0);
  operations = $state(0);
  tools = $state(0);
  jobs = $state(0);
  /** Latest state of operations seen through SSE, by id. */
  ops = $state<Record<string, Operation>>({});
  batches = $state<Record<string, Batch>>({});

  private source: EventSource | null = null;
  private handlers = new Set<Handler>();
  private retry = 0;
  private retryTimer: ReturnType<typeof setTimeout> | null = null;

  on(fn: Handler) {
    this.handlers.add(fn);
    return () => {
      this.handlers.delete(fn);
    };
  }

  connect() {
    if (typeof EventSource === 'undefined') {
      this.state = 'offline';
      return;
    }
    this.source?.close();
    const src = new EventSource('/api/events');
    this.source = src;
    const types = [
      'hello',
      'resync',
      'notification',
      'notifications_changed',
      'operation',
      'batch_finished',
      'inventory_changed',
      'tools_changed',
      'job',
    ];
    for (const type of types) {
      src.addEventListener(type, (ev) => {
        try {
          this.dispatch(JSON.parse((ev as MessageEvent).data) as HubEvent);
        } catch {
          /* malformed event */
        }
      });
    }
    src.onopen = () => {
      const wasDown = this.state === 'reconnecting' || this.state === 'offline';
      this.state = 'open';
      this.retry = 0;
      if (wasDown) this.invalidateAll();
    };
    src.onerror = () => {
      // EventSource retries by itself while CONNECTING; when CLOSED, retry with backoff.
      this.state = this.state === 'connecting' ? 'offline' : 'reconnecting';
      if (src.readyState === EventSource.CLOSED) {
        src.close();
        const delay = Math.min(30_000, 1000 * 2 ** this.retry++);
        if (this.retryTimer) clearTimeout(this.retryTimer);
        this.retryTimer = setTimeout(() => this.connect(), delay);
      }
    };
  }

  invalidateAll() {
    this.inventory++;
    this.notifications++;
    this.operations++;
    this.tools++;
    this.jobs++;
  }

  dispatch(e: HubEvent) {
    switch (e.type) {
      case 'resync':
        this.invalidateAll();
        break;
      case 'notification':
      case 'notifications_changed':
        this.notifications++;
        break;
      case 'operation':
        this.ops = { ...this.ops, [e.operation.id]: e.operation };
        if (e.operation.status !== 'running' && e.operation.status !== 'pending') this.operations++;
        break;
      case 'batch_finished':
        this.batches = { ...this.batches, [e.batch_id]: e.summary };
        this.operations++;
        this.inventory++;
        break;
      case 'inventory_changed':
        this.inventory++;
        break;
      case 'tools_changed':
        this.tools++;
        break;
      case 'job':
        this.jobs++;
        if (e.status !== 'running') {
          this.inventory++;
          this.tools++;
        }
        break;
    }
    this.handlers.forEach((h) => h(e));
  }

  newNotification(e: HubEvent): Notification | null {
    return e.type === 'notification' && e.new ? e.notification : null;
  }
}

export const live = new Live();
