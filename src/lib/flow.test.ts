import { describe, expect, it, vi } from "vitest";
import type { FlowChannel } from "../api";
import { LANGS, translate, type Key } from "../i18n";
import {
  TERM_OPTIONS,
  markParts,
  isSearchKey,
  shortWhen,
  baseName,
  diffLineKind,
  splitPatch,
  logSettings,
  snippetsFrom,
  navBadge,
  osc52Text,
  mergeGit,
  remoteBadge,
  worstTone,
  channelDraft,
  channelHotkey,
  channelsOf,
  channelState,
  isCopy,
  isPaste,
  pasteUnlessNative,
  isMarkdown,
  isProject,
  parentOf,
  passToApp,
  termTheme,
  toBytes,
  isTerminal,
  isMiddleClick,
  isEmptyListSpot,
  dropPasteClicks,
  cursorOptions,
  guardAgentPaste,
  parseAttach,
  termsToDrop,
  reorder,
  agentThemeStale,
  exitNote,
  bufferText,
} from "./flow";

const k = (
  key: string,
  mods: Partial<{ ctrlKey: boolean; metaKey: boolean; altKey: boolean; shiftKey: boolean; code: string }> = {},
) => ({ key, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...mods });

const ch = (id: number, dir: string, extra: Partial<FlowChannel> = {}): FlowChannel => ({
  id,
  uid: String(id),
  revision: 1,
  name: String(id),
  dir,
  agent: "claude",
  command: "",
  position: id,
  createdAt: 0,
  running: false,
  unread: false,
  exit: null,
  ...extra,
});

describe("Flow hotkeys", () => {
  it("Ctrl+1…9 selects a channel by number, other combinations do not", () => {
    expect(channelHotkey(k("1", { ctrlKey: true }))).toBe(0);
    expect(channelHotkey(k("9", { metaKey: true }))).toBe(8);
    expect(channelHotkey(k("0", { ctrlKey: true }))).toBeNull();
    expect(channelHotkey(k("1"))).toBeNull();
    expect(channelHotkey(k("1", { ctrlKey: true, shiftKey: true }))).toBeNull();
    expect(channelHotkey(k("1", { ctrlKey: true, altKey: true }))).toBeNull();
  });

  it("the terminal hands only F1 and Ctrl+digit to the app, leaving Ctrl+C to the agent", () => {
    expect(passToApp(k("F1"))).toBe(true);
    expect(passToApp(k("3", { ctrlKey: true }))).toBe(true);
    expect(passToApp(k("c", { ctrlKey: true }))).toBe(false);
    expect(passToApp(k("p", { ctrlKey: true }))).toBe(false);
    expect(isCopy(k("C", { ctrlKey: true, shiftKey: true }))).toBe(true);
    expect(isCopy(k("c", { ctrlKey: true }))).toBe(false);
    expect(isCopy(k("С", { ctrlKey: true, shiftKey: true, code: "KeyC" }))).toBe(true); // Ukrainian layout
  });
});

describe("channel state", () => {
  it('new output outranks "running", and an error exit stands out', () => {
    expect(channelState({ running: true, unread: true, exit: null })).toBe("unread");
    expect(channelState({ running: true, unread: false, exit: null })).toBe("running");
    expect(channelState({ running: false, unread: false, exit: 1 })).toBe("failed");
    expect(channelState({ running: false, unread: false, exit: 0 })).toBe("stopped");
    expect(channelState({ running: false, unread: false, exit: null })).toBe("stopped");
    expect(channelState({ running: true, unread: true, exit: null, waiting: true })).toBe("waiting");
    expect(channelState({ running: false, unread: false, exit: 0, waiting: true })).toBe("stopped");
  });
});

