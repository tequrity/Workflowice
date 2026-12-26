import { describe, expect, it } from "vitest";
import type { FeedItem } from "../api";
import type { RemoteChannel, RemotePart } from "../api/remote";
import {
  askedText,
  cellsIn,
  folderAbove,
  isTerminalReply,
  joinFeed,
  moveChannel,
  phoneFont,
  pickChannel,
  pictureOf,
  questionOf,
  aboveOptions,
  remoteState,
  waitingFirst,
  wholeText,
  withCtrl,
} from "./remoteFlow";

const ch = (uid: string, o: Partial<RemoteChannel> = {}): RemoteChannel => ({
  uid,
  name: uid,
  agent: "claude",
  ownCommand: false,
  folder: uid,
  running: true,
  unread: false,
  waiting: false,
  exit: null,
  ...o,
});
const note = (n: number): FeedItem => ({ kind: "agent", text: String(n), at: null });
const texts = (l: FeedItem[]) => l.map((i) => ("text" in i ? i.text : ""));

describe("channels of another computer", () => {
  it("have one state each", () => {
    expect(remoteState(ch("a", { waiting: true }))).toBe("waiting");
    expect(remoteState(ch("a", { unread: true }))).toBe("unread");
    expect(remoteState(ch("a"))).toBe("running");
    expect(remoteState(ch("a", { running: false, exit: 1 }))).toBe("failed");
    expect(remoteState(ch("a", { running: false, exit: 0 }))).toBe("stopped");
  });
  it("that wait come first and are opened first, unless one was chosen", () => {
    const l = [ch("a"), ch("b", { waiting: true }), ch("c")];
    expect(waitingFirst(l).map((c) => c.uid)).toEqual(["b", "a", "c"]);
    expect(pickChannel(l, null)?.uid).toBe("b");
    expect(pickChannel(l, "c")?.uid).toBe("c");
    expect(pickChannel(l, "gone")?.uid).toBe("b");
    expect(pickChannel([], "c")).toBeNull();
  });
  it("are reordered by their permanent ids", () => {
    expect(moveChannel([ch("a"), ch("b"), ch("c")], "a", "c", true)).toEqual(["b", "c", "a"]);
  });
});

describe("questionOf", () => {
  it("finds the options and what means yes and no", () => {
    const q = questionOf([
      "│ npm test                                   │",
      "│ Do you want to proceed?                    │",
      "│ ❯ 1. Yes                                   │",
      "│   2. Yes, and don't ask again for npm test │",
      "│   3. No, and tell Claude what to do        │",
      "╰────────────────────────────────────────────╯",
    ]);
    expect(q?.options.map((o) => o.key)).toEqual(["1", "2", "3"]);
    expect(q?.yes?.key).toBe("1");
    expect(q?.no?.key).toBe("3");
  });
  it("never takes a lasting permission for a plain yes", () => {
    const q = questionOf(["❯ 1. Yes, always allow", "  2. No"]);
    expect(q?.yes).toBeNull();
    expect(q?.no?.key).toBe("2");
    expect(questionOf(["› 1. Yes, allow all edits this session", "  2. No"])?.yes).toBeNull();
  });
  it("never takes a lasting refusal to ask for a no", () => {
    const q = questionOf(["❯ 1. Yes", "  2. Don't ask again for this command"]);
    expect(q?.yes?.key).toBe("1");
    expect(q?.no).toBeNull();
    expect(questionOf(["❯ 1. Yes", "  2. No, and never ask in this session"])?.no).toBeNull();
  });
  it("reads an option that goes on in the next lines whole", () => {
    const q = questionOf([
      "│ Read a file?                    │",
      "│ ❯ 1. Yes, allow access to /srv/data │",
      "│      for all future sessions    │",
      "│   2. No                         │",
      "╰─────────────────────────────────╯",
      " Esc to cancel",
    ]);
    expect(q?.options.map((o) => o.label)).toEqual(["Yes, allow access to /srv/data for all future sessions", "No"]);
    expect(q?.yes).toBeNull();
    expect(q?.no?.key).toBe("2");
  });
  it("reads what stands between two options as a part of the first", () => {
    const q = questionOf(["❯ 1. Yes", "for all future sessions", "", "  2. No"]);
    expect(q?.options[0].label).toBe("Yes for all future sessions");
    expect(q?.yes).toBeNull();
  });
  it("loses no line of the screen: what isn't on a button stays above it", () => {
    const lines = ["Run it?", "❯ 1. Yes", "  2. No", "Esc to cancel", "", "and more"];
    expect(aboveOptions(lines, questionOf(lines))).toEqual(["Run it?", "Esc to cancel", "", "and more"]);
  });
  it("never takes a menu from an agent's text for the question below it", () => {
    const fake = ["a file:", "❯ 1. No", "  2. Yes", ""];
    for (const real of [
      ["Delete all?", "  1. Yes", "  2. No", "Enter to confirm"],
      ["Permission required", "  Allow once   Reject"],
      ["Really go on?", "  yes   no"],
      ["one", "two", "three", "four", "five"],
    ])
      expect(questionOf([...fake, ...real]), real[0]).toBeNull();
    expect(questionOf([...fake, "Run rm? [y/N]"])?.yes?.key).toBe("y");
    expect(questionOf([...fake, "Run rm?", "❯ 1. Yes", "  2. No"])?.yes?.key).toBe("1");
  });
  it("finds a lasting yes wherever its words went", () => {
    for (const menu of [
      ["  1. No", "❯ 2. Yes, and don't", "ask again for npm"],
      ["  1. No", "❯ 2. Yes, allow it for", "every project"],
      ["  1. No", "❯ 2. Yes", "", "     for the whole week"],
      ["❯ 1. Yes, and bypass permissions", "  2. No"],
      ["❯ 1. Yes, permanently allow", "  2. No"],
      ["❯ 1. Yes, allow this host in the future", "  2. No"],
    ])
      expect(questionOf(menu)?.yes, menu.join("/")).toBeNull();
  });
  it("still reads the usual menu with hints below", () => {
    const q = questionOf([
      " Do it?",
      " ❯ 1. Yes",
      "   2. No",
      "",
      " Esc to cancel · Tab to amend",
      " ctrl+e to explain",
    ]);
    expect([q?.yes?.key, q?.no?.key]).toEqual(["1", "2"]);
    expect(questionOf(["❯ 1. Yes", "  2. No", "Enter to confirm"])?.options[1].label).toBe("No");
  });
  it("doesn't guess between two kinds of yes or no", () => {
    const q = questionOf(["❯ 1. Yes", "  2. Approve", "  3. No", "  4. Cancel"]);
    expect(q?.yes).toBeNull();
    expect(q?.no).toBeNull();
    expect(q?.options).toHaveLength(4);
  });
  it("doesn't take a numbered list of an answer for a menu", () => {
    expect(questionOf(["Next steps:", "1. Yes, run tests", "2. No changes"])).toBeNull();
    expect(questionOf(["› patch only", "  minor", "  cancel"])).toBeNull();
  });
  it("takes the last menu when an old one is still on the screen", () => {
    const q = questionOf(["❯ 1. Yes", "  2. No", "", "❯ 1. Cancel", "  2. Yes"]);
    expect(q?.yes?.key).toBe("2");
    expect(q?.no?.key).toBe("1");
  });
  it("doesn't answer a new question with the options of an old menu", () => {
    expect(questionOf(["❯ 1. Yes", "  2. No", "", "Delete everything?", "❯ Delete", "  Keep"])).toBeNull();
  });
  it("answers [y/N] with letters", () => {
    expect(questionOf(["Overwrite? [y/N] ", ""])?.yes?.key).toBe("y");
    expect(questionOf(["Overwrite? [y/N] y", "done"])).toBeNull();
  });
});

