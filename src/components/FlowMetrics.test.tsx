import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { FlowChannel, FlowUsage } from "../api";
import { today } from "../lib/dates";

const flowUsage = vi.fn<(id: number, days: number) => Promise<FlowUsage[]>>();
vi.mock("../api", () => ({ api: { flowUsage: (id: number, days: number) => flowUsage(id, days) } }));
// Live settings: setSetting changes settings and re-renders (like the real AppProvider).
vi.mock("../state/app", async () => {
  const { useState } = await import("react");
  return {
    useApp: () => {
      const [settings, set] = useState<Record<string, unknown>>({});
      return { settings, lang: "uk", setSetting: async (k: string, v: unknown) => set((s) => ({ ...s, [k]: v })) };
    },
  };
});
const { FlowMetrics } = await import("./FlowMetrics");

const ch = (o: Partial<FlowChannel> = {}): FlowChannel =>
  ({
    id: 1,
    name: "Workflowice",
    dir: "/p/w",
    agent: "claude",
    command: "",
    running: true,
    exit: null,
    tmux: true,
    ...o,
  }) as FlowChannel;
const row = (o: Partial<FlowUsage>): FlowUsage => ({
  day: today(),
  model: "claude-opus-5-5",
  requests: 1,
  input: 0,
  output: 0,
  cacheWrite5m: 0,
  cacheWrite1h: 0,
  cacheRead: 0,
  ...o,
});

function setup(channel: FlowChannel) {
  const on = { start: vi.fn(), stop: vi.fn(), costs: vi.fn() };
  render(<FlowMetrics channel={channel} onStart={on.start} onStop={on.stop} onCosts={on.costs} />);
  return on;
}

describe("Flow channel metrics", () => {
  it("for Claude: cache share in the ring and today's total", async () => {
    flowUsage.mockResolvedValue([row({ input: 250, cacheRead: 750, output: 40 })]);
    setup(ch());
    expect(await screen.findByRole("img", { name: "75% входу з кешу" })).toBeTruthy();
    expect(flowUsage).toHaveBeenCalledWith(1, 30);
    expect(screen.getByLabelText("Нові токени за останні 7 днів").querySelectorAll(".mcol")).toHaveLength(7);
    // 250 new + 40 output; 750 re-read from cache — separately, not counted in tokens.
    expect(screen.getByText("290").closest("span")?.textContent).toContain("нових");
    expect(screen.getByText("750").closest("span")?.textContent).toContain("перечитано");
  });

  it("token crystal (Ice Citadel): as many of the 60 ticks light up as the cache share, and brightness (--lv) is the same share", async () => {
    flowUsage.mockResolvedValue([row({ input: 250, cacheRead: 750, output: 40 })]);
    setup(ch());
    const ring = await screen.findByRole("img", { name: "75% входу з кешу" });
    expect(ring.querySelectorAll(".xtal line")).toHaveLength(60);
    expect(ring.querySelectorAll(".xtal line.on")).toHaveLength(45);
    expect(ring.querySelectorAll(".xtal .facet")).toHaveLength(6);
    expect(ring.closest<HTMLElement>(".mring")!.style.getPropertyValue("--lv")).toBe("0.75");
  });

  it("the period from Controls changes the total in the Tokens card", async () => {
    const old = new Date();
    old.setDate(old.getDate() - 3);
    const day = `${old.getFullYear()}-${String(old.getMonth() + 1).padStart(2, "0")}-${String(old.getDate()).padStart(2, "0")}`;
    flowUsage.mockResolvedValue([row({ input: 100 }), row({ day, input: 900 })]);
    setup(ch());
    await screen.findByText("100");
    fireEvent.click(screen.getByRole("button", { name: "7 днів" }));
    await waitFor(() => expect(screen.getByText("1K")).toBeTruthy());
  });

  it("for other agents and the terminal — only Controls, spending is not read", () => {
    flowUsage.mockClear();
    setup(ch({ agent: "codex" }));
    expect(screen.queryByLabelText("Токени")).toBeNull();
    expect(screen.queryByRole("button", { name: /Витрати/ })).toBeNull();
    expect(screen.getByLabelText("Керування")).toBeTruthy();
    expect(flowUsage).not.toHaveBeenCalled();
  });

  it("running — Stop, stopped — Start; spending opens the details", async () => {
    flowUsage.mockResolvedValue([]);
    const on = setup(ch());
    fireEvent.click(screen.getByRole("button", { name: /Зупинити/ }));
    fireEvent.click(screen.getByRole("button", { name: /Витрати/ }));
    expect(on.stop).toHaveBeenCalledOnce();
    expect(on.costs).toHaveBeenCalledOnce();
    const off = setup(ch({ id: 2, running: false }));
    fireEvent.click(screen.getAllByRole("button", { name: /Почати/ })[0]);
    expect(off.start).toHaveBeenCalledOnce();
  });
});
