import { describe, expect, it } from "vitest";
import { isAndroid } from "./platform";

describe("isAndroid", () => {
  it("detects the Android WebView", () => {
    expect(
      isAndroid(
        "Mozilla/5.0 (Linux; Android 15; Pixel 8; wv) AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/131.0 Mobile Safari/537.36",
      ),
    ).toBe(true);
  });
  it("does not mistake a desktop for Android", () => {
    expect(isAndroid("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko)")).toBe(false);
    expect(isAndroid("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Edg/131.0")).toBe(false);
  });
});
