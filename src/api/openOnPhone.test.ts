import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { openOnPhone } from "./index";

const w = window as unknown as { WfAndroid?: { open: (p: string, m: string) => boolean } };
beforeEach(() => {
  document.documentElement.lang = "uk";
});
afterEach(() => {
  delete w.WfAndroid;
});

describe("opening an attachment on the phone", () => {
  it("on desktop (nothing returned) it does nothing", () => {
    expect(() => openOnPhone(null)).not.toThrow();
  });
  it("on Android it passes a copy to the native bridge", () => {
    const open = vi.fn(() => true);
    w.WfAndroid = { open };
    openOnPhone({ path: "/data/cache/open/a/фото.jpg", mime: "image/jpeg" });
    expect(open).toHaveBeenCalledWith("/data/cache/open/a/фото.jpg", "image/jpeg");
  });
  it("no app for this file type gives a clear explanation", () => {
    w.WfAndroid = { open: () => false };
    expect(() => openOnPhone({ path: "/x", mime: "application/x-foo" })).toThrow(/немає програми/);
  });
});
