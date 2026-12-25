import { describe, expect, it } from "vitest";
import { FEATURED } from "./icons/featured.data";
import { expandWord, FEATURED_ICONS, iconEntry, isIconId, loadPacks, packList, searchIcons } from "./icons";

describe("icons", () => {
  it("the featured set has 150–300 icons, each with Ukrainian and English names, no duplicates", () => {
    expect(FEATURED.length).toBeGreaterThanOrEqual(150);
    expect(FEATURED.length).toBeLessThanOrEqual(300);
    expect(new Set(FEATURED.map((i) => i.name)).size).toBe(FEATURED.length);
    for (const i of FEATURED) expect(i.uk && i.en && i.nodes.length).toBeTruthy();
  });

  it("the featured set is searchable by word prefix in Ukrainian and English", () => {
    expect(searchIcons(FEATURED_ICONS, "гро").map((i) => i.id)).toContain("banknote");
    expect(searchIcons(FEATURED_ICONS, "money").map((i) => i.id)).toContain("coins");
    expect(searchIcons(FEATURED_ICONS, "ключ пар")[0].id).toBe("key");
    expect(searchIcons(FEATURED_ICONS, "").length).toBe(FEATURED_ICONS.length);
  });

  it("a set icon name is distinct from an emoji", () => {
    expect(isIconId("wallet")).toBe(true);
    expect(isIconId("tabler:pig-money")).toBe(true);
    expect(isIconId("📒")).toBe(false);
  });

  it("a Ukrainian word maps to English tags by prefix", () => {
    expect(expandWord("гривн")).toContain("currency");
    expect(expandWord("cat")).toEqual(["cat"]);
  });

  it("the full Lucide and Tabler sets have over 7,000 icons and are searchable in Ukrainian too", async () => {
    await loadPacks();
    const lucide = packList("lucide"),
      tabler = packList("tabler");
    expect(lucide.length + tabler.length).toBeGreaterThan(7000);
    expect(iconEntry("tabler:pig-money")?.pack).toBe("tabler");
    expect(iconEntry("a-arrow-down")?.pack).toBe("lucide");
    expect(iconEntry("wallet")?.pack).toBe("featured");
    expect(searchIcons(tabler, "гривн").map((i) => i.id)).toContain("tabler:currency-hryvnia");
    expect(searchIcons(tabler, "кіт").map((i) => i.id)).toContain("tabler:cat");
    // A name match ranks above a tag-only match.
    expect(searchIcons(lucide, "cat")[0].name).toMatch(/cat/);
  }, 30_000); // loads both sets, slow on a busy computer
});
