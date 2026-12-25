import { act, fireEvent, render, waitFor } from "@testing-library/react";
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { FlowChannel } from "../api";
import { DEFAULT_APPEARANCE } from "../theme/tokens";

type Ch = { onmessage: (m: number[]) => void };
const api = vi.hoisted(() => ({
  flowAttach: vi.fn(),
  flowDetach: vi.fn(async () => {}),
  flowResize: vi.fn(async () => {}),
  flowInput: vi.fn(async () => {}),
  flowPrimary: vi.fn(async () => {}),
}));
vi.mock("@tauri-apps/api/core", () => ({
  Channel: class {
    onmessage = () => {};
  },
}));
vi.mock("../api", () => ({ api }));
const app = { appearance: DEFAULT_APPEARANCE, dark: true, fail: vi.fn() };
vi.mock("../state/app", () => ({ useApp: () => app }));
// The card fits 100×30.
vi.mock("@xterm/addon-fit", () => ({
  FitAddon: class {
    t: { resize(c: number, r: number): void } | null = null;
    activate(t: never) {
      this.t = t;
    }
    dispose() {}
    fit() {
      this.t?.resize(100, 30);
    }
    proposeDimensions() {
      return { cols: 100, rows: 30 };
    }
  },
}));

import { FlowTerminal, channelText, guessSize } from "./FlowTerminal";

const first = (cols: number, rows: number, text: string) => {
  const head = new Uint8Array(21);
  const v = new DataView(head.buffer);
  v.setUint16(17, cols, true);
  v.setUint16(19, rows, true);
  return [...head, ...new TextEncoder().encode(text)];
};
const channel = (id: number) => ({ id, agent: "custom", command: "", running: true, exit: null }) as FlowChannel;

describe("drawing the saved screen", () => {
  beforeAll(() => {
    vi.stubGlobal(
      "ResizeObserver",
      class {
        observe() {}
        disconnect() {}
      },
    );
    vi.stubGlobal("matchMedia", () => ({
      matches: false,
      addListener() {},
      removeListener() {},
      addEventListener() {},
      removeEventListener() {},
    }));
  });
  afterAll(() => vi.unstubAllGlobals());
  beforeEach(() => vi.clearAllMocks());

  it("output printed for a narrower terminal keeps its lines, and only then the card is fitted", async () => {
    let ch: Ch | null = null;
    api.flowAttach.mockImplementation(async (_id: number, _m: unknown, c: Ch) => {
      ch = c;
      return 1;
    });
    const { unmount } = render(<FlowTerminal channel={channel(1)} session={0} />);
    await waitFor(() => expect(ch).not.toBeNull());
    // At 40 columns "B" wraps to the second row and "Y" replaces it there; drawn at 100 columns both would be left.
    act(() => ch!.onmessage(first(40, 10, "A".repeat(40) + "B\x1b[2;1HY")));
    await waitFor(() => expect(api.flowResize).toHaveBeenCalledWith(1, 100, 30));
    for (const call of api.flowResize.mock.calls) expect(call).toEqual([1, 100, 30]);
    expect(channelText(1).replace(/\s+/g, "")).toBe(`${"A".repeat(40)}Y`);
    unmount();
  });

  it("follows the size a phone has set, and takes its own back when the person returns", async () => {
    let ch: Ch | null = null;
    api.flowAttach.mockImplementation(async (_id: number, _m: unknown, c: Ch) => {
      ch = c;
      return 1;
    });
    const { container, unmount } = render(<FlowTerminal channel={channel(7)} session={0} />);
    await waitFor(() => expect(ch).not.toBeNull());
    act(() => ch!.onmessage(first(100, 30, "$ ")));
    await waitFor(() => expect(api.flowResize).toHaveBeenCalled());
    api.flowResize.mockClear();
    const sized = first(44, 20, "");
    sized[0] = 2;
    act(() => {
      ch!.onmessage([]);
      ch!.onmessage(sized);
      ch!.onmessage([...new TextEncoder().encode("\r\n" + "A".repeat(44) + "B")]);
    });
    await waitFor(() => expect(channelText(7)).toContain("B"));
    expect(channelText(7)).toContain("$");
    expect(guessSize(null).cols).toBe(100);
    expect(api.flowResize).not.toHaveBeenCalled();
    fireEvent.pointerDown(container.querySelector(".flow-term-box")!);
    expect(api.flowResize).toHaveBeenCalledExactlyOnceWith(7, 100, 30);
    fireEvent.pointerDown(container.querySelector(".flow-term-box")!);
    expect(api.flowResize).toHaveBeenCalledOnce();
    unmount();
  });

  it("after falling behind, the screen is drawn anew instead of being added to the old one", async () => {
    let ch: Ch | null = null;
    api.flowAttach.mockImplementation(async (_id: number, _m: unknown, c: Ch) => {
      ch = c;
      return 1;
    });
    const { unmount } = render(<FlowTerminal channel={channel(4)} session={0} />);
    await waitFor(() => expect(ch).not.toBeNull());
    act(() => ch!.onmessage(first(100, 30, "OLD")));
    await waitFor(() => expect(channelText(4)).toContain("OLD"));
    act(() => ch!.onmessage([]));
    // The saved screen carries the program's old questions to the terminal; the answers must not be typed into it.
    act(() => ch!.onmessage(first(100, 30, "NEW\x1b[c")));
    await waitFor(() => expect(channelText(4)).toContain("NEW"));
    expect(channelText(4)).not.toContain("OLD");
    expect(api.flowInput).not.toHaveBeenCalled();
    act(() => ch!.onmessage([...new TextEncoder().encode("\x1b[c")]));
    await waitFor(() => expect(api.flowInput).toHaveBeenCalled());
    unmount();
  });

  it("a new font size reaches the program, but not while the saved screen is being drawn", async () => {
    let ch: Ch | null = null;
    api.flowAttach.mockImplementation(async (_id: number, _m: unknown, c: Ch) => {
      ch = c;
      return 1;
    });
    const view = (n: number) => {
      app.appearance = { ...DEFAULT_APPEARANCE, fontSize: n };
      return <FlowTerminal channel={channel(3)} session={0} />;
    };
    const frame = () => act(() => new Promise<void>((r) => requestAnimationFrame(() => r())));
    const { rerender, unmount } = render(view(15));
    await waitFor(() => expect(ch).not.toBeNull());
    await frame();
    api.flowResize.mockClear();
    act(() => ch!.onmessage(first(40, 10, "text")));
    rerender(view(16));
    await waitFor(() => expect(api.flowResize).toHaveBeenCalledWith(3, 100, 30));
    await frame();
    api.flowResize.mockClear();
    rerender(view(18));
    await waitFor(() => expect(api.flowResize).toHaveBeenCalledWith(3, 100, 30));
    app.appearance = DEFAULT_APPEARANCE;
    unmount();
  });

  it("a process is started at the exact size of the terminal already on the page", () => {
    api.flowAttach.mockResolvedValue(1);
    const { unmount } = render(<FlowTerminal channel={channel(2)} session={0} />);
    expect(guessSize(null)).toEqual({ cols: 100, rows: 30 });
    unmount();
  });
});
