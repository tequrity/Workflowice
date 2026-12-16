import { describe, expect, it } from "vitest";
import { markFits, MAX_MARK, toggleMark } from "./marks";

describe("toggleMark", () => {
  it("appends a symbol at the end", () => {
    expect(toggleMark("🔥", "⭐")).toBe("🔥⭐");
  });
  it("removes a symbol if already present", () => {
    expect(toggleMark("🔥⭐", "🔥")).toBe("⭐");
  });
  it("removes an emoji with a modifier entirely", () => {
    expect(toggleMark("⚠️✅", "⚠️")).toBe("✅");
  });
});

describe("markFits", () => {
  it("counts characters, not emoji halves", () => {
    expect(markFits("🔥".repeat(MAX_MARK))).toBe(true);
    expect(markFits("🔥".repeat(MAX_MARK + 1))).toBe(false);
  });
  it("rejects multiple lines", () => {
    expect(markFits("а\nб")).toBe(false);
  });
});