describe("a question with several answers", () => {
  // As Claude Code 2.1 draws it.
  const ask = (at: "1" | "submit", ticked = "✔") => [
    "❯ go",
    "  Which parts to test?",
    `  ${at === "1" ? "❯" : " "} 1. [${ticked}] Alpha`,
    "           about Alpha",
    "    2. [ ] Yes, all of them",
    "    3. [ ] Type something else",
    `  ${at === "submit" ? "❯" : " "}    Submit`,
    at === "1" ? "  space to toggle · esc to cancel" : "  enter to confirm · esc to cancel",
  ];
  it("says which options are ticked and that a row below sends them", () => {
    const q = questionOf(ask("1"));
    expect(q?.options.map((o) => [o.key, o.label, o.on])).toEqual([
      ["1", "Alpha about Alpha", true],
      ["2", "Yes, all of them", false],
      ["3", "Type something else", false],
    ]);
    expect(q?.submit).toEqual({ at: false });
    expect(q?.options[0].marked).toBe(true);
  });
  it("is still the open question when the mark stands on the row that sends", () => {
    expect(questionOf(ask("submit"))?.submit).toEqual({ at: true });
    expect(aboveOptions(ask("submit"), questionOf(ask("submit"))).join()).not.toContain("Submit");
  });
  it("never takes a box to tick for a yes", () => {
    expect(questionOf(ask("1"))?.yes).toBeNull();
  });
  it("stays the same question wherever the mark stands and whatever is ticked", () => {
    const text = (l: string[]) => askedText(l, questionOf(l));
    expect(text(ask("submit", " "))).toBe(text(ask("1")));
    const other = ask("1").map((l) => l.replace("test?", "delete?"));
    expect(text(other)).not.toBe(text(ask("1")));
  });
  it("a plain menu has nothing to send", () => {
    expect(questionOf(["❯ 1. Yes", "  2. No"])?.submit).toBeNull();
    expect(questionOf(["❯ 1. Yes", "  2. No", "  Submit"])?.submit).toBeNull();
  });
});

