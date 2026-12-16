// Winter Forest: style rules do not affect other styles; motion uses only transform and opacity (for WebKitGTK)
// and only with effects enabled; the glass in CSS matches what the contrast test computes; the forest renders the
// same every time; the font is bundled with Cyrillic.
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { FOREST_SIZE, forest, mist, winterArtCss } from "./winterArt";
import { WINTER_MOODS, WINTER_SCENE } from "./tokens";

const raw = readFileSync(`${process.cwd()}/src/theme/winter.css`, "utf8");
const css = raw.replace(/\/\*[\s\S]*?\*\//g, "");
const fonts = readFileSync(`${process.cwd()}/src/theme/fonts.ts`, "utf8");
const main = readFileSync(`${process.cwd()}/src/main.tsx`, "utf8");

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
const rgba = (c: string, o: number) => {
  const n = parseInt(c.slice(1), 16);
  return `rgba(${n >> 16}, ${(n >> 8) & 255}, ${n & 255}, ${o})`;
};

describe("Winter Forest: style scope", () => {
  it('every rule is scoped under [data-style="winter"]', () => {
    const bad = rules(css)
      .flatMap(([sel]) => split(sel))
      .filter((s) => !/^\[data-style="winter"\]/.test(s));
    expect(bad).toEqual([]);
  });

  it("pseudo-elements are not hidden inside :is(), otherwise the browser drops the whole rule", () => {
    expect(css).not.toMatch(/:is\([^)]*::/);
  });

  it("the style is imported in main.tsx", () => {
    expect(main).toContain('import "./theme/winter.css"');
  });
});

describe("Winter Forest: motion", () => {
  it("keyframes animate only transform and opacity", () => {
    const frames = [...css.matchAll(/@keyframes\s+([\w-]+)\s*\{((?:[^{}]*\{[^{}]*\})*)\s*\}/g)];
    expect(frames.map((f) => f[1]).sort()).toEqual(["wf-breathe", "wf-drift", "wf-fall"]);
    for (const [, name, body] of frames) {
      const props = [...body.matchAll(/([\w-]+)\s*:/g)].map((m) => m[1]);
      expect(
        props.every((p) => p === "transform" || p === "opacity"),
        name,
      ).toBe(true);
    }
  });

  it("animations run only with effects enabled (data-fx=on)", () => {
    const animated = rules(css).filter(([, body]) => /(^|;)\s*animation\s*:(?!\s*none)/.test(body));
    expect(animated.length).toBeGreaterThanOrEqual(4);
    for (const [sel] of animated) for (const s of split(sel)) expect(s, s).toContain('[data-fx="on"]');
  });

  it("no colour or size transitions (only transform/opacity, if any)", () => {
    for (const [sel, body] of rules(css)) {
      const t = /(^|;)\s*transition\s*:([^;]*)/.exec(body);
      if (!t || t[2].trim() === "none") continue;
      for (const part of split(t[2]))
        expect(["transform", "opacity"], `${sel}: ${part}`).toContain(part.trim().split(/\s+/)[0]);
    }
  });

  it("real glass blur only with effects; without them a pre-blurred image", () => {
    const blur = rules(css).filter(([, b]) => /--panel-blur\s*:/.test(b));
    expect(blur.length).toBeGreaterThan(0);
    for (const [sel] of blur) for (const s of split(sel)) expect(s).toContain('[data-fx="on"]');
    expect(css).toMatch(/var\(--wf-soft\)/);
    expect(css).toMatch(/var\(--wf-soft-p\)/);
  });
});

describe("Winter Forest: glass and selected section", () => {
  it("glass colour in CSS matches WINTER_SCENE (which the contrast test uses)", () => {
    for (const mood of WINTER_MOODS)
      for (const mode of ["dark", "light"] as const) {
        const [c, o] = WINTER_SCENE[mood][mode].glass;
        const line = raw.split("\n").find((l) => l.includes(`= WINTER_SCENE.${mood}.${mode}.glass`));
        expect(line, `${mood}/${mode}`).toBeTruthy();
        expect(line).toContain(`--wf-glass: ${rgba(c, o)}`);
      }
  });

  // The dense dialog glass `:is(.modal, .auth-card)` (specificity 0,2,0) must not be overridden by the rule for nested
  // cards `.raised:not(.popover)` (0,3,0): the dialogs would become almost transparent.
  it("nested .raised card fill does not affect dialogs or the login card (dense glass stays)", () => {
    const raisedPaint = rules(css)
      .flatMap(([sel, body]) => split(sel).map((s) => [s, body] as const))
      .filter(([s, body]) => /\.raised\b/.test(s) && /(^|;)\s*background\s*:/.test(body));
    expect(raisedPaint.length).toBeGreaterThan(0);
    for (const [s] of raisedPaint) {
      if (/\.popover/.test(s) && !/:not\([^)]*\.popover/.test(s)) continue; // rule specifically for menus
      expect(s, s).toMatch(/:not\([^)]*\.modal/);
      expect(s, s).toMatch(/:not\([^)]*\.auth-card/);
    }
  });

  it("selected section by mood: pill (Fog), side stripe (Frost), glowing dot (Dusk)", () => {
    expect(css).toMatch(
      /\[data-style="winter"\] \.side \.nav-item\[aria-current="page"\] \{[^}]*background: var\(--accent-btn\)/,
    );
    expect(css).toMatch(
      /\[data-mood="frost"\] \.side \.nav-item\[aria-current="page"\]::before \{[^}]*inset-inline-start/,
    );
    expect(css).toMatch(
      /\[data-mood="dusk"\] \.side \.nav-item\[aria-current="page"\]::after \{[^}]*border-radius: 50%/,
    );
  });

  it("on phone the touch target is at least 48 px and the pill is 40 px on a separate layer", () => {
    const phone = css.slice(css.indexOf("@media (max-width: 640px)"));
    expect(phone).toMatch(/\.nav-item::before \{[^}]*width: 40px; height: 40px/);
    expect(phone).not.toMatch(/\.nav-item \{[^}]*(min-)?height: (\d|[1-3]\d|4[0-7])px/);
  });
});

describe("Winter Forest: forest images", () => {
  it("are identical across runs (no randomness)", () => {
    for (const mood of WINTER_MOODS) {
      expect(forest(mood, "dark", 1600, 1000)).toBe(forest(mood, "dark", 1600, 1000));
      expect(mist(mood, "light")).toBe(mist(mood, "light"));
    }
    expect(winterArtCss("dusk", "light")).toBe(winterArtCss("dusk", "light"));
  });

  it("Fog and Dusk have trunks, Frost has firs and birches; the moon is only in Dusk", () => {
    const fog = forest("fog", "dark", ...FOREST_SIZE.desk),
      dusk = forest("dusk", "dark", ...FOREST_SIZE.desk);
    expect(dusk.length).toBeGreaterThan(1000);
    expect(forest("frost", "dark", ...FOREST_SIZE.desk)).not.toBe(fog);
    expect(dusk).toContain(WINTER_SCENE.dusk.dark.moon![0]);
    expect(fog).not.toContain(WINTER_SCENE.dusk.dark.moon![0]);
  });

  it("every image variable used by CSS exists in the images", () => {
    const used = new Set([...css.matchAll(/var\((--wf-(?:bg|near|soft|mist)(?:-p)?)\)/g)].map((m) => m[1]));
    const art = winterArtCss("fog", "dark");
    for (const v of used) expect(art, v).toContain(`${v}:`);
  });

  it("near trees are a separate layer without snow or background (fog drifts beneath)", () => {
    const near = forest("fog", "dark", ...FOREST_SIZE.desk, "near");
    expect(near.length).toBeLessThan(forest("fog", "dark", ...FOREST_SIZE.desk).length);
  });
});

describe("Winter Forest: font", () => {
  it("Inter is bundled with Cyrillic and Latin, weights 300–600", () => {
    for (const w of [300, 400, 500, 600])
      for (const sub of ["cyrillic", "latin"]) expect(fonts).toContain(`@fontsource/inter/${sub}-${w}.css`);
  });
});
