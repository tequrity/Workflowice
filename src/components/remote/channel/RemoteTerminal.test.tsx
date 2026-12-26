// The terminal of another computer: what is sent there, what is acknowledged, and what is never let through.
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { Terminal } from "@xterm/xterm";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { uk } from "../../../i18n/uk";
import { phoneFont } from "../../../lib/remoteFlow";
import { DEFAULT_APPEARANCE } from "../../../theme/tokens";
import { channel, station } from "../fixtures";

type Sink = { onmessage: (m: number[]) => void };
let sink: Sink;
const remote = {
  attach: vi.fn(async (_pc: string, _uid: string, _size: unknown, s: Sink) => {
    sink = s;
    return 5;
  }),
  input: vi.fn<(...a: unknown[]) => Promise<unknown>>(async () => {}),
  drawn: vi.fn<(...a: unknown[]) => Promise<unknown>>(async () => {}),
  detach: vi.fn<(...a: unknown[]) => Promise<unknown>>(async () => {}),
  resize: vi.fn<(...a: unknown[]) => Promise<unknown>>(async () => {}),
};
vi.mock("@tauri-apps/api/core", () => ({
  isTauri: () => true,
  invoke: vi.fn(),
  Channel: class {
    onmessage = () => {};
  },
}));
vi.mock("../../../api/remote", async (orig) => ({ ...(await orig<object>()), remote }));
const noteFault = vi.fn();
vi.mock("../../../lib/remoteStore", async (orig) => ({ ...(await orig<object>()), noteFault }));
const app = { appearance: DEFAULT_APPEARANCE, dark: true, fail: vi.fn() };
vi.mock("../../../state/app", () => ({ useApp: () => app }));
const { REMOTE_TERM } = await import("../../../api/remote");
const { RemoteTerminal } = await import("./RemoteTerminal");

const text = (s: string) => [...new TextEncoder().encode(s)];
const typed = () => remote.input.mock.calls.map((c) => c.slice(0, 3));
let terminals: Terminal[] = [];

