import { describe, expect, it } from "vitest";
import type { PlannerEvent } from "../api";
import { atTime } from "./dates";
import { byDay, layoutDay, movedStart, weekDays, SLOT_MIN } from "./planner";

const ev = (id: number, day: string, time: string, extra: Partial<PlannerEvent> = {}): PlannerEvent => ({
  id,
  title: `подія ${id}`,
  kind: "event",
  startAt: atTime(day, time),
  day,
  status: "planned",
  createdAt: 0,
  updatedAt: 0,
  seriesId: null,
  repeat: null,
  repeatUntil: null,
  reminders: [],
  comments: [],
  ...extra,
});

describe("weekDays", () => {
  it("returns the Monday-based week containing the day", () => {
    expect(weekDays("2026-12-03")).toEqual([
      "2026-11-30",
      "2026-12-01",
      "2026-12-02",
      "2026-12-03",
      "2026-12-04",
      "2026-12-05",
      "2026-12-06",
    ]);
  });
  it("Sunday belongs to the week that started on the Monday before it", () => {
    expect(weekDays("2026-12-06")[0]).toBe("2026-11-30");
  });
});

describe("byDay", () => {
  it("groups events by day and sorts them by time", () => {
    const m = byDay([ev(1, "2026-12-01", "15:00"), ev(2, "2026-12-02", "09:00"), ev(3, "2026-12-01", "08:00")]);
    expect(m.get("2026-12-01")?.map((e) => e.id)).toEqual([3, 1]);
    expect(m.get("2026-12-02")?.map((e) => e.id)).toEqual([2]);
  });
});

describe("movedStart", () => {
  it("moving to another day keeps the same time", () => {
    expect(movedStart(atTime("2026-12-01", "15:20"), "2026-12-04")).toBe(atTime("2026-12-04", "15:20"));
  });
  it("moving to another day and time snaps the time to the grid step", () => {
    expect(movedStart(atTime("2026-12-01", "15:20"), "2026-12-04", 9 * 60 + 40)).toBe(atTime("2026-12-04", "09:30"));
    expect(SLOT_MIN).toBe(30);
  });
});

describe("layoutDay", () => {
  it("positions an event at the height of its time", () => {
    const [b] = layoutDay([ev(1, "2026-12-01", "09:30")]);
    expect(b.top).toBe(9.5 * 60);
    expect(b.col).toBe(0);
    expect(b.cols).toBe(1);
  });
  it("overlapping events sit side by side, not on top of each other", () => {
    const v = layoutDay([ev(1, "2026-12-01", "09:00"), ev(2, "2026-12-01", "09:15"), ev(3, "2026-12-01", "11:00")]);
    const pos = Object.fromEntries(v.map((b) => [b.event.id, [b.col, b.cols]]));
    expect(pos[1]).toEqual([0, 2]);
    expect(pos[2]).toEqual([1, 2]);
    expect(pos[3]).toEqual([0, 1]);
  });
});
