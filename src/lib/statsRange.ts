// Stats period: day, week (Mon–Sun), calendar month, 90 days or a custom range. All except custom are computed
// from the day picked in the calendar on the right; the ‹ › arrows shift by the same period.
import { localeOf } from "../i18n";
import { addDays, dayKey, dayOfWeek, monthRange, parseDay } from "./dates";
import { dateFormat } from "./intl";

export const RANGE_KINDS = ["day", "week", "month", "90", "custom"] as const;
export type RangeKind = (typeof RANGE_KINDS)[number];
export type Range = { from: string; to: string };

/** Longest period: the core returns at most 400 days at once. */
export const MAX_DAYS = 366;

const DAY = 86_400_000;
const span = (r: Range) => Math.round((parseDay(r.to).getTime() - parseDay(r.from).getTime()) / DAY) + 1;

/** Custom range, ordered and no longer than `MAX_DAYS` (trimmed from the start, since the end matters more). */
export function normalizeRange(a: string, b: string): Range {
  const [from, to] = a <= b ? [a, b] : [b, a];
  return span({ from, to }) > MAX_DAYS ? { from: addDays(to, 1 - MAX_DAYS), to } : { from, to };
}

export function rangeFor(kind: RangeKind, anchor: string, custom?: Range | null, firstDay = 1): Range {
  switch (kind) {
    case "day":
      return { from: anchor, to: anchor };
    case "week": {
      const back = dayOfWeek(parseDay(anchor), firstDay);
      const from = addDays(anchor, -back);
      return { from, to: addDays(from, 6) };
    }
    case "month": {
      const d = parseDay(anchor);
      const [from, to] = monthRange(d.getFullYear(), d.getMonth());
      return { from, to };
    }
    case "90":
      return { from: addDays(anchor, -89), to: anchor };
    case "custom":
      return custom ? normalizeRange(custom.from, custom.to) : { from: addDays(anchor, -29), to: anchor };
  }
}

export function daysOf(r: Range): string[] {
  return Array.from({ length: Math.min(MAX_DAYS, span(r)) }, (_, i) => addDays(r.from, i));
}

/** Calendar day for the adjacent period (‹ is -1, › is +1). For a month, the same day number clamped to month end. */
export function shiftAnchor(kind: Exclude<RangeKind, "custom">, anchor: string, dir: -1 | 1): string {
  if (kind === "day") return addDays(anchor, dir);
  if (kind === "week") return addDays(anchor, 7 * dir);
  if (kind === "90") return addDays(anchor, 90 * dir);
  const d = parseDay(anchor);
  const last = new Date(d.getFullYear(), d.getMonth() + dir + 1, 0).getDate();
  return dayKey(new Date(d.getFullYear(), d.getMonth() + dir, Math.min(d.getDate(), last)));
}

/** Custom range shifted by its own length. */
export function shiftRange(r: Range, dir: -1 | 1): Range {
  const n = span(r) * dir;
  return { from: addDays(r.from, n), to: addDays(r.to, n) };
}

const loc = localeOf;

/** Period label between the arrows, e.g. "Fri, 4 December 2026", "December 2026", "30 Nov – 6 Dec 2026". */
export function rangeLabel(kind: RangeKind, r: Range, lang: string): string {
  const a = parseDay(r.from),
    b = parseDay(r.to);
  if (kind === "day" || r.from === r.to)
    return dateFormat(loc(lang), { weekday: "short", day: "numeric", month: "long", year: "numeric" }).format(a);
  if (kind === "month") return dateFormat(loc(lang), { month: "long", year: "numeric" }).format(a);
  const sameYear = a.getFullYear() === b.getFullYear();
  const left = dateFormat(loc(lang), {
    day: "numeric",
    month: "short",
    ...(sameYear ? {} : { year: "numeric" }),
  }).format(a);
  const right = dateFormat(loc(lang), { day: "numeric", month: "short", year: "numeric" }).format(b);
  return `${left} – ${right}`;
}
