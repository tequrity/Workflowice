// Work with another computer's agents: pure helpers, so they can be tested without the pages.
import type { FeedItem } from "../api";
import type { RemoteChannel, RemotePart } from "../api/remote";
import { reorder } from "./flow";

/** Phone: chat, terminal, or files with changes and git. */
export type RemoteViewKind = "chat" | "term" | "files";

/** A key of the pages' memory about a channel (drafts, the followed session): several computers may be open. */
export const channelKey = (computer: string, uid: string): string => `${computer}/${uid}`;

export type RemoteState = "waiting" | "unread" | "running" | "failed" | "stopped";

export function remoteState(c: Pick<RemoteChannel, "running" | "unread" | "exit" | "waiting">): RemoteState {
  if (c.waiting) return "waiting";
  if (c.running) return c.unread ? "unread" : "running";
  return c.exit ? "failed" : "stopped";
}

/** Channels that wait for the person come first; the rest keep their order. */
export function waitingFirst<C extends Pick<RemoteChannel, "waiting">>(list: C[]): C[] {
  return [...list.filter((c) => c.waiting), ...list.filter((c) => !c.waiting)];
}

/** The channel to open: the one chosen before, else one that waits, else the first. */
export function pickChannel(list: RemoteChannel[], uid: string | null | undefined): RemoteChannel | null {
  return list.find((c) => c.uid === uid) ?? waitingFirst(list)[0] ?? null;
}

export const moveChannel = (list: RemoteChannel[], from: string, to: string, after: boolean): string[] =>
  reorder(
    list.map((c) => c.uid),
    from,
    to,
    after,
  );

/** Whether a channel is shown as a chat: agents are, a plain terminal and a command of the person's own aren't. */
export const hasChat = (c: Pick<RemoteChannel, "agent">): boolean => c.agent !== null;

// ── What the agent asks ─────────────────────────────────────────────────────

export type AskOption = { key: string; label: string };
export type Question = {
  options: AskOption[];
  /** The options that surely mean "yes, once" and "no". `null`: unclear, the person has to choose by number. */
  yes: AskOption | null;
  no: AskOption | null;
};

