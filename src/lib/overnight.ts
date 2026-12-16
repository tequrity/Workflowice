// Work left unfinished the previous day: time values for date and time fields, and when to ask again.

const pad = (n: number) => String(n).padStart(2, "0");

/** Milliseconds → "2026-12-02T19:05" in local time. */
export function toLocalInput(ms: number): string {
  const d = new Date(ms);
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

/** "2026-12-02T19:05" (local time) → milliseconds; incomplete or invalid value → null. */
export function fromLocalInput(v: string): number | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})$/.exec(v);
  if (!m) return null;
  const d = new Date(+m[1], +m[2] - 1, +m[3], +m[4], +m[5]);
  return Number.isNaN(d.getTime()) ? null : d.getTime();
}

/** Local date YYYY-MM-DD. */
export function localDay(ms: number): string {
  return toLocalInput(ms).slice(0, 10);
}

/** Check again when the window regains focus, but only if a new day has started since. */
export function dayChanged(lastChecked: string | null, now: number): boolean {
  return lastChecked !== localDay(now);
}
