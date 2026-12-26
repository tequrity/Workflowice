// Demon Hunter: style rules do not affect other styles; motion uses only transform and opacity (for WebKitGTK) and only
// with effects enabled; the drawings are the same every time and every picture the CSS asks for exists.
import { readdirSync, readFileSync, statSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { TRIUMPH_MS } from "../components/ThemeFx";
import { hunterArtCss } from "./hunterArt";

const raw = readFileSync(`${process.cwd()}/src/theme/hunter.css`, "utf8");
const css = raw.replace(/\/\*[\s\S]*?\*\//g, "");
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

describe("Demon Hunter: style scope", () => {
  it('every rule is scoped under [data-style="hunter"]', () => {
    const bad = rules(css)
      .flatMap(([sel]) => split(sel))
      .filter((s) => !/^\[data-style="hunter"\]/.test(s));
    expect(bad).toEqual([]);
  });

  it("pseudo-elements are not hidden inside :is(), otherwise the browser drops the whole rule", () => {
    expect(css).not.toMatch(/:is\([^)]*::/);
  });

  it("the style is imported in main.tsx", () => {
    expect(main).toContain('import "./theme/hunter.css"');
  });
});

describe("Demon Hunter: motion", () => {
  it("keyframes animate only transform and opacity", () => {
    const frames = css.match(/@keyframes[^{]+\{([^{}]*\{[^{}]*\})*\s*\}/g) ?? [];
    expect(frames.length).toBeGreaterThan(5);
    for (const frame of frames)
      for (const [, body] of frame.matchAll(/\{([^{}]*)\}/g))
        for (const [, prop] of body.matchAll(/([a-z-]+)\s*:/g)) expect(["transform", "opacity"]).toContain(prop);
  });

  it("every animation runs only with effects on, and every one has its keyframes", () => {
    const animated = rules(css).filter(([, body]) => /(^|[;\s])animation:/.test(body));
    expect(animated.length).toBeGreaterThan(8);
    for (const [sel, body] of animated) {
      expect(sel).toContain('[data-fx="on"]');
      const name = body.match(/animation:\s*([a-z-]+)/)![1];
      expect(css).toContain(`@keyframes ${name} `);
    }
  });
});

describe("Demon Hunter: what is chosen", () => {
  it("is a forged plate with fire and embers, which nobody has to click through", () => {
    const layers = rules(css).filter(([sel]) =>
      /\[aria-(current|pressed)[^:]*(:not\([^)]*\))?::(before|after)/.test(sel),
    );
    const drawn = layers.filter(([, body]) => body.includes("content:"));
    expect(drawn.length).toBe(2);
    for (const [, body] of drawn) expect(body).toContain("pointer-events: none");
    expect(css).toContain("animation: dh-flame");
    expect(css).toContain("animation: dh-sparks");
  });
});

describe("Demon Hunter: drawings and pictures", () => {
  it.each(["dark", "light"] as const)("%s: the drawings the style uses exist and are the same every time", (mode) => {
    const art = hunterArtCss(mode);
    expect(hunterArtCss(mode)).toBe(art);
    for (const name of ["--dh-mark-sm", "--dh-cracks"]) {
      expect(css).toContain(`var(${name})`);
      expect(art).toContain(`${name}:url(`);
    }
  });

  it("each drawing is valid SVG", () => {
    const uris = [...hunterArtCss("dark").matchAll(/url\("data:image\/svg\+xml,([^"]+)"\)/g)];
    expect(uris.length).toBe(2);
    for (const [, body] of uris) {
      const doc = new DOMParser().parseFromString(decodeURIComponent(body), "image/svg+xml");
      expect(doc.querySelector("parsererror")).toBeNull();
      expect(body).not.toContain("NaN");
    }
  });

  it("every picture in ./hunter is used and every used one exists; together they stay small", () => {
    const dir = `${process.cwd()}/src/theme/hunter`;
    const used = new Set([...css.matchAll(/url\("\.\/hunter\/([^"]+)"\)/g)].map((m) => m[1]));
    expect([...used].sort()).toEqual(readdirSync(dir).sort());
    const bytes = [...used].reduce((sum, f) => sum + statSync(`${dir}/${f}`).size, 0);
    expect(bytes).toBeLessThan(300_000);
  });

  it("light has its own landscape and its own bronze", () => {
    const light = css.match(/\[data-mode="light"\] \{([^}]*)\}/)![1];
    for (const name of ["land", "near", "rays", "panel", "card", "side", "bar"])
      expect(light).toMatch(new RegExp(`--dh-${name}: url\\("\\./hunter/${name}-light\\.webp"\\)`));
  });

  it("the great inscription never takes clicks and lasts as long as the component keeps it", () => {
    const [, body] = rules(css).find(([sel]) => sel.endsWith(".dh-triumph"))!;
    expect(body).toContain("pointer-events: none");
    expect(css).toContain(`animation: dh-triumph ${TRIUMPH_MS / 1000}s`);
  });
});
