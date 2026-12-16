// Planner page: month and week grids, time-based event layout, drag and drop.
import type { PlannerEvent } from "../api";
import { addDays, atTime, dayOfWeek, hhmm, parseDay, pad } from "./dates";

/** Week grid step (minutes): where an event snaps while dragging. */
export const SLOT_MIN = 30;
/** Minimum event height in the week view equals a half-hour event; shorter would be unreadable. */
export const EVENT_MIN = 30;

/** The seven days of the week containing `day`, starting from the locale's first weekday (Monday by default). */
export function weekDays(day: string, firstDay = 1): string[] {
  const start = addDays(day, -dayOfWeek(parseDay(day), firstDay));
  return Array.from({ length: 7 }, (_, i) => addDays(start, i));
}

/** Events grouped by day, sorted by time within each day. */
export function byDay(events: PlannerEvent[]): Map<string, PlannerEvent[]> {
  const m = new Map<string, PlannerEvent[]>();
  for (const e of [...events].sort((a, b) => a.startAt - b.startAt || a.id - b.id)) {
    const list = m.get(e.day) ?? [];
    list.push(e);
    m.set(e.day, list);
  }
  return m;
}

/** New time of an event moved to `day`: the same time of day, or `minutes` past midnight (snapped to the grid step). */
export function movedStart(startAt: number, day: string, minutes?: number): number {
  if (minutes === undefined) return atTime(day, hhmm(startAt));
  const m = Math.max(0, Math.min(24 * 60 - SLOT_MIN, Math.floor(minutes / SLOT_MIN) * SLOT_MIN));
  return atTime(day, `${pad(Math.floor(m / 60))}:${pad(m % 60)}`);
}

export type Block = { event: PlannerEvent; top: number; col: number; cols: number };

/** Day layout in the week view: `top` is minutes past midnight; overlapping events sit side by side in columns. */
export function layoutDay(events: PlannerEvent[]): Block[] {
  const sorted = [...events].sort((a, b) => a.startAt - b.startAt || a.id - b.id);
  const mins = (e: PlannerEvent) => {
    const d = new Date(e.startAt);
    return d.getHours() * 60 + d.getMinutes();
  };
  const out: Block[] = [];
  let group: Block[] = [];
  let groupEnd = -1;
  const close = () => {
    const cols = Math.max(1, ...group.map((b) => b.col + 1));
    for (const b of group) out.push({ ...b, cols });
    group = [];
  };
  for (const e of sorted) {
    const top = mins(e);
    if (top >= groupEnd) close();
    const used = new Set(group.filter((b) => b.top + EVENT_MIN > top).map((b) => b.col));
    let col = 0;
    while (used.has(col)) col++;
    group.push({ event: e, top, col, cols: 1 });
    groupEnd = Math.max(groupEnd, top + EVENT_MIN);
  }
  close();
  return out;
}