describe("projects folder paths", () => {
  it("name and parent folder for Linux and Windows", () => {
    expect(baseName("/home/u/Projects/Workflowice/")).toBe("Workflowice");
    expect(baseName("C:\\Users\\u\\Проєкти\\Сайт")).toBe("Сайт");
    expect(parentOf("/home/u/Projects/app")).toBe("/home/u/Projects");
    expect(parentOf("C:\\p\\app")).toBe("C:\\p");
    expect(parentOf("/app")).toBe("/");
  });

  it("a project is a folder directly in the root, not deeper", () => {
    expect(isProject("/p/app", "/p")).toBe(true);
    expect(isProject("/p/app", "/p/")).toBe(true);
    expect(isProject("/p/app/src", "/p")).toBe(false);
  });

  it("folder channels are found regardless of a trailing slash", () => {
    const list = [ch(1, "/p/a"), ch(2, "/p/b/"), ch(3, "/p/ab")];
    expect(channelsOf(list, "/p/b").map((c) => c.id)).toEqual([2]);
    expect(channelsOf(list, "/p/a/").map((c) => c.id)).toEqual([1]);
  });

  it("notes open only for .md", () => {
    expect(isMarkdown("План.md")).toBe(true);
    expect(isMarkdown("README.MARKDOWN")).toBe(true);
    expect(isMarkdown("main.rs")).toBe(false);
  });

  it("channel draft: name from the folder, agent is the default or Claude", () => {
    expect(channelDraft("/p/Bakery", "codex")).toEqual({
      name: "Bakery",
      dir: "/p/Bakery",
      agent: "codex",
      command: "",
    });
    expect(channelDraft("/p/Bakery", undefined).agent).toBe("claude");
  });
});

describe("terminal", () => {
  it("output bytes arrive both as a buffer and as an array", () => {
    expect([...toBytes(new Uint8Array([104, 105]).buffer)]).toEqual([104, 105]);
    expect([...toBytes([208, 191])]).toEqual([208, 191]);
  });

  it("palette follows the theme, background and text come from the app theme", () => {
    const c = { background: "#fff", foreground: "#111", cursor: "#5b5ff0", selection: "#ddd" };
    expect(termTheme(c, false).background).toBe("#fff");
    expect(termTheme(c, true).red).not.toBe(termTheme(c, false).red);
  });
});

describe("terminal text", () => {
  // xterm.js buffer: a line that does not fit the width continues on the next one, marked isWrapped.
  const buf = (lines: [string, boolean][]) => ({
    length: lines.length,
    getLine: (i: number) =>
      lines[i]
        ? {
            isWrapped: lines[i][1],
            translateToString: (trim?: boolean) => (trim ? lines[i][0].trimEnd() : lines[i][0]),
          }
        : undefined,
  });

  it("the whole terminal history is one text; width-wrapped lines are joined back, trailing blanks dropped", () => {
    expect(
      bufferText(
        buf([
          ["рядок 1   ", false],
          ["довгий рядок, що ", false],
          ["перенісся", true],
          ["", false],
          ["кінець  ", false],
          ["   ", false],
          ["", false],
        ]),
      ),
    ).toBe("рядок 1\nдовгий рядок, що перенісся\n\nкінець");
  });
});

describe("conversation logs", () => {
  it("defaults are 90 days and deletion, a saved setting is not lost", () => {
    expect(logSettings(undefined)).toEqual({ dir: "", keepDays: 90, maxMb: 0, maxFiles: 0, action: "delete" });
    expect(logSettings({ dir: "/l", keepDays: 0, action: "compress", maxMb: -5 })).toEqual({
      dir: "/l",
      keepDays: 0,
      maxMb: 0,
      maxFiles: 0,
      action: "compress",
    });
  });
});

describe("git state per remote", () => {
  const ok = {
    name: "origin",
    url: "",
    state: "ok" as const,
    missingBranch: false,
    ahead: 0,
    behind: 0,
    newerUnknown: false,
    missingTags: [],
  };
  it("each remote is assessed separately", () => {
    expect(remoteBadge(ok).tone).toBe("ok");
    expect(remoteBadge({ ...ok, name: "forgejo", ahead: 2 })).toMatchObject({
      name: "forgejo",
      tone: "push",
      ahead: 2,
    });
    expect(remoteBadge({ ...ok, missingTags: ["v0.15.0"] })).toMatchObject({ tone: "push", tags: ["v0.15.0"] });
    expect(remoteBadge({ ...ok, missingBranch: true, ahead: 3 })).toMatchObject({ tone: "push", newBranch: true });
    expect(remoteBadge({ ...ok, ahead: null, behind: null, newerUnknown: true }).tone).toBe("pull");
    expect(remoteBadge({ name: "forgejo", url: "", state: "unreachable", reason: "немає відповіді" })).toMatchObject({
      tone: "off",
      reason: "немає відповіді",
    });
  });
  it("worst state: unpushed outranks an unreachable remote", () => {
    const b = [remoteBadge(ok), remoteBadge({ name: "f", url: "", state: "unreachable", reason: "x" })];
    expect(worstTone(b)).toBe("off");
    expect(worstTone([...b, remoteBadge({ ...ok, ahead: 1 })])).toBe("push");
    expect(worstTone([])).toBeNull();
  });
  it("a local check does not erase the known remote state", () => {
    const prev = { dir: "/p", local: null, remotes: [ok] };
    expect(mergeGit(prev, { dir: "/p", local: null, remotes: null }).remotes).toEqual([ok]);
    expect(mergeGit(prev, { dir: "/p", local: null, remotes: [] }).remotes).toEqual([]);
  });
});