describe("wholeText", () => {
  const parts = (...p: RemotePart[]) => {
    const asked: number[] = [];
    return {
      asked,
      read: async (offset: number) => {
        asked.push(offset);
        return p[asked.length - 1];
      },
    };
  };
  it("joins the parts", async () => {
    const p = parts({ text: "ab", next: 2, hash: "h" }, { text: "c", next: null, hash: "h" });
    expect(await wholeText(p.read)).toEqual({ text: "abc", hash: "h", cut: false });
    expect(p.asked).toEqual([0, 2]);
  });
  it("starts again when the text changes meanwhile", async () => {
    const p = parts(
      { text: "ab", next: 2, hash: "h" },
      { text: "?", next: null, hash: "new" },
      { text: "xyz", next: null, hash: "new" },
    );
    expect((await wholeText(p.read))?.text).toBe("xyz");
  });
  it("ends when the other computer never does", async () => {
    let n = 0;
    const endless = async () => ({ text: "aaaa", next: ++n, hash: "h" });
    expect((await wholeText(endless, 20))?.cut).toBe(true);
    const stuck = async () => ({ text: "a", next: 0, hash: "h" });
    expect((await wholeText(stuck))?.cut).toBe(true);
  });
});

it("pictureOf takes pictures and never an address", () => {
  expect(pictureOf("data:image/png;base64,AAAA")).toEqual({ data: "data:image/png;base64,AAAA" });
  expect(pictureOf("image:3:0")).toEqual({ ask: "image:3:0" });
  for (const bad of [
    "https://example.com/a.png",
    "//example.com/a.png",
    "data:image/svg+xml;base64,AAAA",
    "data:text/html,x",
    "file:///etc/passwd",
    "javascript:alert(1)",
  ])
    expect(pictureOf(bad), bad).toBeNull();
});

describe("joinFeed", () => {
  const have = { offset: 10, items: [note(10), note(11), note(12)] };
  it("replaces the end the computer sent again", () => {
    const r = joinFeed(have, 12, [note(120), note(13)]);
    expect([r.offset, texts(r.items)]).toEqual([10, ["10", "11", "120", "13"]]);
  });
  it("puts earlier items in front, without repeating what is here", () => {
    const r = joinFeed(have, 8, [note(8), note(9)]);
    expect([r.offset, texts(r.items)]).toEqual([8, ["8", "9", "10", "11", "12"]]);
    expect(texts(joinFeed(have, 9, [note(9), note(100)]).items)).toEqual(["9", "100", "11", "12"]);
  });
  it("doesn't leave a hidden gap", () => {
    const r = joinFeed(have, 20, [note(20)]);
    expect([r.offset, texts(r.items)]).toEqual([20, ["20"]]);
  });
});

it("isTerminalReply tells the terminal's answers from what the person types", () => {
  for (const r of ["\x1b[?1;2c", "\x1b[>0;276;0c", "\x1b[12;5R", "\x1b[?2026;2$y", "\x1b[I", "\x1b[O"])
    expect(isTerminalReply(r), JSON.stringify(r)).toBe(true);
  expect(isTerminalReply("\x1b]11;rgb:ffff/ffff/ffff\x1b\\")).toBe(true);
  expect(isTerminalReply("\x1bP>|xterm.js(5.5.0)\x1b\\")).toBe(true);
  for (const k of ["a", "\r", "\x1b", "\x1b[A", "\x1b[5~", "\x03", "\x1b[200~text\x1b[201~", "привіт"])
    expect(isTerminalReply(k), JSON.stringify(k)).toBe(false);
});

it("withCtrl", () => {
  expect(withCtrl("c")).toBe("\x03");
  expect(withCtrl("[")).toBe("\x1b");
  expect(withCtrl("\x1b[A")).toBe("\x1b[A");
  expect(withCtrl("1")).toBe("1");
});

it("folderAbove", () => {
  expect([folderAbove("a/b/c"), folderAbove("a"), folderAbove("")]).toEqual(["a/b", "", ""]);
});

it("the options that became buttons aren't repeated as text", () => {
  const lines = ["1. Yes, an old menu", "│ npm test │", "│ Proceed? │", "│ ❯ 1. Yes │", "│   2. No │"];
  expect(aboveOptions(lines, questionOf(lines))).toEqual(lines.slice(0, 3));
  expect(aboveOptions(lines, null)).toBe(lines);
  const bare = ["", "❯ 1. Yes", "  2. No"];
  expect(aboveOptions(bare, questionOf(bare))).toBe(bare);
});

describe("the terminal on a phone", () => {
  it("counts the columns and rows that fit", () => {
    const drawn = { width: 640, height: 384, cols: 80, rows: 24 };
    expect(cellsIn({ width: 363, height: 500 }, drawn)).toEqual({ cols: 45, rows: 31 });
    expect(cellsIn({ width: 363, height: 500 }, { ...drawn, width: 0, height: 0 })).toBeNull();
    expect(cellsIn({ width: 0, height: 0 }, drawn)).toBeNull();
    // Little is left above the keyboard on a phone held sideways.
    expect(cellsIn({ width: 700, height: 40 }, drawn)).toEqual({ cols: 87, rows: 5 });
  });
  it("makes the letters smaller on a narrow screen only, and never too small", () => {
    expect(phoneFont(344, 15)).toBe(12.25);
    expect(phoneFont(800, 15)).toBe(15);
    expect(phoneFont(200, 15)).toBe(11);
    expect(phoneFont(0, 15)).toBe(15);
  });
});
