import { describe, expect, it, vi } from "vitest";
import { renderMarkdown } from "./markdown";
import { attachToggles, parseMark } from "./reportTree";

describe("expand arrows in the report", () => {
  it("a valid marker is parsed, an invalid one is not", () => {
    expect(parseMark("m:12:1")).toEqual({ kind: "message", id: 12, open: true });
    expect(parseMark("s:7:0")).toEqual({ kind: "step", id: 7, open: false });
    expect(parseMark("x:1:1")).toBeNull();
    expect(parseMark(undefined)).toBeNull();
  });

  it("markers become stateful buttons and a click passes the item", () => {
    const root = document.createElement("div");
    root.innerHTML =
      '<ul><li><span data-wf="m:3:1"></span>Saturday fair<ul><li><span data-wf="s:9:0"></span>flour</li></ul></li></ul>';
    const onToggle = vi.fn();
    attachToggles(root, { expand: "Розгорнути", collapse: "Згорнути" }, onToggle);
    const buttons = root.querySelectorAll("button.rep-toggle");
    expect(buttons).toHaveLength(2);
    expect(root.querySelector("span[data-wf]")).toBeNull();
    expect(buttons[0].getAttribute("aria-expanded")).toBe("true");
    expect(buttons[1].getAttribute("aria-label")).toBe("Розгорнути");
    (buttons[1] as HTMLButtonElement).click();
    expect(onToggle).toHaveBeenCalledWith({ kind: "step", id: 9, open: false });
    attachToggles(root, { expand: "Розгорнути", collapse: "Згорнути" }, onToggle);
    expect(root.querySelectorAll("button.rep-toggle")).toHaveLength(2);
  });

  it("core markers survive into the rendered report (Markdown and HTML sanitizing)", () => {
    const html = renderMarkdown('- <span data-wf="m:3:1"></span>Saturday fair\n  - <span data-wf="s:9:0"></span>flour');
    const root = document.createElement("div");
    root.innerHTML = html;
    expect([...root.querySelectorAll("span[data-wf]")].map((s) => s.getAttribute("data-wf"))).toEqual([
      "m:3:1",
      "s:9:0",
    ]);
    expect(root.textContent).toContain("Saturday fair");
  });
});
