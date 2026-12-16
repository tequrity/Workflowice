// Dates as YYYY-MM-DD strings in local time (same as in the core).
import { localeOf } from "../i18n";
import { dateFormat } from "./intl";

export const pad = (n: number) => String(n).padStart(2, "0");

export function dayKey(d: Date): string {
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

export function parseDay(day: string): Date {
  const [y, m, d] = day.split("-").map(Number);
  return new Date(y, m - 1, d);
}

export const today = () => dayKey(new Date());

/** A new day has started (`was` → `now`): whoever was looking at "today" moves to the new day; another selected day stays. */
export const rollDay = (day: string, was: string, now: string) => (day === was && now !== was ? now : day);

export function addDays(day: string, n: number): string {
  const d = parseDay(day);
  d.setDate(d.getDate() + n);
  return dayKey(d);
}

/** Days from the start of the week to `d`; `firstDay` is the language's first day of the week (0 — Sunday, 1 — Monday). */
export const dayOfWeek = (d: Date, firstDay = 1) => (d.getDay() - firstDay + 7) % 7;

/** Month grid starting from the first day of the week (Monday by default): 6 weeks × 7 days; `inMonth` — whether the day belongs to the month. */
export function monthGrid(year: number, month: number, firstDay = 1): { day: string; inMonth: boolean }[] {
  const first = new Date(year, month, 1);
  const shift = dayOfWeek(first, firstDay);
  const start = new Date(year, month, 1 - shift);
  return Array.from({ length: 42 }, (_, i) => {
    const d = new Date(start.getFullYear(), start.getMonth(), start.getDate() + i);
    return { day: dayKey(d), inMonth: d.getMonth() === month };
  });
}

export function monthRange(year: number, month: number): [string, string] {
  return [dayKey(new Date(year, month, 1)), dayKey(new Date(year, month + 1, 0))];
}

/** The last `n` days up to and including `end`, oldest first. */
export function lastDays(end: string, n: number): string[] {
  return Array.from({ length: n }, (_, i) => addDays(end, i - n + 1));
}

export function hhmm(ms: number): string {
  const d = new Date(ms);
  return `${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

/** Timestamp from a day and "HH:MM". */
export function atTime(day: string, time: string): number {
  const d = parseDay(day);
  const [h, m] = time.split(":").map(Number);
  d.setHours(h || 0, m || 0, 0, 0);
  return d.getTime();
}

export function formatDay(
  day: string,
  lang: string,
  opts: Intl.DateTimeFormatOptions = { weekday: "long", day: "numeric", month: "long" },
): string {
  return dateFormat(localeOf(lang), opts).format(parseDay(day));
}

export function monthTitle(year: number, month: number, lang: string): string {
  const s = dateFormat(localeOf(lang), { month: "long", year: "numeric" }).format(new Date(year, month, 1));
  return s.charAt(0).toUpperCase() + s.slice(1);
}

/** Short weekday names in the app language, starting from `firstDay`. */
export function weekdayShort(lang: string, firstDay = 1): string[] {
  // 31.12.2023 is a Sunday: + firstDay + i gives the needed weekday.
  const f = dateFormat(localeOf(lang), { weekday: "short" });
  return Array.from({ length: 7 }, (_, i) => f.format(new Date(2023, 11, 31 + firstDay + i)));
}

/**
 * Default start of a new event: the next full hour. If that is already tomorrow (after 23:00) while the event is being
 * added for today, the date moves to tomorrow too, because 00:00 today has already passed.
 */
export function defaultEventStart(day: string, now: Date): { date: string; time: string } {
  const next = new Date(now.getTime() + 60 * 60_000);
  const time = `${pad(next.getHours())}:00`;
  return day === dayKey(now) && dayKey(next) !== day ? { date: dayKey(next), time } : { date: day, time };
}
