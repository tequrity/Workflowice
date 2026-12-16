// Input to a Flow channel is sent sequentially. Core calls run in parallel, so without the queue a first keystroke
// after scrolling (for which the core first takes tmux out of history mode) could arrive later than the next ones and
// letters would be reordered. Here the next send starts only after the previous one; whatever is typed meanwhile goes
// as one chunk.

type Send = (id: number, data: string) => Promise<unknown>;

export function inputQueue(send: Send) {
  const pending = new Map<number, string>();
  const busy = new Set<number>();

  async function pump(id: number) {
    busy.add(id);
    try {
      for (let data = pending.get(id); data; data = pending.get(id)) {
        pending.delete(id);
        await send(id, data).catch(() => {});
      }
    } finally {
      busy.delete(id);
    }
  }

  return (id: number, data: string) => {
    if (!data) return;
    pending.set(id, (pending.get(id) ?? "") + data);
    if (!busy.has(id)) void pump(id);
  };
}
