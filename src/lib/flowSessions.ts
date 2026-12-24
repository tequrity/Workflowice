// Agent sessions in the Flow channel menu: which agent can do what, and when a conversation counts as long.
import type { AgentSession, FlowChannel } from "../api";
import { localeOf, type Lang } from "../i18n";

/** The agent's own command that compacts its conversation, typed into its prompt; agents without one get no item. */
const COMPACT: Record<string, string> = {
  claude: "/compact",
  codex: "/compact",
  gemini: "/compress",
  opencode: "/compact",
};

export function compactCommand(agent: string): string | null {
  return COMPACT[agent] ?? null;
}

/** Channels with an agent CLI (not a plain terminal, a custom command or the own agent). */
export function isAgentCli(c: Pick<FlowChannel, "agent" | "command">): boolean {
  return c.agent !== "custom" && c.agent !== "local";
}

/** Context (tokens) past which the channel suggests a new session or compacting: agents get noticeably worse long
 *  before their window is full. */
export const LONG_CONTEXT = 120_000;
/** Without a token count: a session file this big (bytes) is a long conversation. */
export const LONG_FILE = 6 * 1024 * 1024;

export function isLong(latest: Pick<AgentSession, "bytes"> | undefined, contextTokens: number | null): boolean {
  if (contextTokens !== null) return contextTokens >= LONG_CONTEXT;
  return (latest?.bytes ?? 0) >= LONG_FILE;
}

/** A short size for the session list: "12 KB", "3.4 MB". */
/** A session's size in the interface language: "402 КБ", "1,8 МБ", "1.8 MB". */
export function sizeLabel(bytes: number, lang: Lang): string {
  const mb = bytes >= 1024 * 1024;
  return new Intl.NumberFormat(localeOf(lang), {
    style: "unit",
    unit: mb ? "megabyte" : "kilobyte",
    unitDisplay: "short",
    maximumFractionDigits: mb ? 1 : 0,
  }).format(mb ? bytes / 1024 / 1024 : Math.max(1, Math.round(bytes / 1024)));
}

/** Name of a copy of a channel: "Site" → "Site (2)", "Site (2)" → "Site (3)", skipping names already taken. */
export function copyName(name: string, taken: string[]): string {
  const m = /^(.*) \((\d+)\)$/.exec(name);
  const base = m ? m[1] : name;
  let n = m ? Number(m[2]) + 1 : 2;
  while (taken.includes(`${base} (${n})`)) n++;
  return `${base} (${n})`;
}
