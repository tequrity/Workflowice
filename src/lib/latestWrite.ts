// Settings writes queued per key. A slider sends a value on every step, and since core calls run in parallel, an older
// value could end up written last. While one write for a key is in flight, new values wait and only the latest is
// written; each call learns whether its value (or a newer one) was saved.

type Send = (key: string, value: unknown) => Promise<unknown>;
type Waiter = { resolve: () => void; reject: (e: unknown) => void };

export function latestWriter(send: Send) {
  const state = new Map<string, { busy: boolean; next?: { value: unknown; waiters: Waiter[] } }>();

  async function pump(key: string) {
    const s = state.get(key)!;
    s.busy = true;
    while (s.next) {
      const { value, waiters } = s.next;
      s.next = undefined;
      try {
        await send(key, value);
        waiters.forEach((w) => w.resolve());
      } catch (e) {
        waiters.forEach((w) => w.reject(e));
      }
    }
    s.busy = false;
  }

  return (key: string, value: unknown): Promise<void> =>
    new Promise((resolve, reject) => {
      const s = state.get(key) ?? { busy: false };
      state.set(key, s);
      // A pending value that hasn't been sent yet is replaced, and whoever awaited it now awaits this one.
      s.next = { value, waiters: [...(s.next?.waiters ?? []), { resolve, reject }] };
      if (!s.busy) void pump(key);
    });
}
