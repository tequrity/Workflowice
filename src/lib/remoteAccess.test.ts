import { describe, expect, it, vi } from "vitest";
import { onSettingsTab, openAccessSettings, timeLeft } from "./remoteAccess";

describe("time left on a code", () => {
  it("counts down in minutes and seconds and stops at zero", () => {
    expect(timeLeft(581_000, 0)).toBe("9:41");
    expect(timeLeft(9_000, 0)).toBe("0:09");
    expect(timeLeft(0, 5_000)).toBe("0:00");
  });
});

describe("opening the section", () => {
  it("also tells a Settings page that is open already", () => {
    const heard = vi.fn();
    const off = onSettingsTab(heard);
    openAccessSettings(() => {});
    off();
    openAccessSettings(() => {});
    expect(heard).toHaveBeenCalledTimes(1);
  });
});
