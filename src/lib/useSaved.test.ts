import { act, renderHook } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { useSaved } from "./useSaved";

describe("saved choice arriving later (Flow: last opened channel)", () => {
  it('settings arriving after the page renders: the saved value wins over "nothing" (first channel)', () => {
    const { result, rerender } = renderHook(({ s }) => useSaved<number>(s), {
      initialProps: { s: null as number | null },
    });
    expect(result.current[0]).toBeNull();
    rerender({ s: 7 });
    expect(result.current[0]).toBe(7);
  });
  it("the user already chose: a late saved value does not override their choice", () => {
    const { result, rerender } = renderHook(({ s }) => useSaved<number>(s), {
      initialProps: { s: null as number | null },
    });
    act(() => {
      result.current[2]();
      result.current[1](3);
    });
    rerender({ s: 7 });
    expect(result.current[0]).toBe(3);
  });
});
