import { render, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { PlannerEvent } from "../api";

const app = {
  day: "2026-12-09",
  setDay: vi.fn(),
  rev: {},
  bump: vi.fn(),
  fail: vi.fn(),
  setOpenEventId: vi.fn(),
  settings: { plannerView: "week" } as Record<string, unknown>,
  setSetting: vi.fn(),
};
vi.mock("../state/app", () => ({ useApp: () => app }));
const ev = (id: number, h: number, m: number) =>
  ({
    id,
    title: `Подія ${id}`,
    startAt: new Date(2026, 11, 9, h, m).getTime(),
    status: "planned",
    reminders: [],
    repeat: null,
  }) as unknown as PlannerEvent;
const api = { events: vi.fn(async () => [] as PlannerEvent[]) };
vi.mock("../api", () => ({ api }));
vi.mock("../layout/Shell", () => ({ TopBar: () => null }));
vi.mock("../lib/platform", () => ({ useNarrow: () => false }));
vi.mock("../components/Calendar", () => ({ Calendar: () => null }));
vi.mock("../components/DayPanel", () => ({ DayPanel: () => null }));

const { default: Planner } = await import("./Planner");
const scrollTo = vi.fn();

beforeEach(() => {
  scrollTo.mockClear();
  Element.prototype.scrollTo = scrollTo as unknown as typeof Element.prototype.scrollTo;
});

describe("planner week view", () => {
  it("an event before 07:00 opens the week near it instead of hiding it above the edge", async () => {
    api.events.mockResolvedValueOnce([ev(1, 10, 0), ev(2, 5, 30)]);
    render(<Planner />);
    // Half an hour of margin above the earliest event: 05:00 x 0.8 px/min.
    await waitFor(() => expect(scrollTo).toHaveBeenLastCalledWith({ top: 5 * 60 * 0.8 }));
  });

  it("without early events it starts at 07:00 as before", async () => {
    api.events.mockResolvedValueOnce([ev(1, 10, 0)]);
    render(<Planner />);
    await waitFor(() => expect(scrollTo).toHaveBeenLastCalledWith({ top: 7 * 60 * 0.8 }));
  });
});
