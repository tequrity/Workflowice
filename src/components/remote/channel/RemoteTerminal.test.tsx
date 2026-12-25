// The terminal of another computer: what is sent there, what is acknowledged, and what is never let through.
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { Terminal } from "@xterm/xterm";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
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
