import { describe, expect, it } from "vitest";
import { dayChanged, fromLocalInput, localDay, toLocalInput } from "./overnight";

describe("work not finished the day before", () => {
  it("input field time is local and round-trips losslessly to the minute", () => {
    const ms = new Date(2026, 11, 2, 19, 5).getTime();
    expect(toLocalInput(ms)).toBe("2026-12-02T19:05");
    expect(fromLocalInput("2026-12-02T19:05")).toBe(ms);
  });

  it("an incomplete field value does not become a time", () => {
    expect(fromLocalInput("")).toBeNull();
    expect(fromLocalInput("2026-12-02")).toBeNull();
  });

  it("asks again only on a new day", () => {
    const evening = new Date(2026, 11, 2, 23, 50).getTime();
    const night = new Date(2026, 11, 3, 0, 10).getTime();
    expect(dayChanged(localDay(evening), evening)).toBe(false);
    expect(dayChanged(localDay(evening), night)).toBe(true);
    expect(dayChanged(null, night)).toBe(true);
  });
});
