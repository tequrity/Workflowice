import { describe, expect, it } from "vitest";
import { formatDate, parseDate, parseTime, stepTime } from "./dateField";

describe("date field: display and parsing independent of the system locale", () => {
  it("shows 04.12.2026 in Ukrainian and 04/12/2026 in English, not the system's 12/04/2026", () => {
    expect(formatDate("2026-12-04", "uk")).toBe("04.12.2026");
    expect(formatDate("2026-12-04", "en")).toBe("04/12/2026");
  });
  it("understands day-first with dot, slash or hyphen and a two-digit year", () => {
    expect(parseDate("4.12.2026")).toBe("2026-12-04");
    expect(parseDate("04/12/26")).toBe("2026-12-04");
    expect(parseDate("4-12-2026")).toBe("2026-12-04");
    expect(parseDate("2026-12-04")).toBe("2026-12-04");
  });
  it("rejects a nonexistent date", () => {
    expect(parseDate("31.02.2026")).toBeNull();
    expect(parseDate("завтра")).toBeNull();
    expect(parseDate("")).toBeNull();
  });
});

describe("time field: always 24-hour", () => {
  it("understands 17:00, 9:5, 930 and 1730", () => {
    expect(parseTime("17:00")).toBe("17:00");
    expect(parseTime("9:5")).toBe("09:05");
    expect(parseTime("930")).toBe("09:30");
    expect(parseTime("1730")).toBe("17:30");
    expect(parseTime("9")).toBe("09:00");
  });
  it("rejects 25:00 and 5 PM", () => {
    expect(parseTime("25:00")).toBeNull();
    expect(parseTime("5 PM")).toBeNull();
  });
  it("up/down arrows step by 15 min to the nearest quarter and stay within the day", () => {
    expect(stepTime("09:07", 1)).toBe("09:15");
    expect(stepTime("09:07", -1)).toBe("09:00");
    expect(stepTime("09:15", 1)).toBe("09:30");
    expect(stepTime("23:50", 1)).toBe("23:59");
    expect(stepTime("00:05", -1)).toBe("00:00");
  });
});