describe("Flow badge in the menu", () => {
  const c = (id: number, extra: object) => ({ id, running: false, waiting: false, exit: null, ...extra });
  it("counts waiting agents and an unseen failure", () => {
    const list = [
      c(1, { running: true, waiting: true }),
      c(2, { running: true, waiting: true }),
      c(3, { exit: 2 }),
      c(4, { exit: 0 }),
    ];
    expect(navBadge(list, new Set())).toEqual({ waiting: 2, failed: true });
    expect(navBadge(list, new Set([3]))).toEqual({ waiting: 2, failed: false });
    expect(navBadge([c(5, { waiting: true })], new Set())).toEqual({ waiting: 0, failed: false });
  });
});

describe("copying from tmux (OSC 52)", () => {
  it("decodes text, including non-ASCII", () => {
    const b64 = btoa(String.fromCharCode(...new TextEncoder().encode("привіт tmux")));
    expect(osc52Text(`c;${b64}`)).toBe("привіт tmux");
    expect(osc52Text("c;?")).toBeNull();
    expect(osc52Text("c;%%%")).toBeNull();
  });
});

describe("channel quick commands", () => {
  const uk = (k: Key) => translate("uk", k);
  it.each(LANGS)("defaults in %s: localized, only inserted, never commit, push or rely on particular files", (lang) => {
    const list = snippetsFrom(undefined, (k) => translate(lang, k));
    expect(list.length).toBeGreaterThan(1);
    for (const s of list) {
      expect(s.enter, s.name).toBe(false);
      expect(s.name && s.text).toBeTruthy();
      expect(`${s.name} ${s.text}`).not.toMatch(/\.md|push|запуш|закоміть/i);
      if (lang !== "uk") expect(`${s.name} ${s.text}`).not.toMatch(/[а-яіїєґ]/i);
    }
  });
  it("saved commands are kept as is minus empty entries", () => {
    expect(snippetsFrom([], uk)).toEqual([]);
    const own = [{ name: "Закоміть і запуш", text: "Закоміть і запуш зміни.", enter: true }];
    expect(snippetsFrom(own, uk)).toEqual(own);
    expect(
      snippetsFrom(
        [{ name: " Тести ", text: "npm test", enter: false }, { name: "", text: "x" }, { name: "y", text: "  " }, 5],
        uk,
      ),
    ).toEqual([{ name: "Тести", text: "npm test", enter: false }]);
  });
});

describe("session diff view", () => {
  it("splits a diff into files without header lines", () => {
    const p =
      "diff --git a/src/a.ts b/src/a.ts\nindex 1..2 100644\n--- a/src/a.ts\n+++ b/src/a.ts\n@@ -1 +1 @@\n-old\n+new\ndiff --git a/нотатка.md b/нотатка.md\nnew file mode 100644\n@@ -0,0 +1 @@\n+x";
    expect(splitPatch(p)).toEqual([
      { path: "src/a.ts", lines: ["@@ -1 +1 @@", "-old", "+new"] },
      { path: "нотатка.md", lines: ["@@ -0,0 +1 @@", "+x"] },
    ]);
    expect(["@@ x", "+a", "-b", " c"].map(diffLineKind)).toEqual(["hunk", "add", "del", "ctx"]);
  });
});

describe("conversation search", () => {
  it("Ctrl+Shift+F opens search even from the terminal", () => {
    expect(isSearchKey(k("F", { ctrlKey: true, shiftKey: true }))).toBe(true);
    expect(passToApp(k("F", { ctrlKey: true, shiftKey: true }))).toBe(true);
    expect(isSearchKey(k("f", { ctrlKey: true }))).toBe(false);
    expect(isSearchKey(k("p", { ctrlKey: true, shiftKey: true }))).toBe(false);
  });
});

describe("time in search results", () => {
  it("short form: date and minutes in local time", () => {
    const d = new Date(2026, 11, 2, 9, 5);
    expect(shortWhen(d.toISOString())).toBe("2026-12-02 09:05");
    expect(shortWhen(null)).toBe("");
  });
});

