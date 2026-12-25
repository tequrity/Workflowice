// Logic of the Flow tab without React: channel states, hotkeys, terminal colours, paths.
import type { GitRemote, GitState } from "../api";
import type { FlowChannel, PasteBlocked } from "../api";
import type { Key } from "../i18n";
import { letterKey } from "./letterKey";

type KeyLike = { key: string; code?: string; ctrlKey: boolean; metaKey: boolean; altKey: boolean; shiftKey: boolean };

/** Ctrl+1…9: channel number in the list (0…8); otherwise `null`. */
export function channelHotkey(e: KeyLike): number | null {
  if (!(e.ctrlKey || e.metaKey) || e.altKey || e.shiftKey) return null;
  return /^[1-9]$/.test(e.key) ? Number(e.key) - 1 : null;
}

/** Keys the terminal hands to the app rather than the agent: F1 help and channel switching. */
export function passToApp(e: KeyLike): boolean {
  return e.key === "F1" || channelHotkey(e) !== null || isSearchKey(e);
}

/**
 * Ctrl+Shift+F: search in agent conversations (Ctrl+P is already taken: note search, and in the terminal it belongs to
 * the agent).
 */
export function isSearchKey(e: KeyLike): boolean {
  return (e.ctrlKey || e.metaKey) && e.shiftKey && !e.altKey && letterKey(e) === "f";
}

/** Copy the selection in the terminal (Ctrl+C there means "interrupt" for the agent, so copying uses Shift). */
export function isCopy(e: KeyLike): boolean {
  return (e.ctrlKey || e.metaKey) && e.shiftKey && !e.altKey && letterKey(e) === "c";
}

/** Paste in the terminal: Ctrl+Shift+V (Ctrl+V belongs to the agent). */
export function isPaste(e: KeyLike): boolean {
  return (e.ctrlKey || e.metaKey) && e.shiftKey && !e.altKey && letterKey(e) === "v";
}

/** How long the webview gets to paste by itself. */
const NATIVE_PASTE_MS = 150;

/**
 * Ctrl+Shift+V was pressed in `el`: usually the webview pastes by itself. With a non-Latin keyboard layout WebKitGTK does
 * not, so then the text comes from the app core.
 */
export function pasteUnlessNative(el: HTMLElement, read: () => Promise<string>, paste: (text: string) => void) {
  let native = false;
  const seen = () => {
    native = true;
  };
  el.addEventListener("paste", seen, true);
  setTimeout(() => {
    el.removeEventListener("paste", seen, true);
    if (native) return;
    read()
      .then((text) => text && paste(text))
      .catch(() => {});
  }, NATIVE_PASTE_MS);
}

export type ChannelState = "waiting" | "unread" | "running" | "failed" | "stopped";

export function channelState(c: Pick<FlowChannel, "running" | "unread" | "exit" | "waiting">): ChannelState {
  if (c.waiting && c.running) return "waiting";
  if (c.unread) return "unread";
  if (c.running) return "running";
  if (c.exit !== null && c.exit !== 0) return "failed";
  return "stopped";
}

/** Explanation under the terminal of a finished channel: a stop by the user is not shown as "exited (code 0)",
 *  and codes 129…159 mean the process was terminated by a signal (128 + signal number). */
export function exitNote(
  code: number,
  stoppedByPerson: boolean,
):
  | { key: "flow.stoppedNote" }
  | { key: "flow.exitedSignal"; code: number; signal: number }
  | { key: "flow.exited"; code: number } {
  if (stoppedByPerson) return { key: "flow.stoppedNote" };
  if (code > 128 && code < 160) return { key: "flow.exitedSignal", code, signal: code - 128 };
  return { key: "flow.exited", code };
}

