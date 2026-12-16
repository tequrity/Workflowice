import { describe, expect, it } from "vitest";
import { barPath, countTicks, lastDayUpTo, niceTicks, smoothPath, trailingMedian } from "./chart";

describe("trailingMedian", () => {
  it("counts only working days, so empty days do not pull the median to zero", () => {
    expect(trailingMedian([0, 0, 8, 0, 10, 12], 7)).toEqual([null, null, 8, 8, 9, 10]);
  });
  it("no line after `last` (today), so the median does not extend into future days", () => {
    expect(trailingMedian([8, 10, 0, 0], 7, 1)).toEqual([8, 9, null, null]);
  });
  it("the window slides: days older than 7 are not counted", () => {
    expect(trailingMedian([20, 0, 0, 0, 0, 0, 0, 0, 4], 7).slice(-2)).toEqual([null, 4]);
  });
});

describe("niceTicks", () => {
  it("round hour scale without '100 h'", () => {
    expect(niceTicks(11.5)).toEqual([0, 4, 8, 12]);
    expect(niceTicks(2.2)).toEqual([0, 1, 2, 3]);
    expect(niceTicks(0)).toEqual([0, 1]);
  });
  it("counters are integers", () => {
    expect(countTicks(3)).toEqual([0, 1, 2, 3]);
    expect(countTicks(16)).toEqual([0, 5, 10, 15, 20]);
  });
});

describe("smoothPath", () => {
  it("gaps stay gaps", () => {
    const d = smoothPath([[0, 10], [10, 5], null, [30, 5], [40, 8]]);
    expect(d.match(/M/g)?.length).toBe(2);
  });
  it("does not overshoot neighbouring values", () => {
    const d = smoothPath([
      [0, 10],
      [10, 10],
      [20, 0],
      [30, 0],
    ]);
    const ys = [...d.matchAll(/(-?[\d.]+),(-?[\d.]+)/g)].map((m) => Number(m[2]));
    expect(Math.min(...ys)).toBeGreaterThanOrEqual(0);
    expect(Math.max(...ys)).toBeLessThanOrEqual(10);
  });
});

describe("barPath", () => {
  it("an empty day has no bar", () => expect(barPath(0, 10, 8, 0)).toBe(""));
  it("flat bottom (from the axis), rounded top", () =>
    expect(barPath(0, 0, 10, 20)).toBe("M0,20V4Q0,0 4,0H6Q10,0 10,4V20Z"));
});

describe("lastDayUpTo", () => {
  it("the last day not later than today; a period entirely in the future gives -1", () => {
    expect(lastDayUpTo(["2026-12-05", "2026-12-06", "2026-12-07"], "2026-12-06")).toBe(1);
    expect(lastDayUpTo(["2026-12-07"], "2026-12-06")).toBe(-1);
    expect(lastDayUpTo(["2026-12-01", "2026-12-02"], "2026-12-06")).toBe(1);
  });
});