describe("match highlight", () => {
  it("counts characters, not emoji halves", () => {
    expect(markParts("🙂 привіт світ", [2, 6])).toEqual(["🙂 ", "привіт", " світ"]);
  });
});

describe("TERM_OPTIONS — channel terminal", () => {
  // Claude Code draws its input box border and "❯" in gray 244, which is barely visible on the app's light background.
  it("faint agent text stays readable: minimum contrast is at least WCAG AA", () =>
    expect(TERM_OPTIONS.minimumContrastRatio).toBeGreaterThanOrEqual(4.5));
});

describe("terminals and closing channels", () => {
  it("a terminal is a custom channel without a command, not an agent or a server", () => {
    expect(isTerminal({ agent: "custom", command: "" })).toBe(true);
    expect(isTerminal({ agent: "custom", command: "  " })).toBe(true);
    expect(isTerminal({ agent: "custom", command: "npm run dev" })).toBe(false);
    expect(isTerminal({ agent: "claude", command: "" })).toBe(false);
  });

  it("the wheel is the middle button, not the left or right", () => {
    expect(isMiddleClick({ button: 1 })).toBe(true);
    expect(isMiddleClick({ button: 0 })).toBe(false);
    expect(isMiddleClick({ button: 2 })).toBe(false);
  });

  it("empty space in the list is not inside a channel", () => {
    const nav = document.createElement("nav");
    const ch = document.createElement("div");
    ch.className = "flow-channel";
    const name = document.createElement("span");
    ch.append(name);
    nav.append(ch);
    expect(isEmptyListSpot(nav)).toBe(true);
    expect(isEmptyListSpot(ch)).toBe(false);
    expect(isEmptyListSpot(name)).toBe(false);
  });
});

describe("dropPasteClicks", () => {
  it("strips middle and right clicks, keeps left clicks, motion and wheel", () => {
    const left = "\x1b[<0;5;5M\x1b[<0;5;5m",
      wheel = "\x1b[<65;5;5M",
      move = "\x1b[<35;6;5M";
    const data = `${left}\x1b[<1;5;5M\x1b[<1;5;5m\x1b[<2;5;5M\x1b[<34;6;5M\x1b[<2;5;5m${wheel}${move}`;
    expect(dropPasteClicks(data)).toBe(left + wheel + move);
  });
  it("the legacy mouse format too", () => {
    const enc = (b: number) => `\x1b[M${String.fromCharCode(b + 32)}%%`;
    expect(dropPasteClicks(enc(0) + enc(1) + enc(2) + enc(3))).toBe(enc(0) + enc(3));
  });
  it("leaves ordinary input untouched", () => {
    expect(dropPasteClicks("rust-analyzer\r")).toBe("rust-analyzer\r");
    expect(dropPasteClicks("\x1b[A\x1b[200~текст\x1b[201~")).toBe("\x1b[A\x1b[200~текст\x1b[201~");
  });
});

describe("terminal cursor", () => {
  it("comes from settings: block, bar or underline, blinking optional", () => {
    expect(cursorOptions({ cursor: "bar", cursorBlink: true })).toMatchObject({
      cursorStyle: "bar",
      cursorBlink: true,
      cursorInactiveStyle: "bar",
    });
    expect(cursorOptions({ cursor: "underline" })).toMatchObject({ cursorStyle: "underline", cursorBlink: false });
    expect(cursorOptions({ cursor: "block" })).toMatchObject({ cursorStyle: "block", cursorInactiveStyle: "outline" });
  });
  it("an unknown value falls back to block, as before", () => {
    expect(cursorOptions({ cursor: "zzz" }).cursorStyle).toBe("block");
    expect(cursorOptions({}).cursorStyle).toBe("block");
  });
});

