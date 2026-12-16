import { describe, expect, it } from "vitest";
import { datePlaceholder, formatDate, parseDate } from "../lib/dateField";
import { monthGrid, weekdayShort } from "../lib/dates";
import { duration, fileSize, hoursLabel } from "../lib/format";
import { weekDays } from "../lib/planner";
import { rangeFor } from "../lib/statsRange";
import { ago } from "../lib/sync";
import { isolate, weekStart } from "./index";

// Dates, numbers and the week follow the UI language.
describe("UI language locale", () => {
  it("Ukrainian and English format duration and size exactly as before", () => {
    expect(duration(125 * 60_000, "uk")).toBe("2 год 05 хв");
    expect(duration(125 * 60_000, "en")).toBe("2 h 05 min");
    expect(fileSize(2048, "uk")).toBe("2,0 КБ");
    expect(fileSize(2048, "en")).toBe("2.0 KB");
    expect(hoursLabel(3, "uk")).toBe("3 год");
  });

  it("newer languages format duration via Intl in their own language", () => {
    expect(duration(125 * 60_000, "de")).toMatch(/2 Std\..*05 Min\./);
    expect(duration(125 * 60_000, "ja")).toMatch(/2.*時間.*05.*分/);
  });

  it("Arabic and Bengali use digits 0–9, not native numerals", () => {
    expect(duration(125 * 60_000, "ar")).toMatch(/2.*05/);
    expect(formatDate("2026-12-04", "ar")).toMatch(/2026/);
    expect(fileSize(2048, "bn")).toMatch(/2/);
  });

  it("Japanese date is year-first and the field parses it back", () => {
    const ja = formatDate("2026-12-04", "ja");
    expect(ja.startsWith("2026")).toBe(true);
    expect(parseDate(ja)).toBe("2026-12-04");
    expect(datePlaceholder("zh-CN").startsWith("2026")).toBe(true);
  });

  it("German date is day-first and parses back", () => {
    const de = formatDate("2026-12-04", "de");
    expect(de.startsWith("04")).toBe(true);
    expect(parseDate(de)).toBe("2026-12-04");
  });

  it("the week starts on the language's customary day", () => {
    // 2026-12-04 is a Friday.
    expect(weekDays("2026-12-04", weekStart("uk"))[0]).toBe("2026-11-30");
    expect(weekDays("2026-12-04", weekStart("ja"))[0]).toBe("2026-11-29");
    expect(weekDays("2026-12-04", weekStart("ar"))[0]).toBe("2026-11-28");
    expect(rangeFor("week", "2026-12-04", undefined, weekStart("pt-BR")).from).toBe("2026-11-29");
    // December 2026 (zero-based month 11) starts on a Tuesday: with a Saturday start the grid begins on 28 November.
    expect(monthGrid(2026, 11, weekStart("ar"))[0].day).toBe("2026-11-28");
    expect(monthGrid(2026, 11)[0].day).toBe("2026-11-30");
  });

  it("calendar header day names start from the first day of the week", () => {
    const sun = weekdayShort("en", 0);
    expect(sun).toHaveLength(7);
    expect(sun[0]).toBe(weekdayShort("en", 1)[6]);
  });

  it('"N min ago" for newer languages uses Intl.RelativeTimeFormat', () => {
    expect(ago(Date.UTC(2026, 0, 1, 10), Date.UTC(2026, 0, 1, 10, 5), "es")).toMatch(/5/);
  });

  it("direction isolation: invisible FSI/PDI around the value", () => {
    expect(isolate("AB:CD")).toBe("⁨AB:CD⁩");
  });
});
