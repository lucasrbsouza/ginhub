/** Loads data and tracks loading/error state; `reload()` keeps stale data
 * visible while refreshing (no skeleton flash on live updates). */
export class Resource<T> {
  data = $state<T | null>(null);
  error = $state<unknown>(null);
  loading = $state(false);
  loaded = $state(false);
  private seq = 0;

  constructor(private loader: (signal: AbortSignal) => Promise<T>) {}

  private controller: AbortController | null = null;

  async reload() {
    const id = ++this.seq;
    this.controller?.abort();
    const ctrl = new AbortController();
    this.controller = ctrl;
    this.loading = true;
    try {
      const data = await this.loader(ctrl.signal);
      if (id !== this.seq) return;
      this.data = data;
      this.error = null;
    } catch (e) {
      if ((e as Error)?.name === 'AbortError' || id !== this.seq) return;
      this.error = e;
    } finally {
      if (id === this.seq) {
        this.loading = false;
        this.loaded = true;
      }
    }
  }
}
