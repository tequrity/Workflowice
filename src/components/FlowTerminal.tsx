// Flow channel terminal. One channel is on screen; the core buffers output of hidden ones. Terminals of recently
// shown channels (up to KEEP) stay alive off screen, so switching back is instant: the core sends only what the
// channel printed while hidden instead of repainting the whole saved screen (up to 512 KB) every time.
import { copyText } from "../lib/copyOnSelect";
import { attachGpuRenderer } from "../lib/gpuTerm";
import { Channel } from "@tauri-apps/api/core";
import { FitAddon } from "@xterm/addon-fit";
import { WebglAddon } from "@xterm/addon-webgl";
import { Terminal } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";
import { useEffect, useRef } from "react";
import { api, type FlowChannel } from "../api";
import {
  TERM_OPTIONS,
  bufferText,
  cursorOptions,
  dropPasteClicks,
  guardAgentPaste,
  isCopy,
  isPaste,
  isTerminal,
  osc52Text,
  parseAttach,
  SIZED,
  passToApp,
  pasteUnlessNative,
  termTheme,
  termsToDrop,
  toBytes,
} from "../lib/flow";
import { markChannelSeen } from "../lib/flowBadge";
import { filesOf, keepFiles, promptText } from "../lib/flowFiles";
import { attachQuill } from "../lib/quillCaret";
import { inputQueue } from "../lib/inputQueue";
import { replayGate, type ReplayGate } from "../lib/replayGate";
import { useApp } from "../state/app";
import { luminance } from "../theme/tokens";

/** The font of every terminal. */
export const termFont = "'JetBrains Mono', 'Fira Code', 'Cascadia Mono', 'DejaVu Sans Mono', Consolas, monospace";

/**
 * The terminal font finished loading. xterm measures a cell once, with whatever font is there at the time (often a
 * fallback while the theme still loads its fonts, as in Cathedral), and keeps those metrics after the real font
 * arrives, which makes the bottom row overflow the frame. So once JetBrains Mono has loaded, re-measure and refit.
 */
