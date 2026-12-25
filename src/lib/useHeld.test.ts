import { act, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { channel } from "../components/remote/fixtures";
import { useHeldChannel, useSteady } from "./useHeld";

type P = { pc?: string; list: ReturnType<typeof channel>[] | null; chosen?: string };
const held = (first: P) => {
  const h = renderHook(({ pc = "a", list, chosen }: P) => useHeldChannel(pc, list, chosen)?.uid ?? null, {
    initialProps: first,
  });
  return { now: () => h.result.current, then: (p: P) => (h.rerender(p), h.result.current) };
};

describe("the channel on the screen", () => {
  const [x, y, z] = [channel("x"), channel("y"), channel("z")];
  const yWaits = channel("y", { waiting: true });
  it("stays when another one begins to wait", () => {
    const h = held({ list: [x, y] });
    expect(h.now()).toBe("x");
    expect(h.then({ list: [x, yWaits] })).toBe("x");
    expect(h.then({ list: [yWaits, x] })).toBe("x");
  });
  it("is the one the person chose, also later", () => {
    const h = held({ list: [x, y], chosen: "y" });
    expect(h.now()).toBe("y");
    expect(h.then({ list: [x, y, z], chosen: "z" })).toBe("z");
  });
  it("isn't replaced by another one when it disappears", () => {
    const h = held({ list: [x, y] });
    expect(h.then({ list: [y] })).toBeNull();
    expect(h.then({ list: [y], chosen: "y" })).toBe("y");
  });
  it("survives a break and belongs to its computer", () => {
    const h = held({ list: [x, y], chosen: "gone" });
    expect(h.now()).toBe("x");
    expect(h.then({ list: null })).toBeNull();
    expect(h.then({ list: [yWaits, x] })).toBe("x");
    expect(h.then({ pc: "b", list: [yWaits, z] })).toBe("y");
  });
});

describe("useSteady", () => {
  afterEach(() => vi.useRealTimers());
  it("is true only when nothing has changed for a moment", () => {
    vi.useFakeTimers();
    const h = renderHook(({ w }: { w: string | null }) => useSteady(w), { initialProps: { w: "a" as string | null } });
    expect(h.result.current).toBe(false);
    act(() => void vi.advanceTimersByTime(500));
    expect(h.result.current).toBe(true);
    h.rerender({ w: "b" });
    expect(h.result.current).toBe(false);
    act(() => void vi.advanceTimersByTime(500));
    expect(h.result.current).toBe(true);
    h.rerender({ w: null });
    expect(h.result.current).toBe(false);
  });
});
