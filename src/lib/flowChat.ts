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
