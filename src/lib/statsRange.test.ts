import { describe, expect, it } from "vitest";
import { MAX_DAYS, daysOf, normalizeRange, rangeFor, rangeLabel, shiftAnchor, shiftRange } from "./statsRange";

describe("stats period", () => {
  it("day is just that day", () =>
    expect(rangeFor("day", "2026-12-04")).toEqual({ from: "2026-12-04", to: "2026-12-04" }));
  it("week runs Monday to Sunday, even when Sunday is picked", () => {
    expect(rangeFor("week", "2026-12-04")).toEqual({ from: "2026-11-30", to: "2026-12-06" });
    expect(rangeFor("week", "2026-12-06")).toEqual({ from: "2026-11-30", to: "2026-12-06" });
  });
  it("month is a calendar month", () =>
    expect(rangeFor("month", "2026-02-14")).toEqual({ from: "2026-02-01", to: "2026-02-28" }));
  it("90 days ends on the picked day inclusive", () => expect(daysOf(rangeFor("90", "2026-12-04"))).toHaveLength(90));
  it("custom without a saved range is the last 30 days; a reversed range is ordered", () => {
    expect(daysOf(rangeFor("custom", "2026-12-04"))).toHaveLength(30);
    expect(rangeFor("custom", "x", { from: "2026-12-04", to: "2026-11-01" })).toEqual({
      from: "2026-11-01",
      to: "2026-12-04",
    });
  });
  it("custom longer than the limit is trimmed from the start", () => {
    const r = normalizeRange("2020-01-01", "2026-12-04");
    expect(r.to).toBe("2026-12-04");
    expect(daysOf(r)).toHaveLength(MAX_DAYS);
  });
  it("arrows: month keeps the day number and clamps the 31st to the end of a shorter month", () => {
    expect(shiftAnchor("month", "2026-03-31", -1)).toBe("2026-02-28");
    expect(shiftAnchor("month", "2026-12-04", 1)).toBe("2027-01-04");
    expect(shiftAnchor("week", "2026-12-04", -1)).toBe("2026-11-27");
    expect(shiftAnchor("day", "2026-01-01", -1)).toBe("2025-12-31");
  });
  it("a custom range shifts by its own length", () => {
    expect(shiftRange({ from: "2026-12-01", to: "2026-12-07" }, -1)).toEqual({ from: "2026-11-24", to: "2026-11-30" });
  });
  it("labels: month as a word, different years show the year on both sides", () => {
    expect(rangeLabel("month", rangeFor("month", "2026-12-04"), "uk")).toMatch(/груд/);
    expect(rangeLabel("custom", { from: "2025-12-29", to: "2026-01-04" }, "uk")).toMatch(/2025.*–.*2026/);
  });
  it("a DST transition neither drops nor duplicates a day", () => {
    expect(daysOf({ from: "2026-03-28", to: "2026-03-31" })).toEqual([
      "2026-03-28",
      "2026-03-29",
      "2026-03-30",
      "2026-03-31",
    ]);
  });
});
