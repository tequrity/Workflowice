// Quill-pen caret of the Flow terminal (Grimoire theme).
import { afterEach, describe, expect, it, vi } from "vitest";
import { attachQuill, quillPlace } from "./quillCaret";

const base = {
  cursorX: 4,
  cursorY: 2,
  cols: 80,
  rows: 24,
  width: 800,
  height: 480,
  viewportY: 100,
  baseY: 100,
  visible: true,
};

describe("where the quill is placed", () => {
  it("in the cursor cell", () => {
    expect(quillPlace(base)).toEqual({ x: 40, y: 40, w: 10, h: 20 });
  });

  it("cursor past the right edge (full line) goes to the last cell", () => {
    expect(quillPlace({ ...base, cursorX: 80 })?.x).toBe(790);
  });

  it.each([
    ["the program hid the cursor", { visible: false }],
    ["scrolling through history", { viewportY: 40 }],
    ["the terminal has no size yet", { width: 0 }],
    ["cursor off screen", { cursorY: 24 }],
  ])("%s — no quill", (_n, patch) => {
    expect(quillPlace({ ...base, ...patch })).toBeNull();
  });
});

describe("attaching to the terminal", () => {
  afterEach(() => {
    delete document.documentElement.dataset.style;
    vi.restoreAllMocks();
  });

  /** Minimal terminal: CSI handlers, events, buffer. */
  function fakeTerm() {
    const csi: ((p: number[]) => boolean)[] = [];
    const listeners: (() => void)[] = [];
    const sub = (f: () => void) => {
      listeners.push(f);
      return { dispose: vi.fn() };
    };
    const t = {
      cols: 80,
      rows: 24,
      buffer: { active: { cursorX: 3, cursorY: 1, viewportY: 0, baseY: 0 } },
      parser: {
        registerCsiHandler: (_id: unknown, f: (p: number[]) => boolean) => {
          csi.push(f);
          return { dispose: vi.fn() };
        },
      },
      onCursorMove: sub,
      onScroll: sub,
      onResize: sub,
      onWriteParsed: sub,
    };
    return { t, csi, fire: () => listeners.forEach((f) => f()) };
  }

  it("in Grimoire the quill sits at the cursor; DECTCEM hide hides it; detaching removes it", () => {
    document.documentElement.dataset.style = "grimoire";
    const frames: FrameRequestCallback[] = [];
    const flush = () => {
      while (frames.length) frames.shift()!(0);
    };
    vi.spyOn(window, "requestAnimationFrame").mockImplementation((f) => {
      frames.push(f);
      return frames.length;
    });
    const host = document.createElement("div");
    const screenEl = document.createElement("div");
    screenEl.className = "xterm-screen";
    Object.defineProperty(screenEl, "clientWidth", { value: 800 });
    Object.defineProperty(screenEl, "clientHeight", { value: 480 });
    host.appendChild(screenEl);
    document.body.appendChild(host);
    const { t, csi, fire } = fakeTerm();
    const detach = attachQuill(t as never, host);
    const quill = host.querySelector<HTMLElement>(".term-quill")!;
    flush();
    expect(quill.getAttribute("aria-hidden")).toBe("true");
    expect(quill.dataset.on).toBe("1");
    expect(quill.style.transform).toBe("translate3d(30px, 16px, 0px)");
    // The CSI handler does not consume the sequence from xterm.
    expect(csi[1]([25])).toBe(false);
    flush();
    expect(quill.dataset.on).toBe("0");
    expect(csi[0]([25])).toBe(false);
    t.buffer.active.cursorX = 5;
    fire();
    // Several events per frame result in one frame.
    expect(frames.length).toBe(1);
    flush();
    expect(quill.dataset.on).toBe("1");
    expect(quill.style.transform).toBe("translate3d(50px, 16px, 0px)");
    detach();
    expect(host.querySelector(".term-quill")).toBeNull();
    host.remove();
  });

  it("no quill in other styles", () => {
    document.documentElement.dataset.style = "cathedral";
    vi.spyOn(window, "requestAnimationFrame").mockImplementation((f) => {
      f(0);
      return 1;
    });
    const host = document.createElement("div");
    host.appendChild(Object.assign(document.createElement("div"), { className: "xterm-screen" }));
    attachQuill(fakeTerm().t as never, host);
    expect(host.querySelector<HTMLElement>(".term-quill")!.dataset.on).toBe("0");
  });
});
