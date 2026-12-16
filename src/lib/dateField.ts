// The app's own date and time fields: the format follows the app language. Native WebKitGTK fields follow the system
// language instead, e.g. 12/04/2026 and 05:00 PM in a Ukrainian UI.
import { localeOf } from "../i18n";

const pad = (n: number) => String(n).padStart(2, "0");

/** Date part order and separator for the language, from Intl. "ymd" for Japanese and Chinese, day-first for the rest. */
function dateShape(lang: string): { ymd: boolean; sep: string } {
  if (lang === "uk") return { ymd: false, sep: "." };
  if (lang === "en") return { ymd: false, sep: "/" };
  const parts = new Intl.DateTimeFormat(localeOf(lang), {
    day: "2-digit",
    month: "2-digit",
    year: "numeric",
  }).formatToParts(new Date(2026, 11, 31));
  const order = parts.filter((p) => p.type === "day" || p.type === "year").map((p) => p.type);
  // Arabic inserts direction marks (U+200F); they do not belong in an input field.
  const sep = parts.find((p) => p.type === "literal")?.value.replace(/[\u200e\u200f\s]/g, "") || "/";
  return { ymd: order[0] === "year", sep };
}

/** "2026-12-04" → "04.12.2026" (uk), "04/12/2026" (en), "2026/12/04" (ja, zh-CN), by app language. */
export function formatDate(iso: string, lang: string): string {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(iso);
  if (!m) return "";
  const { ymd, sep } = dateShape(lang);
  return ymd ? [m[1], m[2], m[3]].join(sep) : [m[3], m[2], m[1]].join(sep);
}

/** Placeholder for an empty date field: "дд.мм.рррр" in Ukrainian, "dd/mm/yyyy" in English, a sample date in other languages. */
export function datePlaceholder(lang: string): string {
  if (lang === "uk") return "дд.мм.рррр";
  if (lang === "en") return "dd/mm/yyyy";
  return formatDate("2026-12-31", lang);
}

/** User input → "YYYY-MM-DD" or null: day-first (dot, slash, hyphen), full or two-digit year; ISO too. */
export function parseDate(text: string): string | null {
  const s = text.trim();
  let y: number, mo: number, d: number;
  // Year-first: ISO and Japanese/Chinese notation (2026/12/04, 2026.12.04).
  const iso = /^(\d{4})[./-](\d{1,2})[./-](\d{1,2})$/.exec(s);
  const dmy = /^(\d{1,2})[./-](\d{1,2})[./-](\d{2}|\d{4})$/.exec(s);
  if (iso) [y, mo, d] = [+iso[1], +iso[2], +iso[3]];
  else if (dmy) [d, mo, y] = [+dmy[1], +dmy[2], dmy[3].length === 2 ? 2000 + +dmy[3] : +dmy[3]];
  else return null;
  const dt = new Date(y, mo - 1, d);
  if (dt.getFullYear() !== y || dt.getMonth() !== mo - 1 || dt.getDate() !== d) return null;
  return `${y}-${pad(mo)}-${pad(d)}`;
}

/** User input → "HH:MM" (24-hour) or null: "17:00", "9:5", "930", "1730", "9". */
export function parseTime(text: string): string | null {
  const s = text.trim();
  const m = /^(\d{1,2})(?::(\d{1,2}))?$/.exec(s) ?? /^(\d{1,2})(\d{2})$/.exec(s);
  if (!m) return null;
  const h = +m[1],
    min = m[2] === undefined ? 0 : +m[2];
  if (h > 23 || min > 59) return null;
  return `${pad(h)}:${pad(min)}`;
}

/** Time field ▲▼: step to the adjacent quarter hour, within the day (00:00…23:59). */
export function stepTime(time: string, dir: 1 | -1): string {
  const [h, m] = time.split(":").map(Number);
  const now = (h || 0) * 60 + (m || 0);
  const next = dir > 0 ? Math.floor(now / 15) * 15 + 15 : Math.ceil(now / 15) * 15 - 15;
  const v = Math.min(23 * 60 + 59, Math.max(0, next));
  return `${pad(Math.floor(v / 60))}:${pad(v % 60)}`;
}