const FRAME = /^[\s│┃|║]+|[\s│┃|║]+$/g;
const OPTION = /^(?:[❯›>▶●◉→]\s*)?([1-9])[.)]\s+(\S.*)$/;
const CHOSEN = /^[❯›>▶●◉→]/;
const YES = /^(yes|allow|approve|accept|proceed|continue)\b/i;
const NO = /^(no|deny|reject|decline|cancel|don['’]t)\b/i;
/** A "yes" to more than this one question. */
const FOREVER = /always|all\b|don['’]t ask|session|every|auto|remember|trust/i;
const YES_NO = /[[(](?:y\/n|yes\/no)(?:\/a)?[\])]\s*[:?]?\s*$/i;

/**
 * The question on the agent's screen. Options are recognised only as a numbered menu from 1 with one of them marked, or
 * `[y/N]` on the last line; anything else is `null`, and the page offers plain keys instead of guessing.
 */
export function questionOf(lines: string[]): Question | null {
  const rows = lines.map((l) => l.replace(FRAME, ""));
  let run: { n: number; label: string; marked: boolean }[] = [];
  let menu: typeof run = [];
  for (const row of rows) {
    const m = OPTION.exec(row);
    if (!m) {
      // Something else is chosen further down: the menu above is an old one. Otherwise a long option wraps, or an
      // explanation stands between the options.
      if (CHOSEN.test(row) && row.length > 1) run = menu = [];
      continue;
    }
    const o = { n: Number(m[1]), label: m[2].trim(), marked: CHOSEN.test(row) };
    if (o.n === 1) run = [o];
    else if (o.n === run.length + 1) run.push(o);
    else run = [];
    // The last menu on the screen is the open one; numbered lists of an answer have no marked line.
    if (run.length > 1 && run.some((x) => x.marked)) menu = run;
  }
  if (menu.length) {
    const options = menu.map((o) => ({ key: String(o.n), label: o.label }));
    const yes = options.filter((o) => YES.test(o.label) && !FOREVER.test(o.label));
    const no = options.filter((o) => NO.test(o.label));
    return { options, yes: yes.length === 1 ? yes[0] : null, no: no.length === 1 ? no[0] : null };
  }
  const last = [...rows].reverse().find((r) => r);
  if (last && YES_NO.test(last)) {
    const [yes, no] = [
      { key: "y", label: "y" },
      { key: "n", label: "n" },
    ];
    return { options: [yes, no], yes, no };
  }
  return null;
}

/** The screen above the open menu: its options are buttons already. The whole screen if nothing is left above. */
export function aboveOptions(lines: string[], q: Question | null): string[] {
  if (!q) return lines;
  const first = q.options[0].label;
  for (let i = lines.length - 1; i > 0; i--) {
    const m = OPTION.exec(lines[i].replace(FRAME, ""));
    if (m && m[1] === "1" && m[2].trim() === first) {
      const above = lines.slice(0, i);
      return above.some((l) => l.replace(FRAME, "")) ? above : lines;
    }
  }
  return lines;
}

// ── Long texts ──────────────────────────────────────────────────────────────

/** The most a page keeps of one text. */
export const MAX_TEXT = 16 * 1024 * 1024;

/** All the parts of a text and its hash. Starts again if it changed meanwhile, a few times. */
export async function wholeText(
  read: (offset: number) => Promise<RemotePart | null>,
  max = MAX_TEXT,
): Promise<{ text: string; hash: string; cut: boolean } | null> {
  for (let attempt = 0; attempt < 3; attempt++) {
    let text = "";
    let hash: string | null = null;
    let offset = 0;
    for (;;) {
      const p = await read(offset);
      if (!p) return null;
      if (hash !== null && p.hash !== hash) break;
      hash = p.hash;
      text += p.text;
      if (p.next === null) return { text, hash, cut: false };
      // Another computer decides what is sent: a text without an end must not hang or fill this device.
      if (p.next <= offset || text.length >= max) return { text, hash, cut: true };
      offset = p.next;
    }
  }
  throw new Error("the text keeps changing");
}

/** Pictures of the chat come from the other computer, so only pictures are taken: never an address to load. */
export function pictureOf(src: string): { data: string } | { ask: string } | null {
  if (/^data:image\/(png|jpeg|gif|webp);base64,[A-Za-z0-9+/=]+$/.test(src)) return { data: src };
  if (src.startsWith("image:")) return { ask: src };
  return null;
}

/** The chat after an answer that begins at `start`, when the page has items from `offset` on. */
export function joinFeed(
  have: { offset: number; items: FeedItem[] },
  start: number,
  items: FeedItem[],
): { offset: number; items: FeedItem[] } {
  const at = start - have.offset;
  // Newer items than the page knows, with a gap between: begin from them.
  if (at > have.items.length) return { offset: start, items };
  // Earlier ones: they may overlap what is here.
  if (at < 0) return { offset: start, items: [...items, ...have.items.slice(Math.max(0, at + items.length))] };
  return { offset: have.offset, items: [...have.items.slice(0, at), ...items] };
}

// ── Terminal ────────────────────────────────────────────────────────────────

/**
 * Whether xterm sends this by itself, answering the program (who are you, where is the cursor, the colours, focus),
 * rather than because of the person. The other computer has a terminal of its own that answers.
 */
export function isTerminalReply(data: string): boolean {
  // eslint-disable-next-line no-control-regex -- these are control sequences
  return /^(?:\x1b\[[?>=]?[\d;:]*[cnRt]|\x1b\[\?[\d;]*\$y|\x1b\[[\d;]*\$y|\x1b\[[IO]|\x1b[\]P][^\x07\x1b]*(?:\x07|\x1b\\)?)+$/.test(
    data,
  );
}

/** The key as the terminal sends it with Ctrl held: "c" is \x03. Other keys stay as they are. */
export function withCtrl(data: string): string {
  if (data.length !== 1) return data;
  const c = data.toUpperCase().charCodeAt(0);
  return c >= 0x40 && c <= 0x5f ? String.fromCharCode(c & 0x1f) : data === " " ? "\0" : data;
}

// ── Files ───────────────────────────────────────────────────────────────────

/** The folder above: "a/b" → "a", "a" → "". */
export function folderAbove(path: string): string {
  const i = path.lastIndexOf("/");
  return i < 0 ? "" : path.slice(0, i);
}

/** The error's stable code. */
export function codeOf(e: unknown): string {
  return typeof e === "object" && e && "code" in e ? String((e as { code: unknown }).code) : "";
}
