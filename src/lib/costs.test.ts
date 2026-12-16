import { describe, expect, it } from "vitest";
import type { FlowUsage } from "../api";
import { byDay, compactTokens, costOf, DEFAULT_PRICES, money, priceFor, pricesFrom, summary, weekBars } from "./costs";

const u = (day: string, model: string, o: Partial<FlowUsage> = {}): FlowUsage => ({
  day,
  model,
  requests: 1,
  input: 0,
  output: 0,
  cacheWrite5m: 0,
  cacheWrite1h: 0,
  cacheRead: 0,
  ...o,
});

describe("agent costs", () => {
  it("picks the most specific model price", () => {
    expect(priceFor("claude-opus-5-5", DEFAULT_PRICES)?.input).toBe(4);
    expect(priceFor("claude-opus-5", DEFAULT_PRICES)?.input).toBe(5);
    expect(priceFor("claude-opus-4-8", DEFAULT_PRICES)?.input).toBe(5);
    expect(priceFor("gpt-x", DEFAULT_PRICES)).toBeUndefined();
  });

  it("charges each token kind at its own price", () => {
    const r = u("2026-12-02", "claude-opus-5-5", {
      input: 1e6,
      output: 1e6,
      cacheWrite5m: 1e6,
      cacheWrite1h: 1e6,
      cacheRead: 1e6,
    });
    expect(costOf(r, DEFAULT_PRICES)).toBeCloseTo(4 + 20 + 5 + 8 + 0.2);
    expect(costOf(u("2026-12-02", "невідома"), DEFAULT_PRICES)).toBeNull();
  });

  it("sums by day and names models without a price", () => {
    const d = byDay(
      [
        u("2026-12-01", "claude-haiku-5-5", { output: 2e6 }),
        u("2026-12-02", "claude-opus-5-5", { input: 1e6 }),
        u("2026-12-02", "local-model", { input: 10 }),
      ],
      DEFAULT_PRICES,
    );
    expect(d.map((x) => x.day)).toEqual(["2026-12-02", "2026-12-01"]);
    expect(d[0]).toMatchObject({ tokens: 1_000_010, cost: 4, unpriced: ["local-model"] });
    expect(d[1].cost).toBeCloseTo(1);
  });

  it("a custom price table from settings is cleaned of junk", () => {
    expect(pricesFrom(undefined)).toBe(DEFAULT_PRICES);
    expect(pricesFrom([{ model: " my ", input: "x", output: 2 }, { model: "" }, null])).toEqual([
      { model: "my", input: 0, output: 2, write5m: 0, write1h: 0, read: 0 },
    ]);
  });

  it("formats money and tokens compactly", () => {
    expect([money(0.0123), money(4.5), money(250.4)]).toEqual(["$0.012", "$4.50", "$250"]);
    expect([compactTokens(950), compactTokens(12_300), compactTokens(2_450_000)]).toEqual(["950", "12K", "2.5M"]);
  });

  it("the summary uses only the period's days and computes the cache share of input", () => {
    const rows = [
      u("2026-12-04", "claude-opus-5-5", { input: 100, cacheRead: 300, output: 50 }),
      u("2026-12-03", "claude-opus-5-5", { input: 1_000_000 }),
      u("2026-11-20", "claude-opus-5-5", { input: 9 }),
    ];
    const today = summary(rows, DEFAULT_PRICES, 1, "2026-12-04");
    expect(today).toMatchObject({ tokens: 150, output: 50, cached: 300, cacheShare: 0.75 });
    expect(summary(rows, DEFAULT_PRICES, 7, "2026-12-04").cost).toBeCloseTo(4 + (100 * 4 + 50 * 20 + 300 * 0.2) / 1e6);
    expect(summary([], DEFAULT_PRICES, 30, "2026-12-04")).toEqual({
      tokens: 0,
      output: 0,
      cached: 0,
      cost: 0,
      cacheShare: 0,
    });
  });

  it("cache reads are not added to tokens but shown separately", () => {
    // A long conversation: 400 replies, each rereading 200K of context from cache.
    const r = u("2026-12-04", "claude-opus-5-5", {
      input: 1_000,
      output: 300_000,
      cacheWrite1h: 1_200_000,
      cacheRead: 80_000_000,
    });
    const s = summary([r], DEFAULT_PRICES, 1, "2026-12-04");
    expect([compactTokens(s.tokens), compactTokens(s.cached)]).toEqual(["1.5M", "80.0M"]);
    expect(byDay([r], DEFAULT_PRICES)[0]).toMatchObject({ tokens: 1_501_000, cached: 80_000_000 });
    expect(weekBars([r], "2026-12-04")[6].tokens).toBe(1_501_000);
  });

  it("week is seven days up to today, across a month boundary, with empty days as zero", () => {
    const bars = weekBars(
      [u("2026-12-01", "m", { output: 5 }), u("2026-12-01", "n", { input: 2 }), u("2026-11-20", "m", { output: 9 })],
      "2026-12-03",
    );
    expect(bars.map((b) => b.day)).toEqual([
      "2026-11-27",
      "2026-11-28",
      "2026-11-29",
      "2026-11-30",
      "2026-12-01",
      "2026-12-02",
      "2026-12-03",
    ]);
    expect(bars.map((b) => b.tokens)).toEqual([0, 0, 0, 0, 7, 0, 0]);
  });
});
