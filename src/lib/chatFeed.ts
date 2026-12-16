// Process chat logic: where a message goes, feed order and left panel order.
import type { Message, Step, Task } from "../api";

export const SIDEBAR_MIN = 200;
export const SIDEBAR_MAX = 520;
export const SIDEBAR_DEFAULT = 280;

/** Left panel width clamped to the allowed range. */
export function clampWidth(w: number): number {
  if (!Number.isFinite(w)) return SIDEBAR_DEFAULT;
  return Math.min(SIDEBAR_MAX, Math.max(SIDEBAR_MIN, Math.round(w)));
}

/** Where a record's steps go: to its task if time was tracked on it, otherwise to the record itself (same as the core). */
export function stepRef(m: Message): { refType: "task" | "message"; refId: number } {
  return m.task ? { refType: "task", refId: m.task.id } : { refType: "message", refId: m.id };
}

/** A process was selected in the chat, so its timer should run (other timers keep running: tasks run in parallel).
 *  A finished process is only viewed: it does not reopen by itself (restart is the ▷ button). */
export function needsTimerStart(m: Message | undefined): boolean {
  return !!m && m.kind === "text" && m.task?.state !== "running" && m.task?.state !== "done";
}

/** Whether the timers strip above the feed is expanded: the user's saved choice on this device;
 *  with no choice, expanded on desktop and collapsed on phone; while typing on a phone it is always collapsed. */
export function timersOpen(saved: unknown, narrow: boolean, typing: boolean): boolean {
  if (narrow && typing) return false;
  return typeof saved === "boolean" ? saved : !narrow;
}

/** Timers missing from the processes panel (record deleted): they must be shown separately so they can be stopped. */
export function orphanTasks(tasks: Task[], side: Message[]): Task[] {
  return tasks.filter((t) => t.messageId === null || !side.some((m) => m.id === t.messageId));
}

/** A record's last activity: creation or the last step. */
export function lastActivity(m: Message): number {
  return Math.max(m.createdAt, ...(m.steps ?? []).map((s) => s.createdAt));
}

/**
 * Chat feed: records by last activity (a new step moves the record down, towards the input field);
 * the selected process is always last, even if it is from another day.
 */
export function orderFeed(day: Message[], selected: Message | null): Message[] {
  const list = selected && !day.some((m) => m.id === selected.id) ? [...day, selected] : day;
  return list
    .map((m, i) => ({ m, i }))
    .sort((a, b) => {
      if (selected) {
        if (a.m.id === selected.id) return 1;
        if (b.m.id === selected.id) return -1;
      }
      return lastActivity(a.m) - lastActivity(b.m) || a.i - b.i;
    })
    .map((x) => x.m);
}

/** Left panel: first unfinished processes from other days, then the day's records in chat order. */
export function sidebarOrder(list: Message[], day: string): Message[] {
  return [...list].sort(
    (a, b) => Number(a.day === day) - Number(b.day === day) || a.createdAt - b.createdAt || a.id - b.id,
  );
}

/** Left panel with a selected process: it is pinned at the top, below General, so it doesn't get lost in a long list. */
export function splitSidebar(
  list: Message[],
  day: string,
  selected: number | null,
): { pinned: Message | null; rest: Message[] } {
  const ordered = sidebarOrder(list, day);
  const pinned = ordered.find((m) => m.id === selected) ?? null;
  return { pinned, rest: pinned ? ordered.filter((m) => m !== pinned) : ordered };
}

