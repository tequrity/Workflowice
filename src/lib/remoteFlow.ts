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

/** The channel to open first: the one chosen before, else one that waits, else the first. Pages use `useHeldChannel`. */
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

export type AskOption = {
  key: string;
  label: string;
  /** Where the agent's mark stands: Enter would take this one. */
  marked?: boolean;
  /** Ticked or not, when several can be chosen. */
  on?: boolean;
};
export type Question = {
  options: AskOption[];
  /** The options that surely mean "yes, once" and "no". `null`: unclear, the person has to choose by number. */
  yes: AskOption | null;
  no: AskOption | null;
  /**
   * Several options can be chosen: their keys only tick them, and the row below them ("Submit", "Next") sends the choice.
   * `at` — the mark stands on that row; `null` — the keys answer by themselves.
   */
  submit: { at: boolean } | null;
  /** Lines of the screen the options take, the second not included. */
  from: number;
  to: number;
};

const FRAME = /^[\s│┃|║]+|[\s│┃|║]+$/g;
const OPTION = /^(?:[❯›>▶●◉→]\s*)?([1-9])[.)]\s+(\S.*)$/;
const CHOSEN = /^[❯›>▶●◉→]/;
/** The bottom of a frame. */
const EDGE = /^[╰└┗╚─━═╯┘┛╝\s]+$/;
const YES = /^(yes|allow|approve|accept|proceed|continue)\b/i;
const NO = /^(no|deny|reject|decline|cancel)\b/i;
/** An answer to more than this one question. */
const FOREVER =
  /always|all\b|don['’]t|session|every|auto|remember|trust|bypass|permanent|forever|never|future|conversation|project/i;
/** What a program writes under a menu about its keys. */
const HINT = /^(?:enter|return|esc|tab|shift|ctrl|space|press|use|[↑↓←→])/i;
/** Another question below a menu: the menu is only a text then. */
const ASKS = /\?$|permission|allow once|[[(]y(?:es)?\/n/i;
/** More lines than this below a menu aren't hints about it. */
const MOST_BELOW = 4;
const YES_NO = /[[(](?:y\/n|yes\/no)(?:\/a)?[\])]\s*[:?]?\s*$/i;

/** A box to tick at the beginning of an option. */
const BOX = /^(?:\[([ xX*✓✔])\]|([☐☑☒]))\s*/;
/** The row that sends the ticked options. */
const SUBMIT = /^([❯›>▶●◉→]\s*)?(?:submit|next|done|confirm)$/i;

/** How far a line is from the left edge or the frame. */
const indentOf = (line: string): number => /^(?:\s*[│┃|║])?(\s*)/.exec(line)![1].length;

type Row = { n: number; label: string; marked: boolean; from: number; to: number; indent: number };

/**
 * The question on the agent's screen. Options are recognised only as a numbered menu from 1 with one of them marked, or
 * `[y/N]` on the last line; anything else is `null`, and the page offers plain keys instead of guessing. An option that
 * goes on in the next lines is read whole: "for all future sessions" may be there.
 *
 * An agent also shows texts of others, and such a text can draw a menu. So only the lowest question counts, and a menu
 * with anything but hints below it isn't taken for one.
 */
export function questionOf(lines: string[]): Question | null {
  const rows = lines.map((l) => l.replace(FRAME, ""));
  let end = rows.length - 1;
  while (end >= 0 && !rows[end]) end--;
  if (end >= 0 && YES_NO.test(rows[end])) {
    const [yes, no] = [
      { key: "y", label: "y" },
      { key: "n", label: "n" },
    ];
    return { options: [yes, no], yes, no, submit: null, from: lines.length, to: lines.length };
  }
  let run: Row[] = [];
  let menu: Row[] = [];
  let submit: { at: boolean; row: number } | null = null;
  rows.forEach((row, i) => {
    const send = SUBMIT.exec(row);
    if (send && run.length && run.some((o) => BOX.test(o.label))) {
      submit = { at: !!send[1], row: i };
      // The mark has moved from the options to this row: the menu is still the open one.
      if (submit.at) menu = run;
      return;
    }
    const m = OPTION.exec(row);
    const last = run.at(-1);
    if (!m) {
      // Something else is chosen further down: the menu above is an old one.
      if (CHOSEN.test(row) && row.length > 1) run = menu = [];
      else if (row && last && last.to === i && !EDGE.test(row) && !HINT.test(row)) {
        last.label += ` ${row}`;
        last.to = i + 1;
      }
      return;
    }
    const marked = CHOSEN.test(row);
    const indent = indentOf(lines[i]) + row.search(/\d/);
    const o = { n: Number(m[1]), label: m[2].trim(), marked, from: i, to: i + 1, indent };
    if (o.n === 1) {
      run = [o];
      menu = [];
      submit = null;
    } else if (last && o.n === run.length + 1) {
      // Whatever stands between two options says something about the first of them.
      last.label = [last.label, ...rows.slice(last.to, i).filter(Boolean)].join(" ");
      run.push(o);
    } else run = menu = [];
    // The last menu on the screen is the open one; numbered lists of an answer have no marked line.
    if (run.length > 1 && run.some((x) => x.marked)) menu = run;
  });
  if (menu.length) {
    const sent = submit as { at: boolean; row: number } | null;
    const bottom = { ...menu.at(-1)!, to: sent ? sent.row + 1 : menu.at(-1)!.to };
    const below = rows.map((row, i) => ({ row, i })).filter(({ row, i }) => i >= bottom.to && row && !EDGE.test(row));
    if (below.length > MOST_BELOW || below.some(({ row }) => !HINT.test(row) && ASKS.test(row))) return null;
    // It may go on after an empty line; then nobody knows what the options mean for sure.
    const goesOn = below.length > 0 && !HINT.test(below[0].row) && indentOf(lines[below[0].i]) >= bottom.indent;
    const options = menu.map((o): AskOption => {
      const box = BOX.exec(o.label);
      const option = { key: String(o.n), label: o.label.slice(box?.[0].length ?? 0) || o.label, marked: o.marked };
      return box ? { ...option, on: !/^[ ☐]$/.test(box[1] ?? box[2]) } : option;
    });
    // A box to tick is neither a yes nor a no: its key only ticks it.
    const once = goesOn || options.some((o) => o.on !== undefined) ? [] : options.filter((o) => !FOREVER.test(o.label));
    const yes = once.filter((o) => YES.test(o.label));
    const no = once.filter((o) => NO.test(o.label));
    return {
      options,
      yes: yes.length === 1 ? yes[0] : null,
      no: no.length === 1 ? no[0] : null,
      submit: sent && { at: sent.at },
      from: menu[0].from,
      to: bottom.to,
    };
  }
  return null;
}

/**
 * What is asked, without where the mark stands and what is ticked: the same as long as the question is the same. The
 * hint at the bottom of an open menu changes with the mark, so it isn't a part of it.
 */
export function askedText(lines: string[], q: Question | null): string {
  return lines
    .slice(0, q && q.to < lines.length ? q.to : undefined)
    .map((l) =>
      l
        .replace(FRAME, "")
        .replace(/^[❯›>▶●◉→]\s*/, "")
        .replace(/\[[ xX*✓✔]\]|[☐☑☒]/g, "☐")
        .trim(),
    )
    .join("\n");
}

/** The screen without the open menu: its options are buttons already. The whole screen if nothing is left. */
export function aboveOptions(lines: string[], q: Question | null): string[] {
  if (!q) return lines;
  const rest = [...lines.slice(0, q.from), ...lines.slice(q.to)];
  return rest.some((l) => l.replace(FRAME, "")) ? rest : lines;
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

/** Agents draw their screens badly in fewer columns, so on a narrow phone the letters get smaller, but not too small. */
const GOOD_COLS = 46;
const SMALL_FONT = 11;
/** How wide a letter of the terminal's font is, in font sizes. */
const LETTER = 0.6;

/** The font size for a terminal this wide (px): the person's own, or as much smaller as it takes. */
export const phoneFont = (width: number, own: number): number =>
  width > 0 ? Math.min(own, Math.max(SMALL_FONT, Math.floor((width / GOOD_COLS / LETTER) * 4) / 4)) : own;

/** How many columns and rows fit into `room`, judging by how large the drawn ones are; `null` before anything is. */
export function cellsIn(
  room: { width: number; height: number },
  drawn: { width: number; height: number; cols: number; rows: number },
): { cols: number; rows: number } | null {
  const cols = Math.floor((room.width * drawn.cols) / drawn.width);
  const rows = Math.floor((room.height * drawn.rows) / drawn.height);
  if (!(cols >= 2 && rows >= 1 && Number.isFinite(cols) && Number.isFinite(rows))) return null;
  // The computer makes no terminal smaller than this.
  return { cols: Math.max(20, cols), rows: Math.max(5, rows) };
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
