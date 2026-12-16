// The "ink writes itself" effect only for freshly arrived entries (Grimoire).
import { renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { arrivalsStep, noArrivals, useArrivals } from "./inkArrival";

afterEach(() => {
  delete document.documentElement.dataset.active;
});

describe("new entries", () => {
  it("the day's history (first display) is not new; a new entry is new", () => {
    let st = noArrivals("2026-12-06", [1, 2, 3]);
    expect(st.arrived.size).toBe(0);
    st = arrivalsStep(st, [1, 2, 3, 4], "2026-12-06");
    expect([...st.arrived]).toEqual([4]);
  });

  it("re-rendering without new entries keeps the same state (ink does not write twice)", () => {
    const st = arrivalsStep(noArrivals("d", [1]), [1, 2], "d");
    expect(arrivalsStep(st, [1, 2], "d")).toBe(st);
    expect(arrivalsStep(st, [2, 1], "d")).toBe(st);
  });

  it("another day is a new baseline: its history is not new either", () => {
    const st = arrivalsStep(noArrivals("d1", [1]), [1, 2], "d1");
    const next = arrivalsStep(st, [7, 8, 9], "d2");
    expect(next.arrived.size).toBe(0);
    expect(arrivalsStep(next, [7, 8, 9, 10], "d2").arrived).toEqual(new Set([10]));
  });

  it('entries that arrived while the window was unfocused are not "written out" later', () => {
    const st = arrivalsStep(noArrivals("d", [1]), [1, 2], "d", false);
    expect(st.arrived.size).toBe(0);
    expect(arrivalsStep(st, [1, 2], "d").arrived.size).toBe(0);
  });

  it("hook: before the day loads (key null) everything is history; afterwards new entries are new", () => {
    const { result, rerender } = renderHook(({ ids, key }) => useArrivals(ids, key), {
      initialProps: { ids: [] as number[], key: null as string | null },
    });
    rerender({ ids: [1, 2], key: "d" });
    expect(result.current.size).toBe(0);
    rerender({ ids: [1, 2, 3], key: "d" });
    expect([...result.current]).toEqual([3]);
    document.documentElement.dataset.active = "0";
    rerender({ ids: [1, 2, 3, 4], key: "d" });
    expect(result.current.has(4)).toBe(false);
  });
});
