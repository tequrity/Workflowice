// Records that arrived while the page is open (Grimoire theme: "the ink writes by itself"). Whatever was already there on
// the day's first render (history) and repeated re-renders don't count: the ink writes once, not while scrolling.
import { useState } from "react";

export type Arrivals = { key: string | null; base: ReadonlySet<number>; arrived: ReadonlySet<number> };

export const noArrivals = (key: string | null, ids: readonly number[]): Arrivals => ({
  key,
  base: new Set(ids),
  arrived: new Set(),
});

/** Next state: a different key (another day) resets the baseline; new ids go to "arrived". No changes - same object.
 *  `live` = false (window unfocused): new records go straight into the baseline so the ink won't "write" them later. */
export function arrivalsStep(prev: Arrivals, ids: readonly number[], key: string | null, live = true): Arrivals {
  if (key !== prev.key) return noArrivals(key, ids);
  const fresh = ids.filter((id) => !prev.base.has(id));
  if (!fresh.length) return prev;
  return {
    key,
    base: new Set([...prev.base, ...fresh]),
    arrived: live ? new Set([...prev.arrived, ...fresh]) : prev.arrived,
  };
}

/** Ids of records that appeared after the first render for `key` (null until `key` loads), while the window is focused. */
export function useArrivals(ids: readonly number[], key: string | null): ReadonlySet<number> {
  const [st, setSt] = useState(() => noArrivals(key, ids));
  const next = arrivalsStep(
    st,
    ids,
    key,
    typeof document === "undefined" || document.documentElement.dataset.active !== "0",
  );
  if (next !== st) setSt(next);
  return next.arrived;
}
