// "?" / F1 help: links must not reload the app, Esc closes the panel, and keys don't reach the page underneath.
import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

const api = { openUrl: vi.fn(async () => {}) };
vi.mock("../api", async (orig) => ({ ...(await orig<typeof import("../api")>()), api }));
const { HelpPanel, helpLink, slug } = await import("./HelpPanel");

describe("links in help", () => {
  it("parsing: another guide with an anchor, a local anchor, an external URL", () => {
    expect(helpLink("sync-server.md#як-розгорнути-сервер")).toEqual({
      guide: "sync-server",
      anchor: "як-розгорнути-сервер",
    });
    expect(helpLink("#як-почати")).toEqual({ anchor: "як-почати" });
    expect(helpLink("https://example.org/x")).toEqual({ url: "https://example.org/x" });
    expect(helpLink("../../README.md")).toEqual({ guide: "README", anchor: undefined });
    expect(slug("Як синхронізуватися без сервера — ПК роздає")).toBe("як-синхронізуватися-без-сервера--пк-роздає");
  });

  it("a link to another guide opens it in the panel, Back returns to the page's guide", () => {
    const { container } = render(<HelpPanel page="settings" onClose={vi.fn()} />);
    const link = [...container.querySelectorAll("a")].find((a) => a.getAttribute("href")?.startsWith("sync-server.md"));
    expect(link).toBeTruthy();
    expect(fireEvent.click(link!)).toBe(false); // browser navigation is cancelled, so the app does not reload
    expect(container.querySelector(".md h1")?.textContent).toMatch(/Сервер синхронізації/);
    fireEvent.click(screen.getByRole("button", { name: "Назад" }));
    expect(container.querySelector(".md h1")?.textContent).not.toMatch(/Сервер синхронізації/);
  });
});

describe("keys while help is open", () => {
  it("Esc closes help and does not reach the page", () => {
    const onClose = vi.fn();
    const page = vi.fn();
    window.addEventListener("keydown", page);
    render(<HelpPanel page="chat" onClose={onClose} />);
    fireEvent.keyDown(document.body, { key: "Escape" });
    expect(onClose).toHaveBeenCalled();
    expect(page).not.toHaveBeenCalled();
    window.removeEventListener("keydown", page);
  });

  it("page hotkeys do not fire, but typing into a clicked field does", () => {
    const page = vi.fn();
    window.addEventListener("keydown", page);
    render(<HelpPanel page="chat" onClose={vi.fn()} />);
    fireEvent.keyDown(document.body, { key: "p", ctrlKey: true });
    expect(page).not.toHaveBeenCalled();
    const input = document.createElement("textarea");
    document.body.appendChild(input);
    fireEvent.keyDown(input, { key: "a" });
    expect(page).toHaveBeenCalledTimes(1);
    input.remove();
    window.removeEventListener("keydown", page);
  });

  it("a dialog over help owns Esc", () => {
    const onClose = vi.fn();
    const back = document.createElement("div");
    back.className = "backdrop";
    document.body.appendChild(back);
    render(<HelpPanel page="chat" onClose={onClose} />);
    fireEvent.keyDown(document.body, { key: "Escape" });
    expect(onClose).not.toHaveBeenCalled();
    back.remove();
  });
});

describe("focus after help", () => {
  it("on close, focus returns to where it was", () => {
    const btn = document.createElement("button");
    document.body.appendChild(btn);
    btn.focus();
    const { unmount } = render(<HelpPanel page="chat" onClose={vi.fn()} />);
    expect(document.activeElement).not.toBe(btn);
    unmount();
    expect(document.activeElement).toBe(btn);
    btn.remove();
  });
});
