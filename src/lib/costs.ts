// Agent costs: money from tokens using a price table the user can change in settings.
// Prices are $ per 1M tokens, standard Anthropic API prices as of 2026-11. For Pro/Max subscriptions this is
// only an estimate: tokens are not billed there.
import type { FlowUsage } from "../api";
import { dayKey, parseDay } from "./dates";

export type Price = { model: string; input: number; output: number; write5m: number; write1h: number; read: number };

const p = (model: string, input: number, output: number, read: number): Price => ({
  model,
  input,
  output,
  write5m: +(input * 1.25).toFixed(4),
  write1h: input * 2,
  read,
});

export const DEFAULT_PRICES: Price[] = [
  p("claude-fable-5-2", 8, 40, 0.2),
  p("claude-mythos-5-2", 8, 40, 0.2),
  p("claude-fable-5", 10, 50, 1),
  p("claude-mythos-5", 10, 50, 1),
  p("claude-opus-5-5", 4, 20, 0.2),
  p("claude-opus-5", 5, 25, 0.5),
  p("claude-opus-4", 5, 25, 0.5),
  p("claude-sonnet-5-5", 2, 10, 0.1),
  p("claude-sonnet-5", 2, 10, 0.2),
  p("claude-sonnet-4", 3, 15, 0.3),
  p("claude-haiku-5-5", 0.1, 0.5, 0.01),
  p("claude-haiku-4", 1, 5, 0.1),
];

const num = (v: unknown) => (typeof v === "number" && Number.isFinite(v) && v >= 0 ? v : 0);

/** The table from settings; the standard one if not set. */
export function pricesFrom(v: unknown): Price[] {
  if (!Array.isArray(v)) return DEFAULT_PRICES;
  return v
    .filter((x) => x && typeof x.model === "string" && x.model.trim())
    .map((x) => ({
      model: String(x.model).trim(),
      input: num(x.input),
      output: num(x.output),
      write5m: num(x.write5m),
      write1h: num(x.write1h),
      read: num(x.read),
    }));
}

/** Model price: longest prefix match ("claude-opus-5" does not shadow "claude-opus-5-5"). */
export function priceFor(model: string, prices: Price[]): Price | undefined {
  return prices.filter((x) => model.startsWith(x.model)).sort((a, b) => b.model.length - a.model.length)[0];
}

/** Row cost in $; `null` if the model has no price. */
export function costOf(u: FlowUsage, prices: Price[]): number | null {
  const pr = priceFor(u.model, prices);
  if (!pr) return null;
  return (
    (u.input * pr.input +
      u.output * pr.output +
      u.cacheWrite5m * pr.write5m +
      u.cacheWrite1h * pr.write1h +
      u.cacheRead * pr.read) /
    1e6
  );
}

/** New tokens: input, cache writes and output, i.e. what the agent actually processed. Cache reads are not
 * included: the agent rereads the whole conversation from cache every time (hundreds of thousands of tokens per reply, 10x cheaper),
 * which would add up to tens of millions per day that say nothing about the amount of work. `cacheRead` shows them. */
export const tokensOf = (u: FlowUsage) => u.input + u.output + u.cacheWrite5m + u.cacheWrite1h;

export type DayCost = { day: string; tokens: number; cached: number; cost: number; unpriced: string[] };

/** Per-day totals (newest first). */
export function byDay(rows: FlowUsage[], prices: Price[]): DayCost[] {
  const m = new Map<string, DayCost>();
  for (const r of rows) {
    const d = m.get(r.day) ?? { day: r.day, tokens: 0, cached: 0, cost: 0, unpriced: [] };
    d.tokens += tokensOf(r);
    d.cached += r.cacheRead;
    const c = costOf(r, prices);
    if (c === null) {
      if (!d.unpriced.includes(r.model)) d.unpriced.push(r.model);
    } else d.cost += c;
    m.set(r.day, d);
  }
  return [...m.values()].sort((a, b) => b.day.localeCompare(a.day));
}

export const money = (v: number) => (v >= 100 ? `$${v.toFixed(0)}` : v >= 1 ? `$${v.toFixed(2)}` : `$${v.toFixed(3)}`);
export const compactTokens = (n: number) =>
  n >= 1e6 ? `${(n / 1e6).toFixed(1)}M` : n >= 1e3 ? `${(n / 1e3).toFixed(0)}K` : String(n);

/** Totals for the last `days` days (including `today`) for the Tokens card in Flow. `cacheShare` is the share
 * of input read from cache (0–1): the higher it is, the cheaper the conversation. */
export type Summary = { tokens: number; output: number; cached: number; cost: number; cacheShare: number };

export function summary(rows: FlowUsage[], prices: Price[], days: number, today: string): Summary {
  const from = shiftDay(today, 1 - days);
  const s: Summary = { tokens: 0, output: 0, cached: 0, cost: 0, cacheShare: 0 };
  let input = 0;
  let read = 0;
  for (const r of rows) {
    if (r.day < from || r.day > today) continue;
    s.tokens += tokensOf(r);
    s.output += r.output;
    s.cached += r.cacheRead;
    s.cost += costOf(r, prices) ?? 0;
    input += r.input + r.cacheWrite5m + r.cacheWrite1h + r.cacheRead;
    read += r.cacheRead;
  }
  s.cacheShare = input ? read / input : 0;
  return s;
}

/** Seven bars of the Week card: tokens for each of the last 7 days, oldest first, ending with `today`. */
export function weekBars(rows: FlowUsage[], today: string): { day: string; tokens: number }[] {
  const bars = Array.from({ length: 7 }, (_, i) => ({ day: shiftDay(today, i - 6), tokens: 0 }));
  for (const r of rows) {
    const b = bars.find((x) => x.day === r.day);
    if (b) b.tokens += tokensOf(r);
  }
  return bars;
}

function shiftDay(day: string, by: number): string {
  const d = parseDay(day);
  d.setDate(d.getDate() + by);
  return dayKey(d);
}
