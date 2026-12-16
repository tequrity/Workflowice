// Winter Forest time-of-day mood: the counter increments at the 7:00 / 17:00 boundary and after returning to the
// window; when disabled, there are no timers at all.
import { act, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ isTauri: () => false, invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));
const { useMoodClock } = await import("./app");

afterEach(() => vi.useRealTimers());

describe("useMoodClock", () => {
  it("at 17:00 the counter increments (Fog → Dusk) and a timer is set for the next boundary", () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date(2026, 11, 7, 16, 59, 0));
    const { result } = renderHook(() => useMoodClock(true));
    expect(result.current).toBe(0);
    act(() => {
      vi.advanceTimersByTime(60_000);
    });
    expect(result.current).toBe(1);
    act(() => {
      vi.advanceTimersByTime(14 * 3600_000);
    });
    expect(result.current).toBe(2);
  });

  it("re-checks after returning to the window (laptop sleep shifts timers)", () => {
    const { result } = renderHook(() => useMoodClock(true));
    act(() => {
      document.dispatchEvent(new Event("visibilitychange"));
    });
    expect(result.current).toBe(1);
  });

  it("when disabled, no timers and no reaction to the window", () => {
    vi.useFakeTimers();
    const { result } = renderHook(() => useMoodClock(false));
    expect(vi.getTimerCount()).toBe(0);
    act(() => {
      document.dispatchEvent(new Event("visibilitychange"));
    });
    expect(result.current).toBe(0);
  });
});
