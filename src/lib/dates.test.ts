import { addDays, atTime, dayKey, defaultEventStart, lastDays, monthGrid, monthRange, rollDay } from "./dates";

describe("dates", () => {
  it('at midnight "today" rolls over to the new day, while a deliberately chosen day stays', () => {
    expect(rollDay("2026-12-05", "2026-12-05", "2026-12-06")).toBe("2026-12-06");
    expect(rollDay("2026-12-01", "2026-12-05", "2026-12-06")).toBe("2026-12-01");
    expect(rollDay("2026-12-05", "2026-12-05", "2026-12-05")).toBe("2026-12-05");
  });

  it("builds a Monday-first month grid", () => {
    const g = monthGrid(2026, 10); // November 2026, the 1st is a Sunday
    expect(g).toHaveLength(42);
    expect(g[0]).toEqual({ day: "2026-10-26", inMonth: false });
    expect(g[6]).toEqual({ day: "2026-11-01", inMonth: true });
  });
  it("returns month bounds", () => {
    expect(monthRange(2026, 1)).toEqual(["2026-02-01", "2026-02-28"]);
  });
  it("counts days across a month boundary", () => {
    expect(addDays("2026-11-30", 1)).toBe("2026-12-01");
    expect(lastDays("2026-12-02", 3)).toEqual(["2026-11-30", "2026-12-01", "2026-12-02"]);
  });
  it("converts day and time to a timestamp", () => {
    expect(dayKey(new Date(atTime("2026-11-30", "09:05")))).toBe("2026-11-30");
    expect(new Date(atTime("2026-11-30", "09:05")).getMinutes()).toBe(5);
  });
});

describe("default start of a new event", () => {
  it("the next full hour of the same day", () => {
    expect(defaultEventStart("2026-12-03", new Date(2026, 11, 3, 14, 20))).toEqual({
      date: "2026-12-03",
      time: "15:00",
    });
  });
  it("after 23:00 today it is tomorrow at 00:00, not the midnight already past", () => {
    expect(defaultEventStart("2026-12-03", new Date(2026, 11, 3, 23, 40))).toEqual({
      date: "2026-12-04",
      time: "00:00",
    });
  });
  it("for another selected day the date stays selected", () => {
    expect(defaultEventStart("2026-12-10", new Date(2026, 11, 3, 23, 40))).toEqual({
      date: "2026-12-10",
      time: "00:00",
    });
  });
});
