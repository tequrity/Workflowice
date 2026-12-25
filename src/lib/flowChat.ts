// Channel chat: the agent's conversation drawn by the app (from the agent's own session file), while the agent keeps
// running as the real CLI in its terminal. Pure helpers, so they can be tested without the page.
import type { FeedItem, FeedView, FlowChannel } from "../api";
import { isAgentCli } from "./flowSessions";

/** How a channel is shown: the app's chat or the agent's own terminal. */
export type ChannelView = "chat" | "terminal";

const VIEW_KEY = "flowView";

function views(): Record<string, ChannelView> {
  try {
    return JSON.parse(localStorage.getItem(VIEW_KEY) ?? "{}") as Record<string, ChannelView>;
  } catch {
    return {};
  }
}

/** The view chosen for the channel; agent CLIs open as a chat, everything else is a terminal. */
export function viewOf(ch: Pick<FlowChannel, "id" | "agent" | "command">): ChannelView {
  if (!isAgentCli(ch)) return "terminal";
  return views()[ch.id] ?? "chat";
}

export function setViewOf(id: number, v: ChannelView) {
  localStorage.setItem(VIEW_KEY, JSON.stringify({ ...views(), [id]: v }));
}

/** The page's items after a feed answer: unchanged, or replaced from `start` on. */
export function mergeFeed(prev: FeedItem[], v: FeedView): FeedItem[] {
  if (!v.items) return prev;
  return [...prev.slice(0, v.start), ...v.items];
}

/** Which session the chat follows, per channel: one the person picked, or a fresh one after "New session" (until the
 *  agent writes it, the folder's latest is still the old session, which mustn't show). */
export type Pin = { session: string } | { fresh: true; old: string | null };
/** By the channel's id, or for one on another computer by `channelKey`. */
const pins = new Map<number | string, Pin>();

export function pinOf(id: number | string): Pin | undefined {
  return pins.get(id);
}
export function setPin(id: number | string, pin: Pin | undefined) {
  if (pin) pins.set(id, pin);
  else pins.delete(id);
}

/** The session to ask for, given the pin. */
export function askedSession(pin: Pin | undefined): string | null {
  return pin && "session" in pin ? pin.session : null;
}

/** Whether a feed answer is the old session a "New session" left behind (shown as an empty chat). */
export function isLeftBehind(pin: Pin | undefined, session: string | null): boolean {
  return !!pin && "fresh" in pin && session !== null && session === pin.old;
}

/** The agent's live status line on its screen ("✻ Thinking… (12s · esc to interrupt)"), without frame characters. */
export function statusLine(screen: string[]): string | null {
  for (let i = screen.length - 1; i >= 0; i--) {
    const l = screen[i];
    if (/\besc\b.{0,12}\b(interrupt|cancel)/i.test(l)) return l.replace(/[│┃║|╭╮╰╯─━]/g, "").trim();
  }
  return null;
}

/** The bottom of the agent's screen without blank lines at the end, for the "waiting for you" card. */
export function screenTail(screen: string[], n = 14): string[] {
  let end = screen.length;
  while (end > 0 && !screen[end - 1].trim()) end--;
  return screen.slice(Math.max(0, end - n), end);
}

/** Keys the "waiting for you" card offers: what agents ask with (menus with numbers and arrows, yes/no). */
export const QUICK_KEYS: { label: string; data: string; aria?: string }[] = [
  { label: "1", data: "1" },
  { label: "2", data: "2" },
  { label: "3", data: "3" },
  { label: "↑", data: "\x1b[A", aria: "Up" },
  { label: "↓", data: "\x1b[B", aria: "Down" },
  { label: "Enter", data: "\r" },
  { label: "Esc", data: "\x1b" },
];

/** Letters and digits only: a line of the screen is wrapped, framed and without Markdown, the conversation isn't. */
const bare = (s: string) => s.replace(/[^\p{L}\p{N}]+/gu, "");
/** A shorter line may be found in the conversation by chance. */
const SURE = 6;
const RULE = /^\s*[─━╭╰┌└][─━\s\S]*[─━╮╯┐┘]\s*$/;
const PROMPT = /^[\s│┃|]*[❯›>](\s|$)/;
/** How many lines the field for typing may take, with its frame. */
const FIELD = 14;

/** Where the agent's own field for typing begins; the chat has one of its own. The screen's end if there is none. */
function fieldStart(screen: string[]): number {
  const rules: number[] = [];
  for (let i = screen.length - 1; i >= 0 && rules.length < 2; i--) if (RULE.test(screen[i])) rules.push(i);
  const [end, start] = rules;
  if (start !== undefined && end - start <= FIELD && screen.slice(start + 1, end).some((l) => PROMPT.test(l)))
    return start;
  // Without a frame: an empty prompt near the end.
  for (let i = screen.length - 1; i >= Math.max(0, screen.length - 6); i--)
    if (/^\s*[❯›>]\s*$/.test(screen[i])) return i;
  return screen.length;
}

/** All that an item says, as the agent's screen may show it. */
function words(it: FeedItem): string {
  switch (it.kind) {
    case "action":
      return `${it.name} ${it.detail} ${it.output ?? ""} ${it.diff ?? ""}`;
    case "note":
      return "";
    default:
      return it.text;
  }
}

/** What a line says, also without the number of a diff's line and without a tool's name on the screen ("Update(a.ts)"). */
const readings = (l: string): string[] =>
  [l, l.replace(/^[^\p{L}\p{N}]*\d+\s+/u, ""), l.replace(/^[^\p{L}\p{N}]*\p{L}[\p{L} ]*\(/u, "")].map(bare);

/** The first line below the last one the conversation already has; 0 if it has none of them. */
function unknownFrom(screen: string[], items: FeedItem[], end: number): number {
  const known = bare(items.slice(-40).map(words).join(" "));
  for (let i = end - 1; i >= 0; i--) {
    if (readings(screen[i]).some((l) => l.length >= SURE && known.includes(l))) return i + 1;
  }
  return 0;
}

/** How many lines of the screen's bottom the "waiting for you" card shows: the whole question, however long it is. */
export const askSize = (screen: string[], items: FeedItem[]): number =>
  Math.max(14, screen.length - unknownFrom(screen, items, screen.length));

/**
 * What the agent's screen shows below the last thing the conversation already has: an answer being written, the output
 * of a command, progress, a list of tasks. The agent records only finished messages, and some things never.
 */
export function liveLines(screen: string[], items: FeedItem[]): string[] {
  const end = fieldStart(screen);
  // The status has a line of its own.
  const out = screen
    .slice(unknownFrom(screen, items, end), end)
    .filter((l) => !/^\s*[─━]+\s*$/.test(l) && !statusLine([l]));
  while (out.length && !out[0].trim()) out.shift();
  while (out.length && !out[out.length - 1].trim()) out.pop();
  return out;
}
