import { act, render, renderHook, screen } from "@testing-library/react";
import { vi } from "vitest";

// The system language decides what is shown before the core answers.
vi.hoisted(() => Object.defineProperty(window.navigator, "languages", { value: ["uk-UA"], configurable: true }));
import { App, externalHref, linkAction, pageViews, usePrefetchPages } from "./App";

describe("App outside Tauri", () => {
  it("shows loading instead of crashing without the core", () => {
    render(<App />);
    expect(screen.getByText("Завантаження…")).toBeInTheDocument();
  });
});

describe("externalHref: links open in the browser", () => {
  const link = (href: string) => {
    const a = document.createElement("a");
    a.href = href;
    a.setAttribute("href", href);
    const b = document.createElement("b");
    a.appendChild(b);
    return b;
  };
  it("http links (including a click on a nested element)", () =>
    expect(externalHref(link("https://example.org"))).toBe("https://example.org"));
  it("internal URLs are not intercepted", () => expect(externalHref(link("#/x"))).toBeNull());
  it("click not on a link", () => expect(externalHref(document.createElement("div"))).toBeNull());
});

describe("linkAction: where a click leads", () => {
  it("external URLs go to the browser", () => {
    expect(linkAction("https://example.org/a")).toEqual({ kind: "external", href: "https://example.org/a" });
    expect(linkAction("mailto:a@example.org").kind).toBe("external");
  });
  it("attachments open as files and on Windows/Android (http://wffile.localhost) do not go to the browser", () => {
    expect(linkAction("wffile://localhost/abc")).toEqual({ kind: "file", id: "abc" });
    expect(linkAction("http://wffile.localhost/abc")).toEqual({ kind: "file", id: "abc" });
  });
  it("relative URLs do not navigate the window, while # links are kept", () => {
    expect(linkAction("notes/a.md").kind).toBe("block");
    expect(linkAction("/x").kind).toBe("block");
    // It would load the app anew and lose what is typed.
    expect(linkAction("").kind).toBe("block");
    expect(linkAction(" ").kind).toBe("block");
    expect(linkAction("#розділ").kind).toBe("keep");
  });
});

describe("section preloading", () => {
  it("section code is preloaded one by one during idle time, but not before it is allowed", async () => {
    vi.useFakeTimers();
    const calls: string[] = [];
    const load = {
      a: async () => {
        calls.push("a");
      },
      b: async () => {
        calls.push("b");
      },
    };
    const { rerender, unmount } = renderHook(({ on }) => usePrefetchPages(on, load), { initialProps: { on: false } });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(10_000);
    });
    expect(calls).toEqual([]);
    rerender({ on: true });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(100);
    });
    expect(calls).toEqual([]); // the first frame goes first
    await act(async () => {
      await vi.advanceTimersByTimeAsync(10_000);
    });
    expect(calls).toEqual(["a", "b"]);
    unmount();
    vi.useRealTimers();
  });
});

describe("section views", () => {
  const Page = () => <p>page</p>;
  it("a section whose code is loaded is rendered at once, without a placeholder", async () => {
    const v = pageViews({ a: async () => ({ default: Page }) });
    await v.loaders.a();
    expect(v.view("a")).toBe(Page);
  });
  it("a section opened before its code arrived keeps the same component afterwards", async () => {
    const v = pageViews({ a: async () => ({ default: Page }) });
    const first = v.view("a");
    expect(first).not.toBe(Page);
    await v.loaders.a();
    expect(v.view("a")).toBe(first);
  });
});