describe("window-level paste into an agent terminal", () => {
  let clock = 0;
  function setup(agent: boolean) {
    const box = document.createElement("div");
    const textarea = document.createElement("textarea");
    box.appendChild(textarea);
    document.body.appendChild(box);
    const reached: string[] = [];
    textarea.addEventListener("paste", () => reached.push("paste"));
    clock = 10_000;
    const off = guardAgentPaste(
      box,
      () => agent,
      () => clock,
    );
    return { textarea, reached, off };
  }
  const pasteEvent = () => new Event("paste", { bubbles: true, cancelable: true });
  const middleUp = () => new MouseEvent("mouseup", { bubbles: true, cancelable: true, button: 1 });

  const middleDown = () => new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 1 });

  it("a paste without a terminal action (no key, no wheel) does not reach the agent", () => {
    const { textarea, reached, off } = setup(true);
    const p = pasteEvent();
    textarea.dispatchEvent(p);
    expect(reached).toEqual([]);
    expect(p.defaultPrevented).toBe(true);
    off();
  });

  it("logs a blocked paste without its text: lines, characters, circumstances", () => {
    const box = document.createElement("div");
    const ta = document.createElement("textarea");
    box.appendChild(ta);
    const got: unknown[] = [];
    let t = 50_000;
    const off = guardAgentPaste(
      box,
      () => true,
      () => t,
      (b) => got.push(b),
    );
    ta.dispatchEvent(new FocusEvent("focusin", { bubbles: true }));
    t += 40;
    const p = new Event("paste", { bubbles: true, cancelable: true }) as Event & { clipboardData: unknown };
    Object.defineProperty(p, "clipboardData", { value: { getData: () => "Кошик\nТестова Тека\nЗбережено" } });
    ta.dispatchEvent(p);
    expect(got).toEqual([{ lines: 3, chars: 28, sinceGestureMs: null, focusedMs: 40 }]);
    off();
  });

  it("middle-click paste in an agent terminal works and the click is not swallowed", () => {
    const { textarea, reached, off } = setup(true);
    const m = middleDown();
    textarea.dispatchEvent(m);
    textarea.dispatchEvent(middleUp());
    textarea.dispatchEvent(pasteEvent());
    expect(m.defaultPrevented).toBe(false);
    expect(reached).toEqual(["paste"]);
    off();
  });

  it("middle-click paste in a plain terminal works as before", () => {
    const { textarea, reached, off } = setup(false);
    const p = pasteEvent();
    textarea.dispatchEvent(p);
    expect(reached).toEqual(["paste"]);
    expect(p.defaultPrevented).toBe(false);
    off();
  });

  const key = (init: KeyboardEventInit) => new KeyboardEvent("keydown", { bubbles: true, ...init });

  it("keyboard paste reaches the agent: Ctrl+V and Shift+Insert", () => {
    const { textarea, reached, off } = setup(true);
    textarea.dispatchEvent(key({ key: "v", ctrlKey: true }));
    textarea.dispatchEvent(pasteEvent());
    textarea.dispatchEvent(key({ key: "Insert", shiftKey: true }));
    textarea.dispatchEvent(pasteEvent());
    expect(reached).toEqual(["paste", "paste"]);
    off();
  });

  it("keyboard paste reaches the agent with a Ukrainian layout too", () => {
    const { textarea, reached, off } = setup(true);
    textarea.dispatchEvent(key({ key: "М", code: "KeyV", ctrlKey: true, shiftKey: true }));
    textarea.dispatchEvent(pasteEvent());
    expect(reached).toEqual(["paste"]);
    off();
  });

  it("a paste a second after Ctrl+V (no longer from the key) does not reach the agent", () => {
    const { textarea, reached, off } = setup(true);
    textarea.dispatchEvent(key({ key: "v", ctrlKey: true }));
    clock += 1500;
    textarea.dispatchEvent(pasteEvent());
    textarea.dispatchEvent(key({ key: "v" }));
    textarea.dispatchEvent(pasteEvent());
    expect(reached).toEqual([]);
    off();
  });

  it("a left click does not allow pasting to the agent, and after unsubscribing there is no guard", () => {
    const { textarea, reached, off } = setup(true);
    textarea.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0 }));
    textarea.dispatchEvent(pasteEvent());
    expect(reached).toEqual([]);
    off();
    textarea.dispatchEvent(pasteEvent());
    expect(reached).toEqual(["paste"]);
  });
});

