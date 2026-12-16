// Heraldic: the style's rules don't affect other styles, motion uses only transform and opacity (WebKitGTK)
// and only with effects enabled; the style's fonts are bundled with Cyrillic.
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const css = readFileSync(`${process.cwd()}/src/theme/heraldic.css`, "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
const fonts = readFileSync(`${process.cwd()}/src/theme/fonts.ts`, "utf8");
/** Comma-separated selector list — without commas inside :is(…), :not(…), [attr="…"]. */
function split(sel: string): string[] {
  const out: string[] = [];
  let depth = 0,
    cur = "";
  for (const ch of sel) {
    if (ch === "(" || ch === "[") depth++;
    if (ch === ")" || ch === "]") depth--;
    if (ch === "," && depth === 0) {
      out.push(cur.trim());
      cur = "";
    } else cur += ch;
  }
  return [...out, cur.trim()].filter(Boolean);
}
/** Top-level rules and those inside @media: [selector, body]. */
function rules(src: string): [string, string][] {
  const out: [string, string][] = [];
  const re = /([^{}]+)\{([^{}]*)\}/g;
  for (const m of src
    .replace(/@(media|container)[^{]+\{/g, "")
    .replace(/@keyframes[^{]+\{([^{}]*\{[^{}]*\})*\s*\}/g, "")
    .matchAll(re))
    out.push([m[1].trim(), m[2]]);
  return out;
}

describe("Heraldic: style boundaries", () => {
  it('every rule is only under [data-style="heraldic"]', () => {
    const bad = rules(css)
      .flatMap(([sel]) => split(sel))
      .filter((s) => !s.startsWith('[data-style="heraldic"]'));
    expect(bad).toEqual([]);
  });

  it("keyframes animate only transform and opacity", () => {
    const frames = [...css.matchAll(/@keyframes\s+([\w-]+)\s*\{((?:[^{}]*\{[^{}]*\})*)\s*\}/g)];
    expect(frames.length).toBeGreaterThanOrEqual(3);
    for (const [, name, body] of frames) {
      const props = [...body.matchAll(/([\w-]+)\s*:/g)].map((m) => m[1]);
      expect(
        props.every((p) => p === "transform" || p === "opacity"),
        name,
      ).toBe(true);
    }
  });

  it("continuous animations only with effects enabled (data-fx=on): Reduce motion and strength 0 remove them", () => {
    const animated = rules(css).filter(([, body]) => /(^|;)\s*animation\s*:/.test(body));
    expect(animated.length).toBeGreaterThan(0);
    for (const [sel] of animated) for (const s of split(sel)) expect(s, s).toContain('[data-fx="on"]');
  });

  it("transitions only on transform and opacity (and the card shadow on hover)", () => {
    for (const [sel, body] of rules(css)) {
      const t = /(^|;)\s*transition\s*:([^;]*)/.exec(body);
      if (!t) continue;
      for (const part of split(t[2]))
        expect(["transform", "opacity", "box-shadow"], `${sel}: ${part}`).toContain(part.trim().split(/\s+/)[0]);
    }
  });
});

describe("Heraldic: fonts", () => {
  it.each(["cormorant-garamond", "ysabeau-office", "cormorant-sc"])("%s is bundled with Cyrillic and Latin", (pkg) => {
    expect(fonts).toMatch(new RegExp(`@fontsource/${pkg}/cyrillic-\\d+\\.css`));
    expect(fonts).toMatch(new RegExp(`@fontsource/${pkg}/latin-\\d+\\.css`));
  });
});
