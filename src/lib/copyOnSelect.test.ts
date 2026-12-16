import { afterEach, describe, expect, it, vi } from "vitest";
import { copyText, currentSelection, fieldSelection, installCopyOnSelect, setCopyOnSelect } from "./copyOnSelect";

const select = (id: string) => {
  const r = document.createRange();
  r.selectNodeContents(document.getElementById(id)!);
  document.getSelection()!.removeAllRanges();
  document.getSelection()!.addRange(r);
};

const field = (tagName: string, value: string, a: number, b: number, type = "text") => ({
  tagName,
  type,
  value,
  selectionStart: a,
  selectionEnd: b,
});

describe("copy on select", () => {
  afterEach(() => {
    setCopyOnSelect(true);
    vi.restoreAllMocks();
    document.body.innerHTML = "";
  });

  it("from an input field, exactly the selected part is taken", () => {
    expect(fieldSelection(field("TEXTAREA", "Saturday fair", 0, 8))).toBe("Saturday");
    expect(fieldSelection(field("INPUT", "пошук", 2, 2))).toBe("");
  });

  it("a password is never copied", () => {
    expect(fieldSelection(field("INPUT", "секрет-123", 0, 10, "password"))).toBe("");
  });

  it("selected page text comes from the document", () => {
    document.body.innerHTML = "<p id=r>Baking with poppy</p>";
    const r = document.createRange();
    r.selectNodeContents(document.getElementById("r")!);
    document.getSelection()!.removeAllRanges();
    document.getSelection()!.addRange(r);
    expect(currentSelection(document)).toBe("Baking with poppy");
  });

  it("disabled in settings or an empty selection leaves the clipboard alone", () => {
    const write = vi.fn(() => Promise.resolve());
    Object.assign(navigator, { clipboard: { writeText: write } });
    copyText("   ");
    setCopyOnSelect(false);
    copyText("текст");
    expect(write).not.toHaveBeenCalled();
    setCopyOnSelect(true);
    copyText("текст");
    expect(write).toHaveBeenCalledWith("текст");
  });

  it("the selection is copied after releasing the left button, not the right one", async () => {
    const write = vi.fn(() => Promise.resolve());
    Object.assign(navigator, { clipboard: { writeText: write } });
    document.body.innerHTML = "<p id=r>Bakery</p>";
    const off = installCopyOnSelect(document);
    document.dispatchEvent(new PointerEvent("pointerdown", { button: 0 }));
    select("r");
    document.dispatchEvent(new PointerEvent("pointerup", { button: 2 }));
    await new Promise((x) => setTimeout(x, 5));
    expect(write).not.toHaveBeenCalled();
    document.dispatchEvent(new PointerEvent("pointerup", { button: 0 }));
    await new Promise((x) => setTimeout(x, 5));
    expect(write).toHaveBeenCalledWith("Bakery");
    off();
  });

  // A click without a new selection (e.g. switching channels) must not copy a stale page selection again: it would
  // overwrite what was copied in the agent conversation.
  it("a click without a new selection does not copy a stale selection", async () => {
    const write = vi.fn(() => Promise.resolve());
    Object.assign(navigator, { clipboard: { writeText: write } });
    document.body.innerHTML = "<p id=r>olena@example.test</p><button id=b>Канал</button>";
    select("r");
    const off = installCopyOnSelect(document);
    const b = document.getElementById("b")!;
    b.dispatchEvent(new PointerEvent("pointerdown", { button: 0, bubbles: true }));
    b.dispatchEvent(new PointerEvent("pointerup", { button: 0, bubbles: true }));
    await new Promise((x) => setTimeout(x, 5));
    expect(write).not.toHaveBeenCalled();
    off();
  });

  it("in the terminal, the terminal copies itself, not the page selection", async () => {
    const write = vi.fn(() => Promise.resolve());
    Object.assign(navigator, { clipboard: { writeText: write } });
    document.body.innerHTML = "<p id=r>давнє</p><div class=xterm><div id=t>екран</div></div>";
    const off = installCopyOnSelect(document);
    const t = document.getElementById("t")!;
    t.dispatchEvent(new PointerEvent("pointerdown", { button: 0, bubbles: true }));
    select("r");
    t.dispatchEvent(new PointerEvent("pointerup", { button: 0, bubbles: true }));
    await new Promise((x) => setTimeout(x, 5));
    expect(write).not.toHaveBeenCalled();
    off();
  });

  it("dragging over the same text again copies it again", async () => {
    const write = vi.fn(() => Promise.resolve());
    Object.assign(navigator, { clipboard: { writeText: write } });
    document.body.innerHTML = "<p id=r>Bakery</p>";
    select("r");
    const off = installCopyOnSelect(document);
    document.dispatchEvent(new PointerEvent("pointerdown", { button: 0, clientX: 10, clientY: 10 }));
    document.dispatchEvent(new PointerEvent("pointerup", { button: 0, clientX: 60, clientY: 10 }));
    await new Promise((x) => setTimeout(x, 5));
    expect(write).toHaveBeenCalledWith("Bakery");
    off();
  });
});