beforeEach(() => {
  vi.clearAllMocks();
  terminals = [];
  const open = Terminal.prototype.open;
  vi.spyOn(Terminal.prototype, "open").mockImplementation(function (this: Terminal, el) {
    terminals.push(this);
    open.call(this, el);
  });
  const Observer = class {
    observe() {}
    disconnect() {}
  };
  vi.stubGlobal("ResizeObserver", Observer);
  vi.stubGlobal("matchMedia", () => ({ matches: false, addListener() {}, addEventListener() {}, removeListener() {} }));
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

async function show(level: "view" | "control" = "control") {
  const view = render(<RemoteTerminal station={station("a", { level })} channel={channel("shop")} phone />);
  await act(async () => {});
  await act(async () => sink.onmessage([REMOTE_TERM.output, ...text("$ ")]));
  return view;
}

it("tells the computer how much is drawn, or it would stop sending", async () => {
  await show();
  await waitFor(() => expect(remote.drawn).toHaveBeenCalledWith(5, 3));
});

/** Room for 50×30 at the size the terminal has now. */
function room(cols: number, rows: number) {
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(cols * 10 + 16);
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(rows * 10 + 16);
  vi.spyOn(HTMLElement.prototype, "offsetWidth", "get").mockImplementation(() => (terminals[0]?.cols ?? 80) * 10);
  vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockImplementation(() => (terminals[0]?.rows ?? 24) * 10);
}
const size = (c: number, r: number) => [REMOTE_TERM.size, c & 255, c >> 8, r & 255, r >> 8];

describe("the size", () => {
  let resized: () => void;
  beforeEach(() => {
    vi.stubGlobal(
      "ResizeObserver",
      class {
        constructor(f: () => void) {
          resized = f;
        }
        observe() {}
        disconnect() {}
      },
    );
    room(50, 30);
  });
  const settle = () => act(() => new Promise<void>((r) => setTimeout(r, 200)));

  it("is asked for once, however late the answer comes", async () => {
    await show();
    resized();
    await settle();
    resized();
    await settle();
    expect(remote.resize.mock.calls).toEqual([[5, 50, 30]]);
  });

  it("taken by somebody else is taken back by a touch, not because the room has changed", async () => {
    await show();
    await act(async () => sink.onmessage(size(50, 30)));
    await act(async () => sink.onmessage(size(120, 32)));
    resized();
    await settle();
    expect(remote.resize).toHaveBeenCalledTimes(1);
    fireEvent.pointerDown(screen.getByTestId("remote-terminal"));
    expect(remote.resize).toHaveBeenCalledTimes(2);
  });
});

it("sends a key of the row to the open terminal, as pressed by the person", async () => {
  await show();
  fireEvent.click(screen.getByRole("button", { name: "Esc" }));
  await waitFor(() => expect(typed()).toEqual([[5, "\x1b", true]]));
});

it("Ctrl holds for one key", async () => {
  await show();
  fireEvent.click(screen.getByRole("button", { name: "Ctrl" }));
  act(() => terminals[0].input("c"));
  act(() => terminals[0].input("c"));
  await waitFor(() =>
    expect(
      typed()
        .map((c) => c[1])
        .join(""),
    ).toBe("\x03c"),
  );
});

it("doesn't send the terminal's own answers to the program", async () => {
  await show();
  await act(async () => sink.onmessage([REMOTE_TERM.output, ...text("\x1b[c\x1b[6n")]));
  await waitFor(() => expect(remote.drawn).toHaveBeenCalledTimes(2));
  expect(remote.input).not.toHaveBeenCalled();
});

it("sends nothing from a device that may only watch", async () => {
  await show("view");
  act(() => terminals[0].input("rm"));
  await act(async () => {});
  expect(remote.input).not.toHaveBeenCalled();
  expect(screen.queryByRole("button", { name: "Ctrl+C" })).toBeNull();
});

it("doesn't let a program there write to the clipboard here", async () => {
  const writeText = vi.fn(async () => {});
  vi.stubGlobal("navigator", Object.assign(Object.create(navigator), { clipboard: { writeText } }));
  await show();
  await act(async () => sink.onmessage([REMOTE_TERM.output, ...text("\x1b]52;c;ZXZpbA==\x07")]));
  await waitFor(() => expect(remote.drawn).toHaveBeenCalledTimes(2));
  expect(writeText).not.toHaveBeenCalled();
});

it("asks for the person's presence when the computer does", async () => {
  await show();
  await act(async () => sink.onmessage([REMOTE_TERM.confirm]));
  expect(noteFault).toHaveBeenCalledWith("a", { code: "remote_confirm" });
  expect(screen.getByRole("button", { name: "Esc" })).toHaveProperty("disabled", true);
});

it("lets the computer know when it is closed", async () => {
  const { unmount } = await show();
  unmount();
  await waitFor(() => expect(remote.detach).toHaveBeenCalledWith(5));
});

describe("the size on a phone", () => {
  const measure = (over: Record<string, (el: HTMLElement) => number>) => {
    for (const [k, f] of Object.entries(over))
      vi.spyOn(HTMLElement.prototype, k as "offsetWidth", "get").mockImplementation(function (this: HTMLElement) {
        return f(this);
      });
  };
  /** Letters of 8×16 on a phone where 45×30 of them fit. */
  const phone = () => {
    vi.spyOn(Element.prototype, "clientWidth", "get").mockReturnValue(45 * 8 + 16);
    vi.spyOn(Element.prototype, "clientHeight", "get").mockReturnValue(30 * 16 + 16);
    measure({ offsetWidth: () => terminals[0].cols * 8, offsetHeight: () => terminals[0].rows * 16 });
  };

  it("is that of the phone, so lines wrap instead of running off the screen", async () => {
    phone();
    const fonts: unknown[] = [];
    remote.resize.mockImplementation(async () => void fonts.push(terminals[0].options.fontSize));
    await show();
    // Already asked with the font for this width, so the first size is the final one.
    await waitFor(() => expect(fonts[0]).toBe(phoneFont(45 * 8, DEFAULT_APPEARANCE.fontSize - 1)));
    expect(fonts[0]).not.toBe(DEFAULT_APPEARANCE.fontSize - 1);
    await waitFor(() => expect(remote.resize).toHaveBeenCalledWith(5, 45, 30));
    await act(async () => sink.onmessage([REMOTE_TERM.size, 45, 0, 30, 0]));
    expect(screen.getByRole("status").textContent).toBe("45×30");
    expect(screen.queryByRole("button", { name: uk["remote.termWhole"] })).toBeNull();
  });

  it("taken by the computer, comes back with a touch", async () => {
    phone();
    const { container } = await show();
    await act(async () => sink.onmessage([REMOTE_TERM.size, 120, 0, 40, 0]));
    expect(screen.getByRole("status").textContent).toContain("120×40");
    remote.resize.mockClear();
    fireEvent.pointerDown(container.querySelector(".remote-term-scroll")!);
    expect(remote.resize).toHaveBeenCalledExactlyOnceWith(5, 45, 30);
  });

  it("isn't asked for by a device that may only watch", async () => {
    phone();
    const { container } = await show("view");
    fireEvent.pointerDown(container.querySelector(".remote-term-scroll")!);
    expect(remote.resize).not.toHaveBeenCalled();
  });
});
