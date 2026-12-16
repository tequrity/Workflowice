import { describe, expect, it } from "vitest";
import type { Message, Step } from "../api";
import {
  clampWidth,
  needsTimerStart,
  timersOpen,
  orderFeed,
  orphanTasks,
  processTitle,
  sidebarOrder,
  splitSidebar,
  stepRef,
  SIDEBAR_DEFAULT,
  SIDEBAR_MAX,
  SIDEBAR_MIN,
  stepChildren,
  hasChildren,
  stepPath,
  pickSelection,
  selectionUp,
  clickSelects,
  flattenTree,
  subtopicRows,
} from "./chatFeed";

const step = (createdAt: number): Step => ({
  id: createdAt,
  refType: "message",
  refId: 1,
  parentId: null,
  position: 0,
  title: "к",
  body: "",
  createdAt,
  updatedAt: createdAt,
});
const msg = (id: number, createdAt: number, steps: number[] = [], day = "2026-12-01"): Message => ({
  id,
  day,
  createdAt,
  kind: "text",
  body: `запис ${id}`,
  mark: "",
  eventId: null,
  attachments: [],
  task: null,
  steps: steps.map(step),
});

describe("orderFeed", () => {
  it("keeps entries in time order while there are no steps", () => {
    expect(orderFeed([msg(1, 10), msg(2, 20)], null).map((m) => m.id)).toEqual([1, 2]);
  });
  it("moves an entry down when a step is added to it", () => {
    expect(orderFeed([msg(1, 10, [30]), msg(2, 20)], null).map((m) => m.id)).toEqual([2, 1]);
  });
  it("puts the selected process last", () => {
    const a = msg(1, 10),
      b = msg(2, 20),
      c = msg(3, 30);
    expect(orderFeed([a, b, c], a).map((m) => m.id)).toEqual([2, 3, 1]);
  });
  it("appends a selected process from another day to the end of the feed", () => {
    const old = msg(9, 1, [], "2026-11-30");
    expect(orderFeed([msg(1, 10)], old).map((m) => m.id)).toEqual([1, 9]);
  });
});

describe("sidebarOrder", () => {
  it("shows unfinished processes from other days first", () => {
    const v = sidebarOrder([msg(2, 20), msg(9, 1, [], "2026-11-30"), msg(1, 10)], "2026-12-01");
    expect(v.map((m) => m.id)).toEqual([9, 1, 2]);
  });
});

describe("stepRef", () => {
  it("logs steps to the task if time was tracked on the entry", () => {
    const m = {
      ...msg(1, 10),
      task: {
        id: 7,
        messageId: 1,
        title: "",
        day: "",
        state: "paused" as const,
        createdAt: 0,
        doneAt: null,
        intervals: [],
      },
    };
    expect(stepRef(m)).toEqual({ refType: "task", refId: 7 });
    expect(stepRef(msg(1, 10))).toEqual({ refType: "message", refId: 1 });
  });
});

describe("needsTimerStart", () => {
  const withTask = (state: "running" | "paused" | "done") => ({
    ...msg(1, 10),
    task: { id: 7, messageId: 1, title: "", day: "", state, createdAt: 0, doneAt: null, intervals: [] },
  });
  it("starts the selected process timer if it is not running", () => {
    expect(needsTimerStart(msg(1, 10))).toBe(true);
    expect(needsTimerStart(withTask("paused"))).toBe(true);
  });
  it("does not reopen a finished process that is only being viewed", () => {
    expect(needsTimerStart(withTask("done"))).toBe(false);
  });
  it("leaves a running timer and an empty selection alone", () => {
    expect(needsTimerStart(withTask("running"))).toBe(false);
    expect(needsTimerStart(undefined)).toBe(false);
  });
});

describe("clampWidth", () => {
  it("clamps the panel width", () => {
    expect(clampWidth(50)).toBe(SIDEBAR_MIN);
    expect(clampWidth(9999)).toBe(SIDEBAR_MAX);
    expect(clampWidth(300.4)).toBe(300);
    expect(clampWidth(Number.NaN)).toBe(SIDEBAR_DEFAULT);
  });
});

describe("processTitle", () => {
  it("takes the first line without markup", () => {
    expect(processTitle("\n**Baking** with _poppy_\ndetails")).toBe("Baking with poppy");
    expect(processTitle("- [recipe](att:f1) `code`")).toBe("recipe code");
  });
});

describe("orphanTasks", () => {
  const task = (id: number, messageId: number | null) => ({
    id,
    messageId,
    title: "",
    day: "",
    state: "running" as const,
    createdAt: 0,
    doneAt: null,
    intervals: [],
  });
  it("keeps timers not visible in the process panel (entry deleted)", () => {
    expect(orphanTasks([task(1, null), task(2, 5), task(3, 9)], [msg(5, 1)]).map((t) => t.id)).toEqual([1, 3]);
  });
});

describe("splitSidebar", () => {
  const list = [msg(2, 20), msg(9, 1, [], "2026-11-30"), msg(1, 10)];
  it("pins the selected process on top separately from the list", () => {
    const v = splitSidebar(list, "2026-12-01", 2);
    expect(v.pinned?.id).toBe(2);
    expect(v.rest.map((m) => m.id)).toEqual([9, 1]);
  });
  it("with nothing selected nothing is pinned and the order is normal", () => {
    const v = splitSidebar(list, "2026-12-01", null);
    expect(v.pinned).toBeNull();
    expect(v.rest.map((m) => m.id)).toEqual([9, 1, 2]);
  });
  it("nothing is pinned when the selection is not among the processes", () => {
    expect(splitSidebar(list, "2026-12-01", 77).pinned).toBeNull();
  });
});

