// Agent statistics: period totals from agent work per day and channel, plus costs from agent logs.
import type { AgentDay, FlowUsage } from "../api";
import { costOf, type Price } from "./costs";

export type AgentChannel = {
  channelId: number;
  name: string;
  ms: number;
  days: number;
  commits: number;
  /** Cost for the channel's folder; `null` if the channel is closed and its log can no longer be found. */
  cost: number | null;
  /** Other channels in the same folder: Claude Code keeps its cost log per folder, so their costs are shared. */
  sharedWith: string[];
};
export type AgentSummary = {
  perDay: number[];
  channels: AgentChannel[];
  totalMs: number;
  activeDays: number;
  commits: number;
  /** Sum over folders (each counted once); `null` if costs are entirely unknown. */
  cost: number | null;
  /** Models without a price in settings; their costs are not included in the sum. */
  unpriced: string[];
  /** The sum is incomplete: there are closed channels or models without a price. */
  partial: boolean;
};

/** Totals for `days` (in chart order). `usage` is cost rows per project folder (Claude Code logs per
 *  folder, not per channel), `folderOf` is the folder of each channel that still exists. Channels sorted by time, largest first. */
export function agentSummary(
  rows: AgentDay[],
  days: string[],
  usage: Map<string, FlowUsage[]>,
  folderOf: Map<number, string>,
  prices: Price[],
): AgentSummary {
  const index = new Map(days.map((d, i) => [d, i]));
  const perDay = days.map(() => 0);
  const by = new Map<number, AgentChannel & { seen: Set<string> }>();
  const lastDay = new Map<number, string>();
  for (const r of rows) {
    const i = index.get(r.day);
    if (i === undefined) continue;
    perDay[i] += r.activeMs;
    const c = by.get(r.channelId) ?? {
      channelId: r.channelId,
      name: r.name,
      ms: 0,
      days: 0,
      commits: 0,
      cost: null,
      sharedWith: [],
      seen: new Set<string>(),
    };
    c.ms += r.activeMs;
    c.commits += r.commits;
    if (r.activeMs > 0) c.seen.add(r.day);
    // Name from the last day: the channel may have been renamed.
    if (r.day >= (lastDay.get(r.channelId) ?? "")) {
      lastDay.set(r.channelId, r.day);
      c.name = r.name;
    }
    by.set(r.channelId, c);
  }
  const unpriced = new Set<string>();
  const folderCost = new Map<string, number>();
  for (const [folder, list] of usage) {
    let sum = 0;
    for (const u of list) {
      if (!index.has(u.day)) continue;
      const c = costOf(u, prices);
      if (c === null) unpriced.add(u.model);
      else sum += c;
    }
    folderCost.set(folder, sum);
  }
  const all = [...by.values()];
  for (const c of all) {
    const folder = folderOf.get(c.channelId);
    c.cost = folder !== undefined ? (folderCost.get(folder) ?? null) : null;
    c.sharedWith =
      folder === undefined ? [] : all.filter((o) => o !== c && folderOf.get(o.channelId) === folder).map((o) => o.name);
  }
  const channels = all.map(({ seen, ...c }) => ({ ...c, days: seen.size })).sort((a, b) => b.ms - a.ms);
  const used = new Set(
    channels.map((c) => folderOf.get(c.channelId)).filter((f): f is string => f !== undefined && folderCost.has(f)),
  );
  return {
    perDay,
    channels,
    totalMs: perDay.reduce((s, v) => s + v, 0),
    activeDays: perDay.filter((v) => v > 0).length,
    commits: channels.reduce((s, c) => s + c.commits, 0),
    cost: used.size ? [...used].reduce((s, f) => s + folderCost.get(f)!, 0) : null,
    unpriced: [...unpriced].sort(),
    partial: unpriced.size > 0 || channels.some((c) => c.cost === null),
  };
}

/** How many days of the cost log to read (counted back from today) to cover the period starting at `first`. */
export function usageDaysFor(first: string, today: string): number {
  const ms = Date.parse(`${today}T00:00:00Z`) - Date.parse(`${first}T00:00:00Z`);
  return Math.min(366, Math.max(1, Math.round(ms / 86_400_000) + 1));
}
