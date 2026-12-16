import { describe, expect, it } from "vitest";
import { loadEmoji, pushRecent, searchEmoji, SYMBOLS } from "./emoji";

describe("emoji", () => {
  it('full set with Ukrainian names, without "components"', async () => {
    const d = await loadEmoji();
    expect(d.list.length).toBeGreaterThan(1800);
    expect(d.list.some((x) => x.g === 2)).toBe(false);
    expect(d.list.find((x) => x.e === "😀")?.label).toMatch(/[а-яі]/);
  });

  it("are found in Ukrainian and English; all query words must match", async () => {
    const { list } = await loadEmoji();
    expect(searchEmoji(list, "серц").map((x) => x.e)).toContain("❤️");
    expect(searchEmoji(list, "heart").map((x) => x.e)).toContain("❤️");
    expect(searchEmoji(list, "кіт").map((x) => x.e)).toContain("🐱");
    expect(searchEmoji(list, "").length).toBe(list.length);
  });

  it("symbols are found by name, including the hryvnia", () => {
    expect(searchEmoji(SYMBOLS, "грив").map((s) => s.e)).toEqual(["₴"]);
    expect(new Set(SYMBOLS.map((s) => s.e)).size).toBe(SYMBOLS.length);
  });

  it("recent: the chosen one first, no duplicates, no more than the limit", () => {
    expect(pushRecent(["a", "b", "c"], "b")).toEqual(["b", "a", "c"]);
    expect(pushRecent(["a", "b"], "c", 2)).toEqual(["c", "a"]);
  });
});