describe("saved channel terminals", () => {
  const head = (full: boolean, epoch: number, end: number, rest: number[]) => {
    const b = new Uint8Array(21 + rest.length);
    const v = new DataView(b.buffer);
    b[0] = full ? 0 : 1;
    v.setBigUint64(1, BigInt(epoch), true);
    v.setBigUint64(9, BigInt(end), true);
    v.setUint16(17, 120, true);
    v.setUint16(19, 32, true);
    b.set(rest, 21);
    return b;
  };

  it("first message header: full screen or only new output, timestamp and remaining bytes", () => {
    const a = parseAttach(head(true, 7, 1234, [104, 105]));
    expect([a.full, a.mark, [...a.rest]]).toEqual([true, { epoch: 7, end: 1234 }, [104, 105]]);
    expect([a.cols, a.rows]).toEqual([120, 32]);
    const b = parseAttach(head(false, 7, 1300, []));
    expect([b.full, b.mark.end, b.rest.length]).toEqual([false, 1300, 0]);
  });

  it("the header is read even from a message inside a larger buffer", () => {
    const big = new Uint8Array(40);
    big.set(head(false, 3, 99, [1]), 5);
    const p = parseAttach(big.subarray(5, 27));
    expect([p.full, p.mark, [...p.rest]]).toEqual([false, { epoch: 3, end: 99 }, [1]]);
  });

  it("terminals of deleted channels and the oldest over the limit are pruned, except the shown one", () => {
    expect(termsToDrop([1, 2, 3, 4], new Set([1, 2, 3, 4]), 3, 4)).toEqual([1]);
    expect(termsToDrop([1, 2, 3], new Set([1, 3]), 8, 3)).toEqual([2]);
    expect(termsToDrop([1, 2, 3], new Set([2, 3]), 2, 1)).toEqual([2]);
    expect(termsToDrop([5, 6], new Set([5, 6]), 8, null)).toEqual([]);
  });
});

describe("channel order by drag and drop", () => {
  it("before and after the target", () => {
    expect(reorder([1, 2, 3, 4], 4, 2, false)).toEqual([1, 4, 2, 3]);
    expect(reorder([1, 2, 3, 4], 1, 3, true)).toEqual([2, 3, 1, 4]);
    expect(reorder([1, 2, 3, 4], 1, 4, true)).toEqual([2, 3, 4, 1]);
    expect(reorder([1, 2, 3, 4], 3, 1, false)).toEqual([3, 1, 2, 4]);
  });

  it("onto itself or an unknown channel: no change", () => {
    expect(reorder([1, 2, 3], 2, 2, true)).toEqual([1, 2, 3]);
    expect(reorder([1, 2, 3], 9, 2, true)).toEqual([1, 2, 3]);
  });
});

describe("agentThemeStale", () => {
  const ch = { agent: "claude", running: true, agentDark: true };
  it("dark agent in a light app: hint", () => expect(agentThemeStale(ch, false)).toBe(true));
  it("themes match: no hint", () => expect(agentThemeStale(ch, true)).toBe(false));
  it("stopped, not Claude Code, or unknown theme: no hint", () => {
    expect(agentThemeStale({ ...ch, running: false }, false)).toBe(false);
    expect(agentThemeStale({ ...ch, agent: "codex" }, false)).toBe(false);
    expect(agentThemeStale({ ...ch, agentDark: null }, false)).toBe(false);
  });
});

describe("explanation after a channel exits", () => {
  it('a user stop is not reported as "exited (code 0)"', () => {
    expect(exitNote(0, true)).toEqual({ key: "flow.stoppedNote" });
    expect(exitNote(1, true)).toEqual({ key: "flow.stoppedNote" });
  });
  it("code 129…159 means terminated by a signal", () => {
    expect(exitNote(139, false)).toEqual({ key: "flow.exitedSignal", code: 139, signal: 11 });
  });
  it("anything else is a plain exit code", () => {
    expect(exitNote(0, false)).toEqual({ key: "flow.exited", code: 0 });
    expect(exitNote(127, false)).toEqual({ key: "flow.exited", code: 127 });
  });
});

describe("Ctrl+Shift+V", () => {
  const press = async (native: boolean) => {
    vi.useFakeTimers();
    const el = document.createElement("div");
    const read = vi.fn(async () => "text");
    const paste = vi.fn();
    pasteUnlessNative(el, read, paste);
    if (native) el.dispatchEvent(new Event("paste"));
    await vi.advanceTimersByTimeAsync(1000);
    vi.useRealTimers();
    return paste.mock.calls;
  };
  it("the webview pasted by itself: not pasted twice", async () => {
    expect(await press(true)).toEqual([]);
  });
  it("the webview did nothing (non-Latin layout): the core supplies the text", async () => {
    expect(await press(false)).toEqual([["text"]]);
  });
  it("is recognized in any layout, unlike Ctrl+V, which belongs to the agent", () => {
    const e = { key: "М", code: "KeyV", ctrlKey: true, metaKey: false, altKey: false, shiftKey: true };
    expect(isPaste(e)).toBe(true);
    expect(isPaste({ ...e, shiftKey: false })).toBe(false);
  });
});