/** Process name for the panel: the first non-empty line without Markdown markup. */
export function processTitle(body: string): string {
  const line =
    body
      .split("\n")
      .map((l) => l.trim())
      .find(Boolean) ?? "";
  return line
    .replace(/^(#{1,6}\s+|>\s*|[-*+]\s+|\d+[.)]\s+)/, "")
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/(\*\*|__|~~|`|<\/?u>)/g, "")
    .replace(/(^|\W)[*_](\S[^*_]*)[*_](?=\W|$)/g, "$1$2")
    .trim();
}

// ── Subtopics ──────────────────────────────────────────────────────────────

/** What is selected in the chat: a topic (record) and possibly one of its items. `topic = null` means General. */
export type ChatSelection = { topic: number | null; step: number | null };

/** Items under `parent` (empty means the topic's first level) in report order. */
export function stepChildren(steps: Step[], parent: number | null): Step[] {
  return steps.filter((s) => (s.parentId ?? null) === parent);
}

/** A subtopic is an item that has its own items. */
export function hasChildren(steps: Step[], id: number): boolean {
  return steps.some((s) => s.parentId === id);
}

/** Path from the first level to the item, for the "Topic › item › subitem" hint. */
export function stepPath(steps: Step[], id: number | null): Step[] {
  const path: Step[] = [];
  let cur = id === null ? undefined : steps.find((s) => s.id === id);
  while (cur && path.length <= steps.length) {
    path.unshift(cur);
    const parent = cur.parentId;
    cur = parent === null ? undefined : steps.find((s) => s.id === parent);
  }
  return path;
}

/** A topic (`step = null`) or an item was clicked: clicking the selection again deselects it, from an item to its
 *  topic, from a topic to General. */
export function pickSelection(cur: ChatSelection, topic: number, step: number | null): ChatSelection {
  if (step === null)
    return cur.topic === topic && cur.step === null ? { topic: null, step: null } : { topic, step: null };
  return cur.topic === topic && cur.step === step ? { topic, step: null } : { topic, step };
}

/** A row of the subtopic tree in the processes panel. */
export type SubRow = { step: Step; depth: number; hasSubs: boolean; open: boolean };

/** Topic subtopics for the panel: items that have their own items, plus the selected item and its path (so you can
 *  see where you are writing even before the first detail). Plain details don't go to the panel. Collapsed items hide their subtopics,
 *  except for the path to the selected one. */
export function subtopicRows(steps: Step[], selected: number | null, collapsed: ReadonlySet<number>): SubRow[] {
  const path = new Set(stepPath(steps, selected).map((s) => s.id));
  const shown = (s: Step) => hasChildren(steps, s.id) || path.has(s.id);
  const out: SubRow[] = [];
  const walk = (parent: number | null, depth: number) => {
    for (const s of stepChildren(steps, parent)) {
      if (!shown(s)) continue;
      const hasSubs = stepChildren(steps, s.id).some(shown);
      const open = !collapsed.has(s.id) || (path.has(s.id) && s.id !== selected);
      out.push({ step: s, depth, hasSubs, open });
      if (hasSubs && open) walk(s.id, depth + 1);
    }
  };
  walk(null, 0);
  return out;
}

/** Esc goes one level up: from an item to its parent (or topic), from a topic to General. */
export function selectionUp(cur: ChatSelection, steps: Step[]): ChatSelection {
  if (cur.step === null) return { topic: null, step: null };
  const s = steps.find((x) => x.id === cur.step);
  return { topic: cur.topic, step: s?.parentId ?? null };
}

/** Clicking a message selects it only if it isn't a text selection and not a button, link,
 *  field or media inside it. */
export function clickSelects(target: EventTarget | null, selectedText: string): boolean {
  if (selectedText.trim() !== "") return false;
  if (!(target instanceof Element)) return true;
  return target.closest("a, button, input, textarea, select, video, audio, form, .msg-meta, summary, label") === null;
}

/** A row of the item tree for the list (Processes): depth, number "1.2.1", whether first/last among siblings. */
export type TreeRow = { step: Step; depth: number; num: string; first: boolean; last: boolean };

/** Item tree in traversal order (parent, then its items). */
export function flattenTree(steps: Step[], parent: number | null = null, depth = 0, prefix = ""): TreeRow[] {
  const kids = stepChildren(steps, parent);
  return kids.flatMap((s, i) => {
    const num = `${prefix}${i + 1}`;
    return [
      { step: s, depth, num, first: i === 0, last: i === kids.length - 1 },
      ...flattenTree(steps, s.id, depth + 1, `${num}.`),
    ];
  });
}
