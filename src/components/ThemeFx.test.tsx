import { announceDone } from "../api/done";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { DEFAULT_APPEARANCE, type Appearance } from "../theme/tokens";

let appearance: Appearance = DEFAULT_APPEARANCE;
let settings: Record<string, unknown> = { lang: "uk" };
const playSound = vi.hoisted(() => vi.fn(async () => {}));
vi.mock("../lib/sounds", () => ({ playSound }));
vi.mock("../state/app", () => ({ useApp: () => ({ appearance, settings }) }));
const {
  ThemeFx,
  matrixColumns,
  cathedralEmbers,
  grimoireMotes,
  CANDLE_R,
  citadelSnow,
  citadelSparks,
  FROST_IDLE_MS,
  hunterEmbers,
  TRIUMPH_MS,
  winterSnow,
} = await import("./ThemeFx");

describe("theme background effects", () => {
  it("Cyber draws decoration hidden from screen readers", () => {
    appearance = { ...DEFAULT_APPEARANCE, style: "cyber" };
    render(<ThemeFx />);
    expect(screen.getByTestId("theme-fx").getAttribute("aria-hidden")).toBe("true");
  });

  it.each(["cyber", "diesel", "matrix", "glass", "cathedral"] as const)(
    "theme %s draws its own effects layer",
    (style) => {
      appearance = { ...DEFAULT_APPEARANCE, style };
      render(<ThemeFx />);
      expect(screen.getAllByTestId("theme-fx").at(-1)?.dataset.theme).toBe(style);
    },
  );

  it("Cathedral: gears below the content, above it — rays, embers, fog and vignette, hidden from screen readers", () => {
    appearance = { ...DEFAULT_APPEARANCE, style: "cathedral" };
    const { container } = render(<ThemeFx />);
    expect(container.querySelectorAll(".theme-fx:not(.theme-fx-over) .ct-gear").length).toBeGreaterThan(0);
    const over = screen.getByTestId("theme-fx-over");
    expect(over.getAttribute("aria-hidden")).toBe("true");
    expect(over.querySelectorAll(".ct-rays i").length).toBe(3);
    expect(over.querySelectorAll(".ct-embers i").length).toBe(14);
    expect(over.querySelector(".ct-mist")).not.toBeNull();
    expect(over.querySelector(".ct-vign")).not.toBeNull();
  });

  it("Cathedral: Particles and Fog are toggled separately", () => {
    appearance = { ...DEFAULT_APPEARANCE, style: "cathedral", particles: false, fog: false };
    render(<ThemeFx />);
    expect(screen.queryByTestId("ct-embers")).toBeNull();
    expect(screen.queryByTestId("ct-mist")).toBeNull();
    expect(screen.getByTestId("theme-fx-over").querySelector(".ct-rays")).not.toBeNull();
  });

  it("Cathedral with Reduce motion — no layer at all", () => {
    appearance = { ...DEFAULT_APPEARANCE, style: "cathedral", reduceMotion: true };
    render(<ThemeFx />);
    expect(screen.queryByTestId("theme-fx")).toBeNull();
    expect(screen.queryByTestId("theme-fx-over")).toBeNull();
  });

  it("other styles have no layer above the content", () => {
    appearance = { ...DEFAULT_APPEARANCE, style: "diesel" };
    render(<ThemeFx />);
    expect(screen.queryByTestId("theme-fx-over")).toBeNull();
  });

  it("embers are identical between redraws", () => {
    expect(cathedralEmbers(6)).toEqual(cathedralEmbers(6));
    for (const e of cathedralEmbers(14)) expect(parseFloat(e.left)).toBeLessThan(100);
  });

  it("Matrix rain is identical between redraws", () => {
    expect(matrixColumns(5)).toEqual(matrixColumns(5));
    expect(new Set(matrixColumns(28).map((c) => c.left)).size).toBe(28);
  });

  it.each([
    ["plain style", { style: "a" as const }],
    ["Reduce motion", { style: "cyber" as const, reduceMotion: true }],
    ["effect strength 0", { style: "cyber" as const, effects: 0 }],
  ])("%s — no effects", (_n, patch) => {
    appearance = { ...DEFAULT_APPEARANCE, ...patch };
    render(<ThemeFx />);
    expect(screen.queryByTestId("theme-fx")).toBeNull();
  });

  it("an unfocused window is flagged so animations stop", () => {
    appearance = { ...DEFAULT_APPEARANCE, style: "cyber" };
    render(<ThemeFx />);
    const focus = vi.spyOn(document, "hasFocus").mockReturnValue(false);
    window.dispatchEvent(new Event("blur"));
    expect(document.documentElement.dataset.active).toBe("0");
    focus.mockReturnValue(true);
    window.dispatchEvent(new Event("focus"));
    expect(document.documentElement.dataset.active).toBe("1");
    focus.mockRestore();
  });

  it("glass light follows the mouse only on its own layer, without variables on <html>", async () => {
    appearance = { ...DEFAULT_APPEARANCE, style: "glass" };
    render(<ThemeFx />);
    const raf = vi.spyOn(window, "requestAnimationFrame").mockImplementation((f) => {
      f(0);
      return 1;
    });
    window.dispatchEvent(new PointerEvent("pointermove", { clientX: 120, clientY: 80 }));
    expect(document.querySelector<HTMLElement>(".lg-glow")?.style.transform).toBe("translate(120px, 80px)");
    expect(document.documentElement.style.getPropertyValue("--mx")).toBe("");
    raf.mockRestore();
  });

  describe("Grimoire", () => {
    /** Frame queue: the test "advances" frames itself and sees whether the effect requests the next one. */
    const frames: FrameRequestCallback[] = [];
    const runFrames = (n: number) => {
      for (let i = 0; i < n && frames.length; i++) frames.shift()!(0);
    };
    let raf: ReturnType<typeof vi.spyOn>;
    beforeEach(() => {
      frames.length = 0;
      raf = vi.spyOn(window, "requestAnimationFrame").mockImplementation((f) => {
        frames.push(f);
        return frames.length;
      });
      delete document.documentElement.dataset.active;
    });
    afterEach(() => {
      raf.mockRestore();
      document.getElementById("gr-art")?.remove();
    });

    it("below the content — a vignette; above it — candlelight with filigree and dust motes, hidden from screen readers", () => {
      appearance = { ...DEFAULT_APPEARANCE, style: "grimoire" };
      const { container } = render(<ThemeFx />);
      expect(container.querySelector(".theme-fx:not(.theme-fx-over) .gr-vign")).not.toBeNull();
      const over = screen.getByTestId("theme-fx-over");
      expect(over.getAttribute("aria-hidden")).toBe("true");
      expect(over.querySelector(".gr-cdl .gr-cdl-i .gr-tex")).not.toBeNull();
      expect(over.querySelectorAll(".gr-motes i").length).toBe(28);
      expect(over.querySelectorAll(".gr-glow i").length).toBe(2);
    });

    it("Candle follows the cursor and Dust motes are toggled separately", () => {
      appearance = { ...DEFAULT_APPEARANCE, style: "grimoire", particles: false };
      const { unmount } = render(<ThemeFx />);
      expect(screen.getByTestId("gr-candle")).toBeTruthy();
      expect(screen.queryByTestId("gr-motes")).toBeNull();
      unmount();
      appearance = { ...DEFAULT_APPEARANCE, style: "grimoire", candle: false };
      render(<ThemeFx />);
      expect(screen.queryByTestId("gr-candle")).toBeNull();
    });

    it("with Reduce motion — no layer, but the style's drawings (corners, seal) stay in place", () => {
      appearance = { ...DEFAULT_APPEARANCE, style: "grimoire", reduceMotion: true };
      render(<ThemeFx />);
      expect(screen.queryByTestId("theme-fx")).toBeNull();
      expect(document.getElementById("gr-art")?.textContent).toContain("--gr-wax:");
    });

    it("drawings are rewritten on theme change (corner silver) and are not duplicated", async () => {
      appearance = { ...DEFAULT_APPEARANCE, style: "grimoire" };
      document.documentElement.dataset.mode = "dark";
      render(<ThemeFx />);
      const dark = document.getElementById("gr-art")!.textContent;
      document.documentElement.dataset.mode = "light";
      await new Promise((r) => setTimeout(r, 0));
      expect(document.getElementById("gr-art")!.textContent).not.toBe(dark);
      expect(document.querySelectorAll("#gr-art").length).toBe(1);
      delete document.documentElement.dataset.mode;
    });

    it("light follows the cursor with inertia via layer transforms only, the pattern stays still, and frames stop once the light arrives", () => {
      appearance = { ...DEFAULT_APPEARANCE, style: "grimoire" };
      render(<ThemeFx />);
      runFrames(1);
      window.dispatchEvent(new PointerEvent("pointermove", { clientX: 600, clientY: 400 }));
      window.dispatchEvent(new PointerEvent("pointermove", { clientX: 610, clientY: 410 }));
      // Several events per frame — one frame request.
      expect(frames.length).toBe(1);
      runFrames(1);
      const cdl = document.querySelector<HTMLElement>(".gr-cdl")!;
      const xy = (el: HTMLElement) =>
        (/translate3d\(([-\d.]+)px, ([-\d.]+)px/.exec(el.style.transform) ?? []).slice(1).map(Number);
      const [x1, y1] = xy(cdl);
      // Inertia: after the first frame the light has covered only part of the way (from the window centre to the cursor).
      expect(Math.abs(x1 - (610 - CANDLE_R))).toBeGreaterThan(5);
      runFrames(200);
      expect(frames.length).toBe(0);
      const [x, y] = xy(cdl);
      expect(Math.abs(x - (610 - CANDLE_R)) + Math.abs(y - (410 - CANDLE_R))).toBeLessThan(1);
      // The inner layer moves the opposite way: the pattern and embossing stay in place.
      const [ix, iy] = xy(document.querySelector<HTMLElement>(".gr-cdl-i")!);
      expect(ix).toBeCloseTo(-x, 5);
      expect(iy).toBeCloseTo(-y, 5);
      expect(y1).toBeDefined();
      expect(document.documentElement.style.length).toBe(0);
    });

    it("unfocused window — the light does not move", () => {
      appearance = { ...DEFAULT_APPEARANCE, style: "grimoire" };
      render(<ThemeFx />);
      runFrames(1);
      document.documentElement.dataset.active = "0";
      window.dispatchEvent(new PointerEvent("pointermove", { clientX: 600, clientY: 400 }));
      expect(frames.length).toBe(0);
    });

    it("the Send seal is flagged for the strike after a click, but not when disabled", () => {
      appearance = { ...DEFAULT_APPEARANCE, style: "grimoire" };
      render(
        <>
          <ThemeFx />
          <button className="composer-send">a</button>
          <button className="composer-send" disabled>
            b
          </button>
        </>,
      );
      const [on, off] = screen.getAllByRole("button");
      fireEvent.click(on);
      fireEvent.click(off);
      expect(on.dataset.stamp).toBe("1");
      expect(off.dataset.stamp).toBeUndefined();
    });

    it("dust motes are identical between redraws", () => {
      expect(grimoireMotes(6)).toEqual(grimoireMotes(6));
      for (const m of grimoireMotes(28)) expect(parseFloat(m.left)).toBeLessThan(100);
    });
  });
});

describe("Ice Citadel", () => {
  const frames: FrameRequestCallback[] = [];
  const runFrames = (n: number) => {
    for (let i = 0; i < n && frames.length; i++) frames.shift()!(0);
  };
  let raf: ReturnType<typeof vi.spyOn>;
  beforeEach(() => {
    frames.length = 0;
    raf = vi.spyOn(window, "requestAnimationFrame").mockImplementation((f) => {
      frames.push(f);
      return frames.length;
    });
    delete document.documentElement.dataset.active;
    delete document.documentElement.dataset.idle;
  });
  afterEach(() => {
    raf.mockRestore();
    vi.useRealTimers();
    document.getElementById("ic-art")?.remove();
    delete document.documentElement.dataset.idle;
  });

  it("below the content — three aurora curtains and a vignette; above it — snow and sparkles, hidden from screen readers", () => {
    appearance = { ...DEFAULT_APPEARANCE, style: "citadel" };
    const { container } = render(<ThemeFx />);
    expect(container.querySelectorAll(".theme-fx:not(.theme-fx-over) .ic-aurora > i").length).toBe(3);
    expect(container.querySelector(".theme-fx:not(.theme-fx-over) .ic-vign")).not.toBeNull();
    const over = screen.getByTestId("theme-fx-over");
    expect(over.getAttribute("aria-hidden")).toBe("true");
    expect(over.querySelectorAll(".ic-snow i").length).toBe(42);
    expect(over.querySelectorAll(".ic-spark").length).toBe(7);
  });

  it("Aurora and Particles are toggled separately", () => {
    appearance = { ...DEFAULT_APPEARANCE, style: "citadel", aurora: false };
    const { unmount } = render(<ThemeFx />);
    expect(screen.queryByTestId("ic-aurora")).toBeNull();
    expect(screen.getByTestId("ic-snow")).toBeTruthy();
    unmount();
    appearance = { ...DEFAULT_APPEARANCE, style: "citadel", particles: false };
    render(<ThemeFx />);
    expect(screen.getByTestId("ic-aurora")).toBeTruthy();
    expect(screen.queryByTestId("ic-snow")).toBeNull();
  });

  it("with Reduce motion — no layer, but the style's drawings (corners, gems) stay in place; rewritten on theme change", async () => {
    appearance = { ...DEFAULT_APPEARANCE, style: "citadel", reduceMotion: true };
    document.documentElement.dataset.mode = "dark";
    render(<ThemeFx />);
    expect(screen.queryByTestId("theme-fx")).toBeNull();
    const dark = document.getElementById("ic-art")!.textContent;
    expect(dark).toContain("--ic-trc-tl:");
    document.documentElement.dataset.mode = "light";
    await new Promise((r) => setTimeout(r, 0));
    expect(document.getElementById("ic-art")!.textContent).not.toBe(dark);
    expect(document.querySelectorAll("#ic-art").length).toBe(1);
    delete document.documentElement.dataset.mode;
  });

  it("crack: the press point and the flag are set in one frame; a repeated press alternates the flag; the flag clears itself", () => {
    vi.useFakeTimers();
    appearance = { ...DEFAULT_APPEARANCE, style: "citadel" };
    render(
      <>
        <ThemeFx />
        <button className="btn primary">a</button>
        <button className="btn primary" disabled>
          b
        </button>
        <button className="btn">c</button>
      </>,
    );
    const [on, off, plain] = screen.getAllByRole("button");
    on.getBoundingClientRect = () => ({
      left: 100,
      top: 50,
      width: 120,
      height: 40,
      right: 220,
      bottom: 90,
      x: 100,
      y: 50,
      toJSON() {},
    });
    fireEvent.pointerDown(on, { clientX: 130, clientY: 62 });
    fireEvent.pointerDown(on, { clientX: 140, clientY: 70 });
    // Several presses per frame — one frame request.
    expect(frames.length).toBe(1);
    expect(on.dataset.crack).toBeUndefined();
    runFrames(1);
    expect(on.dataset.crack).toBe("a");
    expect(on.style.getPropertyValue("--cx")).toBe("30px");
    expect(on.style.getPropertyValue("--cy")).toBe("12px");
    fireEvent.pointerDown(on, { clientX: 130, clientY: 62 });
    runFrames(1);
    expect(on.dataset.crack).toBe("b");
    fireEvent.pointerDown(off);
    fireEvent.pointerDown(plain);
    expect(frames.length).toBe(0);
    expect(off.dataset.crack).toBeUndefined();
    vi.advanceTimersByTime(2000);
    expect(on.dataset.crack).toBeUndefined();
    expect(document.documentElement.style.length).toBe(0);
  });

  it("frost grows only after inactivity in a focused window; the first action clears the flag", () => {
    vi.useFakeTimers();
    appearance = { ...DEFAULT_APPEARANCE, style: "citadel" };
    const root = document.documentElement;
    render(<ThemeFx />);
    root.dataset.active = "1";
    vi.advanceTimersByTime(FROST_IDLE_MS - 1000);
    expect(root.dataset.idle).toBeUndefined();
    vi.advanceTimersByTime(1000);
    expect(root.dataset.idle).toBe("1");
    window.dispatchEvent(new PointerEvent("pointermove", { clientX: 5, clientY: 5 }));
    expect(root.dataset.idle).toBeUndefined();
    // Unfocused window — frost does not grow (the user can't see it, and transitions are paused anyway).
    root.dataset.active = "0";
    vi.advanceTimersByTime(FROST_IDLE_MS * 2);
    expect(root.dataset.idle).toBeUndefined();
  });

  it("Frost off — inactivity is not flagged", () => {
    vi.useFakeTimers();
    appearance = { ...DEFAULT_APPEARANCE, style: "citadel", frost: false };
    render(<ThemeFx />);
    vi.advanceTimersByTime(FROST_IDLE_MS * 2);
    expect(document.documentElement.dataset.idle).toBeUndefined();
  });

  it("snow and sparkles are identical between redraws", () => {
    expect(citadelSnow(10)).toEqual(citadelSnow(10));
    expect(citadelSparks(5)).toEqual(citadelSparks(5));
    for (const s of citadelSnow(42)) expect(parseFloat(s.left)).toBeLessThanOrEqual(100);
  });
});

describe("Winter Forest", () => {
  afterEach(() => {
    document.getElementById("wf-art")?.remove();
    delete document.documentElement.dataset.mood;
  });

  it("fog in two bands, near trees above it and light snow — below the content, hidden from screen readers", () => {
    appearance = { ...DEFAULT_APPEARANCE, style: "winter", mood: "fog", fog: true, particles: true };
    const { container } = render(<ThemeFx />);
    const fx = container.querySelector(".theme-fx:not(.theme-fx-over)")!;
    expect(fx.getAttribute("aria-hidden")).toBe("true");
    expect(fx.querySelectorAll(".wf-mist").length).toBe(2);
    expect(fx.querySelector(".wf-near")).not.toBeNull();
    expect(fx.querySelectorAll(".wf-snow i").length).toBe(34);
    expect(screen.queryByTestId("theme-fx-over")).toBeNull();
  });

  it("Fog between trees and Snow are toggled separately; Frost has no snow", () => {
    appearance = { ...DEFAULT_APPEARANCE, style: "winter", mood: "fog", fog: false, particles: true };
    const { unmount } = render(<ThemeFx />);
    expect(screen.queryByTestId("wf-mist")).toBeNull();
    expect(screen.getByTestId("wf-snow")).toBeTruthy();
    unmount();
    appearance = { ...DEFAULT_APPEARANCE, style: "winter", mood: "frost", fog: true, particles: true };
    render(<ThemeFx />);
    expect(screen.getByTestId("wf-mist")).toBeTruthy();
    expect(screen.queryByTestId("wf-snow")).toBeNull();
  });

  it("the forest backdrop exists even with Reduce motion; rewritten on mood change", async () => {
    appearance = { ...DEFAULT_APPEARANCE, style: "winter", reduceMotion: true };
    document.documentElement.dataset.mode = "dark";
    document.documentElement.dataset.mood = "fog";
    render(<ThemeFx />);
    expect(screen.queryByTestId("theme-fx")).toBeNull();
    const art = document.getElementById("wf-art")!;
    expect(art.textContent).toContain("--wf-bg:");
    const before = art.textContent;
    document.documentElement.dataset.mood = "dusk";
    await new Promise((r) => setTimeout(r, 0));
    expect(art.textContent).not.toBe(before);
  });

  it("snow is identical between redraws and stays within the window", () => {
    expect(winterSnow(10)).toEqual(winterSnow(10));
    for (const s of winterSnow(34)) expect(parseFloat(s.left)).toBeLessThanOrEqual(100);
  });
});

describe("Demon Hunter", () => {
  afterEach(() => document.getElementById("dh-art")?.remove());
  const on = {
    ...DEFAULT_APPEARANCE,
    style: "hunter" as const,
    fog: true,
    particles: true,
    candle: true,
    triumph: true,
  };

  it("the light, the haze and the near ridge lie below the content, embers and the pointer's candle above it", () => {
    appearance = on;
    const { container } = render(<ThemeFx />);
    const under = container.querySelector(".theme-fx:not(.theme-fx-over)")!;
    expect(under.getAttribute("aria-hidden")).toBe("true");
    expect(under.querySelector(".dh-rays")).not.toBeNull();
    // Haze on both sides of the ridge gives the picture depth.
    expect([...under.children].map((x) => x.className)).toEqual(["dh-rays", "dh-smoke", "dh-near", "dh-smoke"]);
    const over = screen.getByTestId("theme-fx-over");
    expect(over.querySelectorAll(".dh-embers i").length).toBe(36);
    expect(over.querySelector(".dh-candle")).not.toBeNull();
  });

  it.each([
    ["fog", "dh-smoke"],
    ["particles", "dh-embers"],
    ["candle", "dh-candle"],
    ["triumph", "dh-triumph"],
  ] as const)("the %s switch turns off only its own effect", (knob, id) => {
    appearance = { ...on, [knob]: false };
    render(<ThemeFx />);
    for (const each of ["dh-smoke", "dh-embers", "dh-candle", "dh-triumph"])
      expect(screen.queryAllByTestId(each).length === 0, each).toBe(each === id);
  });

  it("with Reduce motion there are no effects, but the drawings stay; light and dark have their own", async () => {
    appearance = { ...on, reduceMotion: true };
    document.documentElement.dataset.mode = "dark";
    render(<ThemeFx />);
    expect(screen.queryByTestId("theme-fx")).toBeNull();
    expect(screen.queryByTestId("theme-fx-over")).toBeNull();
    const art = document.getElementById("dh-art")!;
    const before = art.textContent;
    expect(before).toContain("--dh-cracks:");
    document.documentElement.dataset.mode = "light";
    await new Promise((r) => setTimeout(r, 0));
    expect(art.textContent).not.toBe(before);
  });

  it("embers are identical between redraws and stay near the sides, away from the text", () => {
    expect(hunterEmbers(10)).toEqual(hunterEmbers(10));
    for (const e of hunterEmbers(36)) {
      const x = parseFloat(e.left);
      expect(x <= 25 || x >= 75).toBe(true);
    }
  });

  it("entering the style shows its name; a finished task shows the great inscription, and it leaves by itself", () => {
    vi.useFakeTimers();
    try {
      appearance = on;
      render(<ThemeFx />);
      expect(screen.getByTestId("dh-triumph").textContent).toContain("Мисливець на демонів");
      act(() => void vi.advanceTimersByTime(TRIUMPH_MS));
      expect(screen.queryByTestId("dh-triumph")).toBeNull();
      act(() => void announceDone(1));
      expect(screen.getByTestId("dh-triumph").textContent).toContain("Справу завершено");
      act(() => void vi.advanceTimersByTime(TRIUMPH_MS - 100));
      // A second task finished meanwhile starts the inscription over.
      act(() => void announceDone(2));
      act(() => void vi.advanceTimersByTime(200));
      expect(screen.getByTestId("dh-triumph")).toBeTruthy();
      act(() => void vi.advanceTimersByTime(TRIUMPH_MS));
      expect(screen.queryByTestId("dh-triumph")).toBeNull();
    } finally {
      vi.useRealTimers();
    }
  });

  it.each([
    ["none", 0],
    ["double", 1],
  ])("notification sound %s: the inscription sounds %i times", (notifySound, times) => {
    appearance = on;
    settings = { lang: "uk", notifySound };
    playSound.mockClear();
    render(<ThemeFx />);
    act(() => void announceDone(1));
    settings = { lang: "uk" };
    expect(screen.getByTestId("dh-triumph")).toBeTruthy();
    expect(playSound).toHaveBeenCalledTimes(times);
  });

  it("the inscription stands above dialogs: it is a child of <body>", () => {
    appearance = on;
    render(<ThemeFx />);
    expect(screen.getByTestId("dh-triumph").parentElement).toBe(document.body);
  });

  it("with the system's reduced motion there is neither the inscription nor its sound", () => {
    vi.stubGlobal("matchMedia", (q: string) => ({
      matches: q.includes("reduced-motion"),
      addEventListener() {},
      removeEventListener() {},
    }));
    try {
      appearance = on;
      playSound.mockClear();
      render(<ThemeFx />);
      act(() => void announceDone(1));
      expect(screen.queryByTestId("dh-triumph")).toBeNull();
      expect(playSound).not.toHaveBeenCalled();
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("a finished task shows nothing in other styles", () => {
    appearance = { ...DEFAULT_APPEARANCE, style: "grimoire" };
    render(<ThemeFx />);
    act(() => void announceDone(1));
    expect(screen.queryByTestId("dh-triumph")).toBeNull();
  });
});
