import { clock, duration, eventTimerMs, fileSize, median, rollingMedian, splitOffset, taskTotalMs } from "./format";

describe("format", () => {
  it("computes task time with pauses and an open interval", () => {
    const t = {
      intervals: [
        { start: 0, end: 60_000 },
        { start: 120_000, end: null },
      ],
    };
    expect(taskTotalMs(t, 180_000)).toBe(120_000);
  });
  it("shows the timer as h:mm:ss", () => {
    expect(clock(65_000)).toBe("1:05");
    expect(clock(3_725_000)).toBe("1:02:05");
  });
  it("writes duration in human language", () => {
    expect(duration(125 * 60_000, "uk")).toBe("2 год 05 хв");
    expect(duration(45 * 60_000, "en")).toBe("45 min");
  });
  it("formats file size", () => {
    expect(fileSize(1536, "uk")).toBe("1,5 КБ");
    expect(fileSize(10, "en")).toBe("10 B");
  });
  it("computes a rolling median", () => {
    expect(rollingMedian([1, 9, 2, 8], 3)).toEqual([1, 5, 2, 8]);
    expect(median([3, 1, 2])).toBe(2);
    expect(median([])).toBe(0);
  });
  it("splits a reminder into convenient units", () => {
    expect(splitOffset(2880)).toEqual({ n: 2, unit: "day" });
    expect(splitOffset(10080)).toEqual({ n: 1, unit: "week" });
    expect(splitOffset(90)).toEqual({ n: 90, unit: "min" });
    expect(splitOffset(0)).toEqual({ n: 0, unit: "min" });
  });
});

describe('"In progress" event timer', () => {
  it("adds the current segment to the accumulated time; when paused, only the accumulated time", () => {
    expect(eventTimerMs({ doneMs: 60_000, since: 1_000 }, 31_000)).toBe(90_000);
    expect(eventTimerMs({ doneMs: 60_000, since: null }, 31_000)).toBe(60_000);
    expect(eventTimerMs({ doneMs: 0, since: 5_000 }, 1_000)).toBe(0);
  });
});
