import { applyFormat, formatForKey, prefixLines, wrap } from "./textFormat";

describe("wrap — wrapping the selection", () => {
  it("wraps the selected word", () =>
    expect(wrap("так важливо", 4, 11, "**")).toEqual({ value: "так **важливо**", start: 6, end: 13 }));
  it("without a selection puts the cursor between the markers", () =>
    expect(wrap("ab", 1, 1, "_")).toEqual({ value: "a__b", start: 2, end: 2 }));
  it("applying again removes the wrapping", () => {
    const once = wrap("слово", 0, 5, "**");
    expect(wrap(once.value, once.start, once.end, "**")).toEqual({ value: "слово", start: 0, end: 5 });
  });
  it("removes the wrapping if the markers are inside the selection", () =>
    expect(wrap("**x**", 0, 5, "**").value).toBe("x"));
});

describe("prefixLines — lists and quotes", () => {
  it("adds a marker to each selected line", () => expect(prefixLines("а\nб", 0, 3, "- ").value).toBe("- а\n- б"));
  it("numbers the lines", () => expect(prefixLines("а\nб", 0, 3, "1. ").value).toBe("1. а\n2. б"));
  it("removes the marker if every line already has it", () =>
    expect(prefixLines("> а\n> б", 0, 7, "> ").value).toBe("а\nб"));
  it("cursor mid-line — the whole line changes", () =>
    expect(prefixLines("перший\nдругий", 9, 9, "- ").value).toBe("перший\n- другий"));
});

describe("applyFormat and keys", () => {
  it("multi-line code becomes a code block", () =>
    expect(applyFormat("a\nb", 0, 3, "code").value).toBe("```\na\nb\n```"));
  it("underline is a <u> tag", () => expect(applyFormat("x", 0, 1, "underline").value).toBe("<u>x</u>"));
  const k = (
    key: string,
    o: Partial<{ ctrlKey: boolean; shiftKey: boolean; metaKey: boolean; altKey: boolean }> = {},
  ) => formatForKey({ key, ctrlKey: true, shiftKey: false, metaKey: false, ...o });
  it("Ctrl+B is bold, also in the Ukrainian layout", () => {
    expect(k("b")).toBe("bold");
    expect(k("и")).toBe("bold");
  });
  it("Ctrl+Shift+X is strikethrough", () => expect(k("X", { shiftKey: true })).toBe("strike"));
  it("nothing without Ctrl", () =>
    expect(formatForKey({ key: "b", ctrlKey: false, shiftKey: false, metaKey: false })).toBeNull());
});