/** Last path segment (Linux and Windows). */
export function baseName(path: string): string {
  const parts = path.replace(/[\\/]+$/, "").split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

/** Parent directory (as a string, without a trailing separator). */
export function parentOf(path: string): string {
  const p = path.replace(/[\\/]+$/, "");
  const i = Math.max(p.lastIndexOf("/"), p.lastIndexOf("\\"));
  return i <= 0 ? p.slice(0, i + 1) : p.slice(0, i);
}

const norm = (p: string) => p.replace(/[\\/]+$/, "");

/** A project folder directly at the root (its row has "Start" and "Stop"). */
export function isProject(path: string, root: string): boolean {
  return norm(parentOf(path)) === norm(root);
}

/** Channels working with this folder. */
export function channelsOf(channels: FlowChannel[], dir: string): FlowChannel[] {
  return channels.filter((c) => norm(c.dir) === norm(dir));
}

export function isMarkdown(name: string): boolean {
  return /\.(md|markdown)$/i.test(name);
}

/** A Tauri channel message with output: raw bytes (ArrayBuffer) or, in mocks, an array of numbers. */
export function toBytes(msg: ArrayBuffer | ArrayLike<number>): Uint8Array {
  return msg instanceof ArrayBuffer ? new Uint8Array(msg) : Uint8Array.from(msg);
}

/** Header of the first message after connecting (`flow::pty::HEADER_BYTES`): `full` — the core sends the whole screen
 * (clear the terminal), otherwise only the output after the mark; `mark` — what the terminal will have seen after this message. */
export const ATTACH_HEADER = 21;
export type Attach = {
  full: boolean;
  mark: { epoch: number; end: number };
  /** Terminal size this output was drawn for. */
  cols: number;
  rows: number;
  rest: Uint8Array;
};
export function parseAttach(b: Uint8Array): Attach {
  const v = new DataView(b.buffer, b.byteOffset, b.byteLength);
  return {
    full: b[0] === 0,
    mark: { epoch: Number(v.getBigUint64(1, true)), end: Number(v.getBigUint64(9, true)) },
    cols: v.getUint16(17, true),
    rows: v.getUint16(19, true),
    rest: b.subarray(ATTACH_HEADER),
  };
}

/** The first byte of a header that only says which size somebody else gave the terminal. */
export const SIZED = 2;

/** Which saved terminals to drop: keep only the `keep` most recently shown (`order` — oldest to newest), and only
 * for channels that still exist. The one shown right now is never dropped. */
export function termsToDrop(order: number[], alive: Set<number>, keep: number, current: number | null): number[] {
  const gone = order.filter((id) => !alive.has(id) && id !== current);
  const rest = order.filter((id) => alive.has(id) || id === current);
  const extra = rest.filter((id) => id !== current).slice(0, Math.max(0, rest.length - keep));
  return [...gone, ...extra];
}

export type TermColors = { background: string; foreground: string; cursor: string; selection: string };

// ANSI palettes: lighter colours on a dark background, darker on a light one, so agent text is readable in both themes.
const DARK = {
  black: "#3b4048",
  red: "#ef6b73",
  green: "#8fd16a",
  yellow: "#e6c06b",
  blue: "#61afef",
  magenta: "#c678dd",
  cyan: "#56b6c2",
  white: "#d7dae0",
  brightBlack: "#6b7280",
  brightRed: "#ff8b92",
  brightGreen: "#a8e28a",
  brightYellow: "#f2d38a",
  brightBlue: "#82c0ff",
  brightMagenta: "#d896ea",
  brightCyan: "#7fd0da",
  brightWhite: "#ffffff",
};
const LIGHT = {
  black: "#383a42",
  red: "#c8323f",
  green: "#3a7d22",
  yellow: "#946300",
  blue: "#2f5fd0",
  magenta: "#9a2fa6",
  cyan: "#0b7a8a",
  white: "#6b6f78",
  brightBlack: "#5c6370",
  brightRed: "#a8202c",
  brightGreen: "#2c6a18",
  brightYellow: "#7a5200",
  brightBlue: "#1f4bb5",
  brightMagenta: "#7f1f8c",
  brightCyan: "#086674",
  brightWhite: "#1f2329",
};

/** Fixed terminal settings for a channel. `minimumContrastRatio` — xterm.js itself darkens/lightens text that is too faint
 * against the background: agents draw the input box border and "❯" in grey 244, which is invisible in the light theme.
 * 4.5 is the WCAG AA level for normal text; bright colours are unaffected. */
export const TERM_OPTIONS = {
  scrollback: 5000,
  fontSize: 14,
  cursorBlink: false,
  allowProposedApi: false,
  minimumContrastRatio: 4.5,
} as const;

/** Flow terminal cursor from the appearance settings: block, vertical bar (I-beam) or underline. */
export function cursorOptions(a: { cursor?: string; cursorBlink?: boolean }) {
  const style = a.cursor === "bar" || a.cursor === "underline" ? a.cursor : "block";
  return {
    cursorStyle: style,
    cursorInactiveStyle: style === "block" ? "outline" : style,
    cursorWidth: 2,
    cursorBlink: a.cursorBlink === true,
  } as const;
}

export function termTheme(c: TermColors, dark: boolean) {
  return {
    background: c.background,
    foreground: c.foreground,
    cursor: c.cursor,
    cursorAccent: c.background,
    selectionBackground: c.selection,
    ...(dark ? DARK : LIGHT),
  };
}

/** A new channel for a project folder: the name is the folder name, the agent is the default from settings. */
export function channelDraft(
  dir: string,
  defaultAgent: unknown,
): { name: string; dir: string; agent: string; command: string } {
  return {
    name: baseName(dir),
    dir,
    agent: typeof defaultAgent === "string" && defaultAgent ? defaultAgent : "claude",
    command: "",
  };
}

/** A channel Flow starts right after opening (the "Install" button in agent settings). */
export const AUTOSTART_KEY = "flowAutostart";

/** Conversation logs: normal settings with defaults (90 days, delete), even if saved only partially. */
export function logSettings(raw: unknown): {
  dir: string;
  keepDays: number;
  maxMb: number;
  maxFiles: number;
  action: "delete" | "compress";
} {
  const r = (raw && typeof raw === "object" ? raw : {}) as Record<string, unknown>;
  const n = (v: unknown, d: number) => (typeof v === "number" && Number.isFinite(v) && v >= 0 ? Math.floor(v) : d);
  return {
    dir: typeof r.dir === "string" ? r.dir : "",
    keepDays: n(r.keepDays, 90),
    maxMb: n(r.maxMb, 0),
    maxFiles: n(r.maxFiles, 0),
    action: r.action === "compress" ? "compress" : "delete",
  };
}

/** What one server's state looks like: `ok` — everything is on the server, `push` — something to push, `pull` — the server is newer,
 * `off` — the server did not respond, `wait` — not checked yet. */
export type RemoteTone = "ok" | "push" | "pull" | "off" | "wait";
export type RemoteBadge = {
  name: string;
  tone: RemoteTone;
  ahead: number;
  newBranch: boolean;
  tags: string[];
  reason: string | null;
};

export function remoteBadge(r: GitRemote): RemoteBadge {
  if (r.state === "unreachable")
    return { name: r.name, tone: "off", ahead: 0, newBranch: false, tags: [], reason: r.reason };
  const ahead = r.ahead ?? 0;
  const tone: RemoteTone =
    r.missingBranch || ahead > 0 || r.missingTags.length > 0
      ? "push"
      : r.newerUnknown || (r.behind ?? 0) > 0
        ? "pull"
        : "ok";
  return { name: r.name, tone, ahead, newBranch: r.missingBranch, tags: r.missingTags, reason: null };
}

/** The worst state among servers — for the compact marker next to a project. */
export function worstTone(badges: RemoteBadge[]): RemoteTone | null {
  const order: RemoteTone[] = ["push", "off", "pull", "wait", "ok"];
  return badges.length ? (order.find((t) => badges.some((b) => b.tone === t)) ?? null) : null;
}

/** Merge a new response with the previous one: a local check does not erase the known server state. */
export function mergeGit(prev: GitState | undefined, next: GitState): GitState {
  return next.remotes === null && prev?.remotes ? { ...next, remotes: prev.remotes } : next;
}

/** Notify about "agent is waiting" only if the user is not looking at this very channel. */
export function shouldNotify(watching: boolean): boolean {
  return !watching;
}

/** Badge on the "Flow" menu item: waiting agents and an unseen failure. */
export function navBadge(
  list: Pick<FlowChannel, "id" | "running" | "waiting" | "exit">[],
  seenFailed: Set<number>,
): { waiting: number; failed: boolean } {
  return {
    waiting: list.filter((c) => c.running && c.waiting).length,
    failed: list.some((c) => !c.running && c.exit !== null && c.exit !== 0 && !seenFailed.has(c.id)),
  };
}

/** Text from a terminal "copy to clipboard" request (OSC 52, the way tmux copies): `c;<base64>`. `null` — not a copy. */
export function osc52Text(data: string): string | null {
  const i = data.indexOf(";");
  const b64 = i >= 0 ? data.slice(i + 1) : "";
  if (!b64 || b64 === "?") return null;
  try {
    const bin = atob(b64);
    return new TextDecoder().decode(Uint8Array.from(bin, (ch) => ch.charCodeAt(0)));
  } catch {
    return null;
  }
}

/** A channel quick command: the text is pasted into the agent's terminal; `enter` — send immediately. */
export type Snippet = { name: string; text: string; enter: boolean };

/** Commands offered until the user saves their own: questions that change nothing, in the interface language. They are
 * only inserted (not sent), so the user sees the text before the agent does. */
export function defaultSnippets(t: (key: Key) => string): Snippet[] {
  return [
    { name: t("snip.defOverview"), text: t("snip.defOverviewText"), enter: false },
    { name: t("snip.defReview"), text: t("snip.defReviewText"), enter: false },
    { name: t("snip.defSummary"), text: t("snip.defSummaryText"), enter: false },
  ];
}

/** Commands from settings (`flowSnippets`); if unset — the defaults. Empty and broken entries are discarded. */
export function snippetsFrom(raw: unknown, t: (key: Key) => string): Snippet[] {
  if (!Array.isArray(raw)) return defaultSnippets(t);
  return raw
    .filter((x): x is Record<string, unknown> => !!x && typeof x === "object")
    .map((x) => ({ name: String(x.name ?? "").trim(), text: String(x.text ?? ""), enter: x.enter !== false }))
    .filter((x) => x.name && x.text.trim())
    .slice(0, 30);
}

/** Settings tab to open when navigating from another page. */
export const SETTINGS_TAB_KEY = "settingsTab";

/** Unified diff → per file (for viewing a session's changes). */
export function splitPatch(patch: string): { path: string; lines: string[] }[] {
  const out: { path: string; lines: string[] }[] = [];
  for (const line of patch.split("\n")) {
    const m = /^diff --git a\/(.+?) b\/(.+)$/.exec(line);
    if (m) {
      out.push({ path: m[2], lines: [] });
      continue;
    }
    const cur = out[out.length - 1];
    if (!cur || /^(index |--- |\+\+\+ |similarity |rename |new file|deleted file|old mode|new mode)/.test(line))
      continue;
    cur.lines.push(line);
  }
  return out;
}

/** Diff line class: added, removed, hunk header. */
export function diffLineKind(line: string): "add" | "del" | "hunk" | "ctx" {
  if (line.startsWith("@@")) return "hunk";
  if (line.startsWith("+")) return "add";
  if (line.startsWith("-")) return "del";
  return "ctx";
}

/** "2026-12-02 09:05" in local time (for conversation search). */
export function shortWhen(iso: string | null): string {
  if (!iso) return "";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
}

/** Snippet → [before, match, after]. Positions from the core are in characters (not UTF-16), so emoji don't shift the highlight. */
export function markParts(snippet: string, [start, len]: [number, number]): [string, string, string] {
  const cs = Array.from(snippet);
  return [cs.slice(0, start).join(""), cs.slice(start, start + len).join(""), cs.slice(start + len).join("")];
}

/** Terminal: a "custom command" without a command is the user's plain shell, not an agent. */
export function isTerminal(c: { agent: string; command: string }): boolean {
  return c.agent === "custom" && c.command.trim() === "";
}

/**
 * Mouse reports for the middle and right buttons (SGR `ESC[<b;x;yM/m` and legacy `ESC[M` + 3 bytes) are stripped:
 * agents (Claude Code, Codex) paste the selection or clipboard on them, so the conversation would receive text the user
 * never pasted. The wheel (b & 64) and the left button stay.
 */
export function dropPasteClicks(data: string): string {
  if (!data.includes("\x1b[")) return data;
  const paste = (b: number) => (b & 64) === 0 && ((b & 3) === 1 || (b & 3) === 2);
  return (
    data
      // eslint-disable-next-line no-control-regex -- mouse reports start with ESC
      .replace(/\x1b\[<(\d+);\d+;\d+[Mm]/g, (m, b: string) => (paste(Number(b)) ? "" : m))
      // eslint-disable-next-line no-control-regex -- mouse reports start with ESC
      .replace(/\x1b\[M([\s\S])[\s\S]{2}/g, (m, b: string) => (paste(b.charCodeAt(0) - 32) ? "" : m))
  );
}

/**
 * Paste into an agent's terminal only from a user action on that terminal itself; otherwise text from another page
 * could reach the agent, with a newline acting as Enter. A paste event doesn't say where it came from, so it is let
 * through only if, within a second before it, a paste key was pressed in this terminal (Ctrl/⌘+V, Shift+Insert) or the
 * wheel was clicked (on Linux that deliberately pastes the selection). A plain terminal has no restrictions.
 */
export function guardAgentPaste(
  el: HTMLElement,
  isAgent: () => boolean,
  now: () => number = Date.now,
  onBlocked: (b: PasteBlocked) => void = () => {},
): () => void {
  let gestureAt = -Infinity;
  let focusAt: number | null = null;
  const key = (e: KeyboardEvent) => {
    if (isPasteKey(e)) gestureAt = now();
  };
  const press = (e: MouseEvent) => {
    if (e.button === 1) gestureAt = now();
  };
  const focus = () => {
    focusAt = now();
  };
  const blur = () => {
    focusAt = null;
  };
  const paste = (e: Event) => {
    if (!isAgent() || now() - gestureAt < PASTE_GESTURE_MS) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    const text = (e as ClipboardEvent).clipboardData?.getData("text/plain") ?? "";
    const ms = (t: number | null) => (t === null || !Number.isFinite(t) ? null : Math.round(now() - t));
    onBlocked({
      lines: text ? text.split("\n").length : 0,
      chars: text.length,
      sinceGestureMs: ms(gestureAt),
      focusedMs: ms(focusAt),
    });
  };
  el.addEventListener("keydown", key, true);
  el.addEventListener("mousedown", press, true);
  el.addEventListener("focusin", focus, true);
  el.addEventListener("focusout", blur, true);
  el.addEventListener("paste", paste, true);
  return () => {
    el.removeEventListener("keydown", key, true);
    el.removeEventListener("mousedown", press, true);
    el.removeEventListener("focusin", focus, true);
    el.removeEventListener("focusout", blur, true);
    el.removeEventListener("paste", paste, true);
  };
}

/** How long after a paste key or a wheel click we still wait for the paste event itself. */
const PASTE_GESTURE_MS = 1000;

/** Keys the user pastes with deliberately: Ctrl/⌘+V and Shift+Insert. */
function isPasteKey(e: KeyboardEvent): boolean {
  return ((e.ctrlKey || e.metaKey) && letterKey(e) === "v") || (e.shiftKey && e.key === "Insert");
}

/** Wheel (middle button) click closes a channel or opens a terminal. */
export function isMiddleClick(e: { button: number }): boolean {
  return e.button === 1;
}

/** Wheel click on an empty spot of the channel list (not on a channel) opens a new terminal. */
export function isEmptyListSpot(target: EventTarget | null): boolean {
  return !(target instanceof Element) || target.closest(".flow-channel") === null;
}

/** New channel order after dragging `drag` before (`after` = false) or after `target`. */
export function reorder<T>(ids: T[], drag: T, target: T, after: boolean): T[] {
  if (drag === target || !ids.includes(drag) || !ids.includes(target)) return ids;
  const rest = ids.filter((id) => id !== drag);
  rest.splice(rest.indexOf(target) + (after ? 1 : 0), 0, drag);
  return rest;
}

/** Claude Code in a channel draws with a different theme than the app: the theme is picked when the agent starts, so after
 *  switching the theme or updating, the channel needs a restart. There is no hint for an unknown theme. */
export function agentThemeStale(
  ch: { agent: string; running: boolean; agentDark?: boolean | null },
  dark: boolean,
): boolean {
  return ch.agent === "claude" && ch.running && typeof ch.agentDark === "boolean" && ch.agentDark !== dark;
}

type BufLine = { isWrapped: boolean; translateToString(trimRight?: boolean): string };

/**
 * The whole terminal history (xterm.js buffer) as plain text for "Channel text": a line wrapped at screen width is
 * joined back into one, trailing spaces and empty lines at the bottom are removed.
 */
export function bufferText(buf: { length: number; getLine(i: number): BufLine | undefined }): string {
  const out: string[] = [];
  for (let i = 0; i < buf.length; i++) {
    const line = buf.getLine(i);
    if (!line) continue;
    const next = buf.getLine(i + 1);
    const part = line.translateToString(!next?.isWrapped);
    if (line.isWrapped && out.length) out[out.length - 1] += part;
    else out.push(part);
  }
  const lines = out.map((l) => l.trimEnd());
  while (lines.length && !lines[lines.length - 1]) lines.pop();
  return lines.join("\n");
}
