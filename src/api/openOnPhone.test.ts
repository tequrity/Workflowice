import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { openOnPhone, saveUpdateOnPhone } from "./index";

type Fn = (p: string, m: string) => boolean;
const w = window as unknown as { WfAndroid?: { open?: Fn; share?: Fn; saveUpdate?: (p: string) => string } };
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

describe("the spare way to update", () => {
  const file = { path: "/data/cache/open/update/a.apk", mime: "application/vnd.android.package-archive" };

  it("says under which name Android saved the file", () => {
    w.WfAndroid = { saveUpdate: () => "Workflowice-update (1).apk" };
    expect(saveUpdateOnPhone(file)).toEqual({ at: "saved", name: "Workflowice-update (1).apk" });
  });
  it("without Downloads the file is shared", () => {
    const share = vi.fn(() => true);
    w.WfAndroid = { saveUpdate: () => "", share };
    expect(saveUpdateOnPhone(file)).toEqual({ at: "shared" });
    expect(share).toHaveBeenCalledWith(file.path, file.mime);
  });
  it("a file that is not an update of this app is not handed over at all", () => {
    const share = vi.fn(() => true);
    w.WfAndroid = { saveUpdate: () => "refused", share };
    expect(saveUpdateOnPhone(file)).toEqual({ at: "refused" });
    expect(share).not.toHaveBeenCalled();
  });
});
