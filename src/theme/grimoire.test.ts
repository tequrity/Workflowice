// Grimoire style: its rules don't affect other styles, motion is transform and opacity only (for WebKitGTK)
// and only with effects enabled; fonts are bundled with Cyrillic; drawings are identical every time.
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { deckle, grimoireArtCss, meterFill, meterSegments, rune, sigilOuter } from "./grimoireArt";

const css = readFileSync(`${process.cwd()}/src/theme/grimoire.css`, "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
const fonts = readFileSync(`${process.cwd()}/src/theme/fonts.ts`, "utf8");
/** Comma-separated selector list, ignoring commas inside :is(…), :not(…), [attr="…"]. */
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

describe("Grimoire: style boundaries", () => {
  it('every rule is scoped under [data-style="grimoire"]', () => {
    const bad = rules(css)
      .flatMap(([sel]) => split(sel))
      .filter((s) => !/^(:root)?\[data-style="grimoire"\]/.test(s));
    expect(bad).toEqual([]);
  });

  it("keyframes animate only transform and opacity", () => {
    const frames = [...css.matchAll(/@keyframes\s+([\w-]+)\s*\{((?:[^{}]*\{[^{}]*\})*)\s*\}/g)];
    expect(frames.length).toBeGreaterThanOrEqual(10);
    for (const [, name, body] of frames) {
      const props = [...body.matchAll(/([\w-]+)\s*:/g)].map((m) => m[1]);
      expect(
        props.every((p) => p === "transform" || p === "opacity"),
        name,
      ).toBe(true);
    }
  });

  it("animations only with effects enabled (data-fx=on): Reduce motion and strength 0 remove them", () => {
    const animated = rules(css).filter(([, body]) => /(^|;)\s*animation\s*:(?!\s*none)/.test(body));
    expect(animated.length).toBeGreaterThan(10);
    for (const [sel] of animated) for (const s of split(sel)) expect(s, s).toContain('[data-fx="on"]');
  });

  it("unfocused window: drums and ink don't freeze invisible, their animation is removed", () => {
    const off = rules(css).find(([sel]) => sel.includes('[data-active="0"]'));
    expect(off?.[0]).toMatch(/roll-d.*ink-wrap/);
    expect(off?.[1]).toMatch(/animation:\s*none\s*!important/);
  });

  it("transitions use only transform and opacity", () => {
    for (const [sel, body] of rules(css)) {
      const t = /(^|;)\s*transition\s*:([^;]*)/.exec(body);
      if (!t) continue;
      for (const part of split(t[2]))
        expect(["transform", "opacity"], `${sel}: ${part}`).toContain(part.trim().split(/\s+/)[0]);
    }
  });

  it("the candle following the cursor moves only via transform (layers prepared in advance, will-change)", () => {
    for (const cls of ["gr-cdl", "gr-cdl-i", "gr-glow"]) {
      const r = rules(css).find(([sel]) => sel.endsWith(`.${cls}`));
      expect(r?.[1], cls).toMatch(/will-change:\s*transform/);
    }
  });
});

describe("Grimoire: fonts", () => {
  it.each(["cormorant-unicase", "spectral", "ibm-plex-mono", "ruslan-display", "bad-script"])(
    "%s is bundled with Cyrillic and Latin",
    (pkg) => {
      expect(fonts).toMatch(new RegExp(`@fontsource/${pkg}/cyrillic-[\\w-]+\\.css`));
      expect(fonts).toMatch(new RegExp(`@fontsource/${pkg}/latin-[\\w-]+\\.css`));
    },
  );
});

describe("Grimoire: drawings", () => {
  it("identical between runs (no randomness)", () => {
    expect(grimoireArtCss()).toBe(grimoireArtCss());
    expect(sigilOuter()).toBe(sigilOuter());
    expect(deckle()).toBe(deckle());
    expect(rune(3)).not.toBe(rune(4));
  });

  it("corner silver follows the theme, the gem follows the user's accent", () => {
    expect(grimoireArtCss("dark", "#a678ff")).not.toBe(grimoireArtCss("light", "#a678ff"));
    expect(grimoireArtCss("dark", "#4fb3a0")).toContain(encodeURIComponent("#4fb3a0"));
  });

  it('all style variables are under [data-style="grimoire"], including the torn parchment edge', () => {
    const art = grimoireArtCss();
    expect(art.startsWith(':root[data-style="grimoire"]{')).toBe(true);
    for (const v of [
      "--gr-c-tl",
      "--gr-wax",
      "--gr-seal-runes",
      "--gr-quill",
      "--gr-sigil-sm",
      "--gr-wm",
      "--gr-clasp",
      "--gr-dk",
    ])
      expect(art).toContain(`${v}:`);
    expect(deckle()).toMatch(/^polygon\(0% [\d.]+px,/);
  });

  it('token counter has 24 ticks; filled according to the cache share; the next one is "filling"', () => {
    expect(meterSegments()).toHaveLength(24);
    expect(meterFill(0.95)).toEqual({ full: 23, next: 23 });
    expect(meterFill(0)).toEqual({ full: 0, next: 0 });
    expect(meterFill(1)).toEqual({ full: 24, next: null });
    expect(meterFill(Number.NaN)).toEqual({ full: 0, next: 0 });
    expect(meterFill(3)).toEqual({ full: 24, next: null });
  });
});