describe("subtopics", () => {
  const st = (id: number, parentId: number | null, title = `п${id}`): Step => ({
    id,
    refType: "message",
    refId: 1,
    parentId,
    position: 0,
    title,
    body: "",
    createdAt: 0,
    updatedAt: 0,
  });
  const steps = [
    st(1, null, "flour"),
    st(2, 1, "empty sack"),
    st(3, 1, "shopping plan"),
    st(4, 3, "fairy tale recipe"),
    st(5, null, "pies"),
  ];

  it("children of an item and top-level items are in order", () => {
    expect(stepChildren(steps, null).map((s) => s.id)).toEqual([1, 5]);
    expect(stepChildren(steps, 1).map((s) => s.id)).toEqual([2, 3]);
  });

  it("a subtopic is an item that has items", () => {
    expect(hasChildren(steps, 1)).toBe(true);
    expect(hasChildren(steps, 2)).toBe(false);
  });

  it("path from the top level to an item", () => {
    expect(stepPath(steps, 4).map((s) => s.title)).toEqual(["flour", "shopping plan", "fairy tale recipe"]);
    expect(stepPath(steps, null)).toEqual([]);
    expect(stepPath(steps, 99)).toEqual([]);
  });

  it("a click selects; a second click moves the selection up to the topic or to General", () => {
    const none = { topic: null, step: null };
    expect(pickSelection(none, 7, null)).toEqual({ topic: 7, step: null });
    expect(pickSelection({ topic: 7, step: null }, 7, null)).toEqual(none);
    expect(pickSelection({ topic: 7, step: null }, 7, 3)).toEqual({ topic: 7, step: 3 });
    expect(pickSelection({ topic: 7, step: 3 }, 7, 3)).toEqual({ topic: 7, step: null });
    expect(pickSelection({ topic: 7, step: 3 }, 8, null)).toEqual({ topic: 8, step: null });
    expect(pickSelection({ topic: 7, step: 3 }, 7, 4)).toEqual({ topic: 7, step: 4 });
  });

  it("Esc moves one level up", () => {
    expect(selectionUp({ topic: 7, step: 4 }, steps)).toEqual({ topic: 7, step: 3 });
    expect(selectionUp({ topic: 7, step: 1 }, steps)).toEqual({ topic: 7, step: null });
    expect(selectionUp({ topic: 7, step: null }, steps)).toEqual({ topic: null, step: null });
  });

  it("list tree is ordered, with numbers and sibling boundaries", () => {
    expect(flattenTree(steps).map((r) => [r.step.title, r.depth, r.num, r.first, r.last])).toEqual([
      ["flour", 0, "1", true, false],
      ["empty sack", 1, "1.1", true, false],
      ["shopping plan", 1, "1.2", false, true],
      ["fairy tale recipe", 2, "1.2.1", true, true],
      ["pies", 0, "2", false, true],
    ]);
  });

  it("text selection and inner buttons do not select the message", () => {
    const card = document.createElement("div");
    const p = document.createElement("p");
    const a = document.createElement("a");
    card.append(p, a);
    expect(clickSelects(p, "")).toBe(true);
    expect(clickSelects(p, "виділений текст")).toBe(false);
    expect(clickSelects(a, "")).toBe(false);
  });
});

describe("subtopicRows", () => {
  // Saturday fair: 1 "flour" (details 2, 3; 3 has detail 4), 5 "pies" (detail 6), 7 is a plain detail.
  const n = (id: number, parentId: number | null): Step => ({ ...step(id), parentId, title: `п${id}` });
  const tree = [n(1, null), n(2, 1), n(3, 1), n(4, 3), n(5, null), n(6, 5), n(7, null)];
  const ids = (rows: ReturnType<typeof subtopicRows>) => rows.map((r) => `${r.step.id}@${r.depth}`);

  it("the panel shows only subtopics as a tree, without plain details", () => {
    expect(ids(subtopicRows(tree, null, new Set()))).toEqual(["1@0", "3@1", "5@0"]);
  });

  it("a collapsed subtopic hides its subtopics", () => {
    const rows = subtopicRows(tree, null, new Set([1]));
    expect(ids(rows)).toEqual(["1@0", "5@0"]);
    expect(rows[0]).toMatchObject({ hasSubs: true, open: false });
  });

  it("the selected item is visible before its first detail and its path is expanded", () => {
    expect(ids(subtopicRows(tree, 7, new Set()))).toEqual(["1@0", "3@1", "5@0", "7@0"]);
    expect(ids(subtopicRows(tree, 4, new Set([1, 3])))).toEqual(["1@0", "3@1", "4@2", "5@0"]);
  });
});

describe("timersOpen: the timers bar above the feed", () => {
  it("without a user choice it is expanded on desktop and collapsed on phone", () => {
    expect(timersOpen(undefined, false, false)).toBe(true);
    expect(timersOpen(undefined, true, false)).toBe(false);
  });
  it("a saved user choice outweighs the width", () => {
    expect(timersOpen(true, true, false)).toBe(true);
    expect(timersOpen(false, false, false)).toBe(false);
  });
  it("on a phone with the keyboard open it is always collapsed", () =>
    expect(timersOpen(true, true, true)).toBe(false));
  it("on desktop the keyboard does not matter", () => expect(timersOpen(true, false, true)).toBe(true));
});
