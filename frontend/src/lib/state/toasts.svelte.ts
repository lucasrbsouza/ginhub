export type ToastKind = 'success' | 'error' | 'info' | 'warning';

export interface Toast {
  id: number;
  kind: ToastKind;
  title: string;
  body?: string;
  action?: { label: string; href: string };
  timeout: number;
}

let seq = 0;

class Toasts {
  items = $state<Toast[]>([]);
  private timers = new Map<number, ReturnType<typeof setTimeout>>();

  push(t: Omit<Toast, 'id' | 'timeout'> & { timeout?: number }) {
    const id = ++seq;
    const timeout = t.timeout ?? (t.kind === 'error' ? 9000 : 5000);
    // Collapse identical toasts shown in quick succession.
    if (this.items.some((x) => x.title === t.title && x.body === t.body)) return id;
    this.items = [...this.items.slice(-3), { ...t, id, timeout }];
    if (timeout > 0) this.schedule(id, timeout);
    return id;
  }

  schedule(id: number, ms: number) {
    clearTimeout(this.timers.get(id));
    this.timers.set(
      id,
      setTimeout(() => this.dismiss(id), ms),
    );
  }

  pause(id: number) {
    clearTimeout(this.timers.get(id));
  }

  dismiss(id: number) {
    clearTimeout(this.timers.get(id));
    this.timers.delete(id);
    this.items = this.items.filter((t) => t.id !== id);
  }

  success = (title: string, body?: string) => this.push({ kind: 'success', title, body });
  error = (title: string, body?: string) => this.push({ kind: 'error', title, body });
  info = (title: string, body?: string) => this.push({ kind: 'info', title, body });
}

export const toasts = new Toasts();
