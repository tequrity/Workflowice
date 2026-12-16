import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

const app = {
  day: "2026-12-06",
  setDay: vi.fn(),
  settings: { statsPeriod: "custom", statsView: "me" } as Record<string, unknown>,
  setSetting: vi.fn(async () => {}),
  range: { from: "2026-12-01", to: "2026-12-06" } as { from: string; to: string },
  setRange: vi.fn((r: { from: string; to: string }) => {
    app.range = r;
  }),
  rev: {},
  fail: vi.fn(),
};
vi.mock("../state/app", () => ({ useApp: () => app }));
vi.mock("../api", () => ({ api: { stats: vi.fn(async () => []), statsDayTasks: vi.fn(async () => []) } }));
vi.mock("../layout/Shell", () => ({ TopBar: () => null }));
vi.mock("../components/AgentStats", () => ({ AgentStats: () => null }));

const { default: Stats } = await import("./Stats");

describe("custom statistics period", () => {
  it("'from' later than 'to' explains it in text, not only with a red border", () => {
    const { rerender } = render(<Stats />);
    const from = screen.getByRole("textbox", { name: "з" });
    fireEvent.change(from, { target: { value: "10.12.2026" } });
    fireEvent.blur(from);
    expect(app.setRange).toHaveBeenLastCalledWith({ from: "2026-12-06", to: "2026-12-10" });
    rerender(<Stats />);
    expect(screen.getByRole("status").textContent).toMatch(/місцями/);
  });
});
