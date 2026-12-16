import { describe, expect, it } from "vitest";
import type { AgentDay, FlowUsage } from "../api";
import { agentSummary, usageDaysFor } from "./agentStats";

const H = 3_600_000;
const row = (day: string, channelId: number, name: string, h: number, commits = 0): AgentDay => ({
  day,
  channelId,
  name,
  activeMs: h * H,
  commits,
});
const use = (day: string, input: number): FlowUsage => ({
  day,
  model: "claude-opus-5-5",
  requests: 1,
  input,
  output: 0,
  cacheWrite5m: 0,
  cacheWrite1h: 0,
  cacheRead: 0,
});
const prices = [{ model: "claude-opus-5-5", input: 5, output: 25, write5m: 6.25, write1h: 10, read: 0.5 }];

describe("agentSummary", () => {
  const days = ["2026-12-01", "2026-12-02", "2026-12-03"];
  const rows = [
    row("2026-12-01", 1, "Bakery", 2, 3),
    row("2026-12-02", 1, "Bakery", 1),
    row("2026-12-02", 2, "Workflowice", 4, 5),
    row("2026-11-20", 2, "Workflowice", 9),
  ];
  it("time per day and channel; days outside the period are not counted", () => {
    const s = agentSummary(rows, days, new Map(), new Map(), prices);
    expect(s.perDay).toEqual([2 * H, 5 * H, 0]);
    expect(s.totalMs).toBe(7 * H);
    expect(s.activeDays).toBe(2);
    expect(s.commits).toBe(8);
    expect(s.channels.map((c) => [c.name, c.ms / H, c.days, c.commits])).toEqual([
      ["Workflowice", 4, 1, 5],
      ["Bakery", 3, 2, 3],
    ]);
  });
  const folders = new Map([
    [1, "/p/bakery"],
    [2, "/p/wf"],
  ]);
  it("costs only for period days; a closed channel without a log is unknown and the total is marked incomplete", () => {
    const s = agentSummary(
      rows,
      days,
      new Map([["/p/bakery", [use("2026-12-01", 1_000_000), use("2026-11-01", 1_000_000)]]]),
      new Map([[1, "/p/bakery"]]),
      prices,
    );
    expect(s.channels.find((c) => c.channelId === 1)?.cost).toBe(5);
    expect(s.channels.find((c) => c.channelId === 2)?.cost).toBeNull();
    expect(s.cost).toBe(5);
    expect(s.partial).toBe(true);
  });
  it("without cost logs the total is unknown", () =>
    expect(agentSummary(rows, days, new Map(), new Map(), prices).cost).toBeNull());
  it("two channels in one folder count the folder's costs once", () => {
    const shared = new Map([
      [1, "/p/same"],
      [2, "/p/same"],
    ]);
    const s = agentSummary(rows, days, new Map([["/p/same", [use("2026-12-02", 2_000_000)]]]), shared, prices);
    expect(s.cost).toBe(10);
    expect(s.channels.every((c) => c.cost === 10 && c.sharedWith.length === 1)).toBe(true);
    expect(s.partial).toBe(false);
  });
  it("a model without a price is not silently counted as $0; it is surfaced", () => {
    const odd = { ...use("2026-12-01", 1_000_000), model: "якась-нова" };
    const s = agentSummary(
      rows,
      days,
      new Map([
        ["/p/bakery", [odd]],
        ["/p/wf", []],
      ]),
      folders,
      prices,
    );
    expect(s.unpriced).toEqual(["якась-нова"]);
    expect(s.partial).toBe(true);
  });
  it("a renamed channel appears under its latest name", () => {
    const r = [row("2026-12-01", 1, "Стара", 1), row("2026-12-03", 1, "Нова", 1)];
    expect(agentSummary(r, days, new Map(), new Map(), prices).channels[0].name).toBe("Нова");
  });
});

describe("usageDaysFor", () => {
  it("from period start through today inclusive", () => expect(usageDaysFor("2026-11-05", "2026-12-04")).toBe(30));
  it("a future or current day selected yields at least one day", () =>
    expect(usageDaysFor("2026-12-05", "2026-12-04")).toBe(1));
});
