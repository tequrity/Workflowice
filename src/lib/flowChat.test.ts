import { beforeEach, describe, expect, it } from "vitest";
import type { FeedItem, FeedView } from "../api";
import {
  askedSession,
  isLeftBehind,
  mergeFeed,
  pinOf,
  screenTail,
  setPin,
  setViewOf,
  statusLine,
  viewOf,
} from "./flowChat";

const agent = (text: string): FeedItem => ({ kind: "agent", text, at: null });
const view = (start: number, items: FeedItem[] | null): FeedView => ({
  supported: true,
  session: "s",
  stamp: "1",
  total: start + (items?.length ?? 0),
  start,
  items,
});

beforeEach(() => localStorage.clear());

describe("channel chat", () => {
  it("opens agent CLIs as a chat and other channels as a terminal, remembering a choice", () => {
    expect(viewOf({ id: 1, agent: "claude", command: "" })).toBe("chat");
    expect(viewOf({ id: 2, agent: "custom", command: "" })).toBe("terminal");
    setViewOf(1, "terminal");
    expect(viewOf({ id: 1, agent: "claude", command: "" })).toBe("terminal");
  });

  it("replaces the items from where the answer starts, and keeps them when nothing changed", () => {
    const prev = [agent("a"), agent("b"), agent("c")];
    expect(mergeFeed(prev, view(0, null))).toBe(prev);
    expect(mergeFeed(prev, view(2, [agent("c2"), agent("d")])).map((i) => (i as { text: string }).text)).toEqual([
      "a",
      "b",
      "c2",
      "d",
    ]);
  });

  it("follows a chosen session, and shows nothing of the old one after 'New session'", () => {
    setPin(5, { session: "picked" });
    expect(askedSession(pinOf(5))).toBe("picked");
    setPin(5, { fresh: true, old: "old" });
    expect(askedSession(pinOf(5))).toBeNull();
    expect(isLeftBehind(pinOf(5), "old")).toBe(true);
    expect(isLeftBehind(pinOf(5), "new")).toBe(false);
    setPin(5, undefined);
    expect(isLeftBehind(pinOf(5), "old")).toBe(false);
  });

  it("finds the agent's working line on its screen, without frame characters", () => {
    expect(statusLine(["│ > fix it", "✻ Thinking… (12s · esc to interrupt)", ""])).toBe(
      "✻ Thinking… (12s · esc to interrupt)",
    );
    expect(statusLine(["│ ⠋ Working (3s • Esc to interrupt) │"])).toBe("⠋ Working (3s • Esc to interrupt)");
    expect(statusLine(["> ready"])).toBeNull();
  });

  it("shows the bottom of the screen without trailing blank lines", () => {
    const screen = ["a", "b", "Allow?", "1. Yes", "", " "];
    expect(screenTail(screen, 3)).toEqual(["b", "Allow?", "1. Yes"]);
  });
});