export function isTermFont(faces: Iterable<{ family: string }>): boolean {
  for (const f of faces) if (f.family.replace(/["']/g, "") === "JetBrains Mono") return true;
  return false;
}
/** Terminal colours of the current style. */
export function termThemeFromCss() {
  const css = getComputedStyle(document.documentElement);
  const v = (name: string, fallback: string) => css.getPropertyValue(name).trim() || fallback;
  const background = v("--term-bg", v("--card", "#ffffff"));
  // --term-cursor is the style's own cursor color (Grimoire: transparent, a quill replaces it, lib/quillCaret).
  const c = {
    background,
    foreground: v("--term-ink", v("--ink", "#111111")),
    cursor: v("--term-cursor", v("--accent", "#5b5ff0")),
    selection: v("--accent-soft", "#d0d4ff"),
  };
  return termTheme(c, /^#[0-9a-f]{6}$/i.test(background) ? luminance(background) < 0.25 : false);
}

/** Input into channels is queued (see lib/inputQueue). */
const sendInput = inputQueue(api.flowInput);

/** The terminal currently on screen (one per page), for quick commands. */
let shown: { t: Terminal; id: number; live: () => boolean } | null = null;

/** Insert text into the channel terminal as a clipboard paste (the agent sees it whole, with line breaks) and press
 * Enter if needed. `false` if the channel is not on screen or not running. */
export function pasteToTerminal(id: number, text: string, enter: boolean): boolean {
  if (!shown || shown.id !== id || !shown.live()) return false;
  const t = shown.t;
  t.paste(text);
  if (enter) setTimeout(() => sendInput(id, "\r"), 80);
  t.focus();
  return true;
}

/** Who shows a pasted file that couldn't be kept (too big, disk full): the page's error line. */
let fileError: (e: unknown) => void = () => {};
export function onFileError(f: (e: unknown) => void): () => void {
  fileError = f;
  return () => {
    if (fileError === f) fileError = () => {};
  };
}

/** Files pasted or dropped into a channel: kept by the core, their paths typed into the prompt. */
async function typeFiles(id: number, t: Terminal, files: File[]) {
  try {
    const paths = await keepFiles(files, (name, bytes) => api.flowFileSave(id, name, bytes));
    t.paste(promptText(paths));
    t.focus();
  } catch (e) {
    fileError(e);
  }
}

/** The whole in-app terminal history of the channel as plain text (channel without tmux). */
export function channelText(id: number): string {
  const e = cache.get(id);
  return e ? bufferText(e.t.buffer.active) : "";
}

/** The rows on the channel's screen now (what the agent shows), as text; empty if the channel has no terminal yet. */
export function screenLines(id: number): string[] {
  const e = cache.get(id);
  if (!e) return [];
  const b = e.t.buffer.active;
  const out: string[] = [];
  for (let y = 0; y < e.t.rows; y++) out.push(b.getLine(b.baseY + y)?.translateToString(true) ?? "");
  return out;
}

/** Type a message into the agent as a paste (it arrives whole, line breaks included) and press Enter, without moving
 *  focus to the terminal (the chat keeps it). `false` if the channel has no terminal. */
export function typeIntoAgent(id: number, text: string): boolean {
  const e = cache.get(id);
  if (!e) return false;
  e.t.paste(text);
  setTimeout(() => sendInput(id, "\r"), 80);
  return true;
}

/** Send keys to the agent as typed (a menu choice, Esc, an arrow). */
export function sendKeys(id: number, data: string): void {
  sendInput(id, data);
}

/** Keep pasted or dropped files for the channel and return their paths, quoted, ready to type. */
export async function keepForChannel(id: number, files: File[]): Promise<string> {
  const paths = await keepFiles(files, (name, bytes) => api.flowFileSave(id, name, bytes));
  return promptText(paths);
}

/** Return focus to the on-screen channel terminal (after the split menu, renaming). One frame later, because
 *  closing menus and dialogs still hand focus back to the button that opened them. */
export function focusTerminal(id: number): void {
  requestAnimationFrame(() => {
    if (shown?.id === id) shown.t.focus();
  });
}

/** How many terminals to keep off screen (each holds up to 5,000 lines of history). */
const KEEP = 8;

type Entry = {
  id: number;
  t: Terminal;
  fit: FitAddon;
  /** The element xterm is opened in; moved into the markup of whoever shows the channel. */
  host: HTMLDivElement;
  opened: boolean;
  live: boolean;
  agent: boolean;
  /** What this terminal already shows (core marker); `null` means nothing, the next attach is a full one. */
  mark: { epoch: number; end: number } | null;
  /** Terminal replies to queries from a replayed screen are not sent to the program (see lib/replayGate). */
  gate: ReplayGate | null;
  /** Saved screens still being drawn: meanwhile the terminal keeps the size they were printed for. */
  replays: number;
  /** Another device has set the size; until the person comes back here, this terminal follows it. */
  borrowed: boolean;
  dispose: () => void;
};

const cache = new Map<number, Entry>();
/** Display order: oldest to most recent. */
let order: number[] = [];

if (typeof document !== "undefined" && document.fonts?.addEventListener) {
  document.fonts.addEventListener("loadingdone", (ev) => {
    if (!isTermFont((ev as FontFaceSetLoadEvent).fontfaces)) return;
    for (const e of cache.values()) {
      // Same family as a different string, so xterm sees an option change and re-measures the cell.
      e.t.options.fontFamily = e.t.options.fontFamily === termFont ? `${termFont} ` : termFont;
      if (e.host.offsetWidth) fitToBox(e);
    }
  });
}

/** Fit the terminal to its card and tell the program the new size (after the saved screen is drawn). */
function fitToBox(e: Entry) {
  if (e.replays) return;
  e.borrowed = false;
  e.fit.fit();
  if (e.live) api.flowResize(e.id, e.t.cols, e.t.rows).catch(() => {});
}

function create(id: number, appearance: Parameters<typeof cursorOptions>[0]): Entry {
  const host = document.createElement("div");
  host.className = "flow-term-box";
  const t = new Terminal({
    ...TERM_OPTIONS,
    fontFamily: termFont,
    theme: termThemeFromCss(),
    ...cursorOptions(appearance),
  });
  const fit = new FitAddon();
  t.loadAddon(fit);
  const e: Entry = {
    id,
    t,
    fit,
    host,
    opened: false,
    live: false,
    agent: false,
    mark: null,
    gate: null,
    replays: 0,
    borrowed: false,
    dispose: () => {},
  };
  const unguard = guardAgentPaste(
    host,
    () => e.agent,
    Date.now,
    (b) => {
      api.flowPasteBlocked(id, b).catch(() => {});
    },
  );
  // A paste with files (a screenshot, a copied file) and files dropped on the terminal go to the agent as paths. Runs
  // after the guard above, so a paste the person didn't make is still blocked. A plain terminal gets paths too.
  const pasteFiles = (ev: ClipboardEvent) => {
    const files = filesOf(ev.clipboardData);
    if (!files.length || !e.live) return;
    ev.preventDefault();
    ev.stopImmediatePropagation();
    void typeFiles(id, t, files);
  };
  const dragOver = (ev: DragEvent) => {
    if (Array.from(ev.dataTransfer?.types ?? []).includes("Files")) {
      ev.preventDefault();
      if (ev.dataTransfer) ev.dataTransfer.dropEffect = "copy";
    }
  };
  const drop = (ev: DragEvent) => {
    const files = filesOf(ev.dataTransfer);
    if (!files.length) return;
    ev.preventDefault();
    ev.stopPropagation();
    if (e.live) void typeFiles(id, t, files);
  };
  // The person is back at this window: the terminal gets its size again.
  const back = () => {
    if (e.borrowed) fitToBox(e);
  };
  host.addEventListener("pointerdown", back, true);
  host.addEventListener("keydown", back, true);
  host.addEventListener("paste", pasteFiles, true);
  host.addEventListener("dragover", dragOver);
  host.addEventListener("drop", drop);
  // tmux copies a mouse selection via an OSC 52 request; put the text into the system clipboard.
  t.parser.registerOscHandler(52, (data) => {
    const text = osc52Text(data);
    if (text) {
      navigator.clipboard.writeText(text).catch(() => {});
      api.flowPrimary(text).catch(() => {});
    }
    return true;
  });
  // A mouse selection (with Shift in tmux) also goes to the Linux primary selection so middle-click pastes exactly it.
  let selTimer = 0;
  t.onSelectionChange(() => {
    clearTimeout(selTimer);
    selTimer = window.setTimeout(() => {
      const sel = t.getSelection();
      if (sel) {
        api.flowPrimary(sel).catch(() => {});
        copyText(sel);
      }
    }, 200);
  });
  t.onData((d) => {
    // Agents get no middle or right mouse clicks, because agents paste the clipboard on them. A plain terminal gets
    // everything.
    const out = e.agent ? dropPasteClicks(d) : d;
    if (out && e.live && e.gate?.canSend() !== false) sendInput(id, out);
  });
  t.attachCustomKeyEventHandler((ev) => {
    if (ev.type !== "keydown") return true;
    if (passToApp(ev)) return false;
    if (isCopy(ev)) {
      const sel = t.getSelection();
      if (sel) navigator.clipboard.writeText(sel).catch(() => {});
      return false;
    }
    if (isPaste(ev)) {
      // Where the system sends no paste event of its own, the core reads the clipboard: text, or a picture it keeps.
      pasteUnlessNative(
        host,
        () => api.flowClipboardPaste(id),
        (x) => t.paste(x),
      );
      return false;
    }
    return true;
  });
  const unquill = attachQuill(t, host);
  e.dispose = () => {
    unguard();
    host.removeEventListener("pointerdown", back, true);
    host.removeEventListener("keydown", back, true);
    host.removeEventListener("paste", pasteFiles, true);
    host.removeEventListener("dragover", dragOver);
    host.removeEventListener("drop", drop);
    unquill();
    clearTimeout(selTimer);
    t.dispose();
    host.remove();
  };
  return e;
}

/** Channel terminal: saved or new; marked as most recently shown, excess old ones are pruned. */
function take(id: number, appearance: Parameters<typeof cursorOptions>[0]): Entry {
  let e = cache.get(id);
  if (!e) {
    e = create(id, appearance);
    cache.set(id, e);
  }
  order = [...order.filter((x) => x !== id), id];
  return e;
}

/** Prune terminals of channels that no longer exist and excess old ones (Flow calls this when the channel list changes). */
export function pruneTerminals(alive: number[]) {
  const drop = termsToDrop(order, new Set(alive), KEEP, shown?.id ?? null);
  for (const id of drop) {
    cache.get(id)?.dispose();
    cache.delete(id);
  }
  order = order.filter((id) => !drop.includes(id));
}

/** `session` changes after every channel start, so the terminal attaches to the new process. */
export function FlowTerminal({ channel, session }: { channel: FlowChannel; session: number }) {
  const { appearance, dark, fail } = useApp();
  const box = useRef<HTMLDivElement>(null);
  const appearanceRef = useRef(appearance);
  useEffect(() => {
    appearanceRef.current = appearance;
    const e = cache.get(channel.id);
    if (e) {
      e.live = channel.running;
      e.agent = !isTerminal(channel);
    }
  });

  // Colors and font size come from the app theme (after the new CSS variables apply), for all saved terminals.
  // Font size, cursor and fit happen in the first frame; colors one frame after the page, so the new theme's first
  // frame does not wait for the terminal (the GPU renderer rebuilds its glyph atlas for new colors).
  useEffect(() => {
    let colors = 0;
    const r = requestAnimationFrame(() => {
      const fontSize = Math.max(11, Math.min(20, appearance.fontSize - 1));
      const cursor = cursorOptions(appearance);
      // Only what actually changed: every option assignment repaints the terminal. `fit` always runs: it fits a
      // freshly shown terminal to the card and does nothing if the size is unchanged.
      for (const e of cache.values()) {
        e.host.dataset.blink = String(cursor.cursorBlink);
        if (e.t.options.fontSize !== fontSize) e.t.options.fontSize = fontSize;
        for (const [k, v] of Object.entries(cursor) as [keyof typeof cursor, never][])
          if (e.t.options[k] !== v) e.t.options[k] = v;
      }
      const e = shown && cache.get(shown.id);
      if (e) fitToBox(e); // the program has to know: another font size means other columns and rows
      colors = requestAnimationFrame(() => {
        const theme = termThemeFromCss();
        // New colors mean a new xterm <style> and a full-page style recalculation: only when they really differ.
        for (const e of cache.values())
          if (JSON.stringify(e.t.options.theme) !== JSON.stringify(theme)) e.t.options.theme = theme;
      });
    });
    return () => {
      cancelAnimationFrame(r);
      cancelAnimationFrame(colors);
    };
  }, [appearance, dark]); // `dark`: system theme change while "Follow system" is selected

  // Show the channel terminal and attach to output: saved output first (or only new), then live.
  const hasScreen = channel.running || channel.exit !== null;
  useEffect(() => {
    const id = channel.id;
    const e = take(id, appearanceRef.current);
    e.live = channel.running;
    e.agent = !isTerminal(channel);
    box.current!.appendChild(e.host);
    if (!e.opened) {
      e.t.open(e.host);
      e.opened = true;
      // GPU rendering goes after open: it needs an element already attached to the page.
      const host = e.host;
      host.dataset.gpu = String(
        attachGpuRenderer(
          e.t,
          () => new WebglAddon(),
          () => {
            host.dataset.gpu = "false";
          },
        ),
      );
    }
    let pending = 0;
    const ro = new ResizeObserver(() => {
      cancelAnimationFrame(pending);
      pending = requestAnimationFrame(() => {
        if (box.current?.offsetWidth) fitToBox(e);
      });
    });
    ro.observe(box.current!);
    e.borrowed = false;
    const focused = () => {
      if (e.borrowed) fitToBox(e);
    };
    window.addEventListener("focus", focused);
    const off = () => {
      ro.disconnect();
      window.removeEventListener("focus", focused);
      cancelAnimationFrame(pending);
      e.host.remove();
    };
    if (!hasScreen) {
      e.t.reset();
      e.mark = null;
      return off;
    }
    let alive = true;
    let first = true;
    let fresh = true;
    const ch = new Channel<ArrayBuffer | number[]>();
    let gate = replayGate();
    e.gate = gate;
    ch.onmessage = (m) => {
      if (!alive) return;
      let bytes = toBytes(m);
      if (!first && bytes.length === 0) {
        // The page fell too far behind the output: what comes next is the screen again, as after connecting.
        // Or somebody else has changed the size.
        first = true;
        return;
      }
      if (first && !fresh && bytes[0] === SIZED) {
        first = false;
        const { cols, rows } = parseAttach(bytes);
        const own = e.fit.proposeDimensions();
        e.borrowed = own?.cols !== cols || own?.rows !== rows;
        // After the output before it is drawn, which was printed for the old size.
        e.t.write("", () => {
          if (e.t.cols !== cols || e.t.rows !== rows) e.t.resize(cols, rows);
        });
        return;
      }
      if (first) {
        first = false;
        if (!fresh) {
          gate = replayGate();
          e.gate = gate;
        }
        fresh = false;
        const h = parseAttach(bytes);
        if (h.full) e.t.reset();
        // Draw the output at the size it was printed for (while hidden, the window or the font may have changed, and a
        // session picked up after a restart has its own size); otherwise its lines land in the wrong places. Only then
        // fit the card, which makes the program redraw.
        if (e.t.cols !== h.cols || e.t.rows !== h.rows) e.t.resize(h.cols, h.rows);
        e.mark = h.mark;
        bytes = h.rest;
      } else if (e.mark) {
        e.mark = { ...e.mark, end: e.mark.end + bytes.length };
      }
      const g = gate;
      const replay = g.begin();
      if (!replay) return e.t.write(bytes);
      e.replays++;
      e.t.write(bytes, () => {
        g.end();
        e.replays--;
        if (alive && !e.borrowed) fitToBox(e);
      });
    };
    const attached = api.flowAttach(id, e.mark, ch);
    attached
      .then(() => {
        e.t.focus();
        markChannelSeen(id);
        shown = { t: e.t, id, live: () => e.live };
      })
      .catch(fail);
    return () => {
      alive = false;
      // Bytes arriving after detach are delivered by the core on the next display; the marker is kept.
      if (shown?.id === id) shown = null;
      attached.then((n) => api.flowDetach(id, n)).catch(() => {});
      off();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- the effect above updates channel start and state
  }, [channel.id, hasScreen, session, fail]);

  // Padding and border sit on the outer element and the terminal in an inner one without them: the xterm.js fit addon
  // measures the parent including padding, which would hide the bottom row under the edge.
  return <div className="flow-term" data-testid="flow-terminal" ref={box} />;
}

/** Terminal size for starting a process (before it appears on screen): exact if a terminal is already on the page. */
export function guessSize(el: HTMLElement | null): { cols: number; rows: number } {
  for (const e of cache.values()) {
    const d = e.opened && e.host.isConnected ? e.fit.proposeDimensions() : undefined;
    if (d?.cols && d.rows) return { cols: Math.max(40, d.cols), rows: Math.max(10, d.rows) };
  }
  const w = el?.clientWidth ?? 900;
  const h = el?.clientHeight ?? 500;
  return { cols: Math.max(40, Math.floor((w - 16) / 8.4)), rows: Math.max(10, Math.floor((h - 16) / 17)) };
}
