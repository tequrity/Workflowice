// "?" help guides in every UI language: present for every page, same structure as the English ones,
// internal links point to real headings, and a language without a guide falls back to English.
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { LANGS } from "../i18n";
import { guideNamed, helpLink, PAGE_GUIDE, slug } from "./HelpPanel";

const ROOT = join(__dirname, "../../docs/guides");
const dirOf = (lang: string) => (lang === "uk" ? ROOT : join(ROOT, lang));
const read = (lang: string, name: string) => readFileSync(join(dirOf(lang), `${name}.md`), "utf8");
const headings = (md: string) =>
  md
    .split("\n")
    .filter((l) => /^#{1,4} /.test(l))
    .map((l) => l.replace(/^#+ /, ""));
const level = (md: string) =>
  md
    .split("\n")
    .filter((l) => /^#{1,4} /.test(l))
    .map((l) => l.match(/^#+/)![0].length);
const PAGES = Object.values(PAGE_GUIDE);
// Guides that belong to no page: opened from links in the others. So far in Ukrainian and English only.
const EXTRA = ["phone", "sync-server"];

describe("guides in all languages", () => {
  for (const lang of LANGS.filter((l) => l !== "uk")) {
    describe(lang, () => {
      it("a guide exists for every page and none is extra", () => {
        expect(
          readdirSync(dirOf(lang))
            .filter((f) => f.endsWith(".md"))
            .map((f) => f.slice(0, -3))
            .sort(),
        ).toEqual([...PAGES, ...(lang === "en" ? EXTRA : [])].sort());
      });
      it("heading structure matches the English guide", () => {
        for (const p of PAGES) expect(level(read(lang, p)), p).toEqual(level(read("en", p)));
      });
      it("help shows the guide in this exact language", () => {
        for (const p of PAGES) expect(guideNamed(p, lang)).toBe(read(lang, p));
      });
    });
  }

  it("guides without a page have the same structure in Ukrainian and English", () => {
    for (const p of EXTRA) expect(level(read("uk", p)), p).toEqual(level(read("en", p)));
  });

  it("no guide in this language falls back to English", () => {
    expect(guideNamed("Chat", "ja")).toBe(read("ja", "Chat"));
    expect(guideNamed("phone", "de")).toBe(read("en", "phone"));
    expect(guideNamed("phone", "uk")).toBe(read("uk", "phone"));
    expect(guideNamed("Chat", "uk")).toBe(readFileSync(join(ROOT, "Chat.md"), "utf8"));
  });

  it("internal links point to existing headings (anchors as in the help panel)", () => {
    for (const lang of LANGS) {
      for (const p of [...PAGES, ...(["uk", "en"].includes(lang) ? EXTRA : [])]) {
        const md = read(lang, p);
        for (const [, href] of md.matchAll(/\]\(([^)\s]+)\)/g)) {
          const l = helpLink(href);
          if (l.url || !l.anchor) continue;
          const target = l.guide ? guideNamed(l.guide, lang) : md;
          expect(target, `${lang}/${p}: ${href}`).toBeTruthy();
          expect(headings(target!).map(slug), `${lang}/${p}: ${href}`).toContain(slug(l.anchor));
        }
      }
    }
  });

  it("anchors keep Devanagari and Bengali vowel signs (as on GitHub)", () => {
    expect(slug("सिंक कैसे करें")).toBe("सिंक-कैसे-करें");
    expect(slug("কীভাবে সিঙ্ক")).toBe("কীভাবে-সিঙ্ক");
  });
});
