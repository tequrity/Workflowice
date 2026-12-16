import type { Interval, Task } from "../api";
import { localeOf } from "../i18n";

export function taskTotalMs(t: Pick<Task, "intervals">, now: number): number {
  return t.intervals.reduce((s: number, i: Interval) => s + Math.max(0, (i.end ?? now) - i.start), 0);
}

/** 1:05:09 or 5:09, for timers. */
export function clock(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s % 60;
  const mm = h > 0 ? String(m).padStart(2, "0") : String(m);
  return `${h > 0 ? `${h}:` : ""}${mm}:${String(sec).padStart(2, "0")}`;
}

/** "2 год 05 хв" / "45 хв" (Ukrainian), other languages via Intl. */
export function duration(ms: number, lang: string): string {
  const total = Math.max(0, Math.round(ms / 60000));
  const h = Math.floor(total / 60);
  const m = total % 60;
  if (lang === "en") return h ? `${h} h ${String(m).padStart(2, "0")} min` : `${m} min`;
  if (lang === "uk") return h ? `${h} год ${String(m).padStart(2, "0")} хв` : `${m} хв`;
  // Other languages use short units from Intl: "2 Std. 05 Min.", "2 時間 05 分".
  const unit = (n: number, u: "hour" | "minute", digits = 1) =>
    new Intl.NumberFormat(localeOf(lang), {
      style: "unit",
      unit: u,
      unitDisplay: "short",
      minimumIntegerDigits: digits,
    }).format(n);
  return h ? `${unit(h, "hour")} ${unit(m, "minute", 2)}` : unit(m, "minute");
}

/** Hour label on a chart axis: "2 год", "2 h"; other languages use a short Intl unit ("2 Std.", "2 時間"). */
export function hoursLabel(v: number, lang: string): string {
  if (lang === "uk") return `${v} год`;
  if (lang === "en") return `${v} h`;
  return new Intl.NumberFormat(localeOf(lang), { style: "unit", unit: "hour", unitDisplay: "narrow" }).format(v);
}

const BYTE_UNITS = ["byte", "kilobyte", "megabyte", "gigabyte"] as const;

export function fileSize(bytes: number, lang: string): string {
  let v = bytes;
  let i = 0;
  while (v >= 1024 && i < BYTE_UNITS.length - 1) {
    v /= 1024;
    i++;
  }
  if (lang === "uk" || lang === "en") {
    const u = lang === "en" ? ["B", "KB", "MB", "GB"] : ["Б", "КБ", "МБ", "ГБ"];
    return `${i === 0 ? v : v.toFixed(1).replace(".", lang === "en" ? "." : ",")} ${u[i]}`;
  }
  return new Intl.NumberFormat(localeOf(lang), {
    style: "unit",
    unit: BYTE_UNITS[i],
    unitDisplay: "short",
    minimumFractionDigits: i ? 1 : 0,
    maximumFractionDigits: i ? 1 : 0,
  }).format(i ? Math.round(v * 10) / 10 : v);
}

/** Rolling-window median, for the dashboard's median curve. */
export function rollingMedian(values: number[], window: number): number[] {
  return values.map((_, i) => {
    const slice = values.slice(Math.max(0, i - window + 1), i + 1).sort((a, b) => a - b);
    const mid = Math.floor(slice.length / 2);
    return slice.length % 2 ? slice[mid] : (slice[mid - 1] + slice[mid]) / 2;
  });
}

export function median(values: number[]): number {
  if (!values.length) return 0;
  return rollingMedian(values, values.length)[values.length - 1];
}

/** Minutes until an event → amount and unit for display ("2 days", "1 week"). */
export type OffsetUnit = "min" | "hour" | "day" | "week";
export const UNIT_MIN: Record<OffsetUnit, number> = { min: 1, hour: 60, day: 1440, week: 10080 };

export function splitOffset(minutes: number): { n: number; unit: OffsetUnit } {
  for (const unit of ["week", "day", "hour"] as OffsetUnit[]) {
    if (minutes > 0 && minutes % UNIT_MIN[unit] === 0) return { n: minutes / UNIT_MIN[unit], unit };
  }
  return { n: minutes, unit: "min" };
}

/** Event timer value at `now`. */
export function eventTimerMs(t: { doneMs: number; since: number | null }, now: number): number {
  return t.doneMs + (t.since !== null ? Math.max(0, now - t.since) : 0);
}
