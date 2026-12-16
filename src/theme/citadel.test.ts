// Ice Citadel: the style's rules do not affect other styles, motion uses only transform and opacity (cheap in
// WebKitGTK) and only with effects enabled; frost only in corners and under content; fonts are bundled with Cyrillic;
// artwork is identical every time; the aurora in artwork is no brighter than the contrast test assumes.
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { CURTAIN_STOPS, citadelArtCss, crack, curtain, frost, icicles, rose, shard, tracery, wolf } from "./citadelArt";
import { CITADEL_FIXED, CITADEL_ICE, contrastRatio } from "./tokens";

const css = readFileSync(`${process.cwd()}/src/theme/citadel.css`, "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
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
/** Top-level rules and rules inside @media: [selector, body]. */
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
const rule = (sel: string) => rules(css).find(([s]) => s === sel)?.[1] ?? "";

describe("Ice Citadel: style boundaries", () => {
  it('every rule is scoped under [data-style="citadel"]', () => {
    const bad = rules(css)
      .flatMap(([sel]) => split(sel))
      .filter((s) => !/^(:root)?\[data-style="citadel"\]/.test(s));
    expect(bad).toEqual([]);
  });

  it("pseudo-elements are not inside :is(), otherwise the browser drops the whole rule", () => {
    expect(css).not.toMatch(/:is\([^)]*::/);
  });

  it("keyframes animate only transform and opacity", () => {
    const frames = [...css.matchAll(/@keyframes\s+([\w-]+)\s*\{((?:[^{}]*\{[^{}]*\})*)\s*\}/g)];
    expect(frames.length).toBeGreaterThanOrEqual(15);
    for (const [, name, body] of frames) {
      const props = [...body.matchAll(/([\w-]+)\s*:/g)].map((m) => m[1]);
      expect(
        props.every((p) => p === "transform" || p === "opacity"),
        name,
      ).toBe(true);
    }
  });

  it("animations run only with effects enabled (data-fx=on): 'Reduce motion' and strength 0 remove them", () => {
    const animated = rules(css).filter(([, body]) => /(^|;)\s*animation\s*:(?!\s*none)/.test(body));
    expect(animated.length).toBeGreaterThan(15);
    for (const [sel] of animated) for (const s of split(sel)) expect(s, s).toContain('[data-fx="on"]');
  });

  it("transitions use only transform and opacity; without window focus or effects the frost does not move", () => {
    let n = 0;
    for (const [sel, body] of rules(css)) {
      const t = /(^|;)\s*transition\s*:([^;]*)/.exec(body);
      if (!t) continue;
      n++;
      if (t[2].trim() === "none") continue;
      for (const part of split(t[2]))
        expect(["transform", "opacity"], `${sel}: ${part}`).toContain(part.trim().split(/\s+/)[0]);
    }
    expect(n).toBeGreaterThan(0);
    const still = rules(css).find(([sel]) => sel.includes('[data-active="0"]') && sel.includes('[data-fx="off"]'));
    expect(still?.[1]).toMatch(/transition:\s*none/);
  });

  it("unfocused window: the crack and flashes do not freeze visible, their animation is removed", () => {
    const off = rules(css).find(([sel]) => sel.includes('[data-active="0"]') && sel.includes(".btn.primary::before"));
    expect(off?.[0]).toMatch(/btn\.primary::after.*toast::before/s);
    expect(off?.[1]).toMatch(/animation:\s*none\s*!important/);
  });

  it("aurora curtains and snow move only via transform (pre-built layers, will-change) and without CSS blur", () => {
    expect(rule('[data-style="citadel"] .theme-fx .ic-aurora > i')).toMatch(/will-change:\s*transform/);
    expect(rule('[data-style="citadel"] .theme-fx .ic-snow > i')).toMatch(/will-change:\s*transform/);
    expect(css).not.toMatch(/backdrop-filter|filter:\s*blur/);
  });

  it("the 'Northern lights' and 'Frost' toggles hide their layers (data-aurora / data-frost root attributes)", () => {
    expect(
      rules(css).some(
        ([sel, body]) =>
          sel.includes('[data-aurora="off"]') && sel.includes(".topbar-fx") && /display:\s*none/.test(body),
      ),
    ).toBe(true);
    expect(
      rules(css).some(
        ([sel, body]) => sel.includes('[data-frost="off"]') && sel.includes("::before") && /display:\s*none/.test(body),
      ),
    ).toBe(true);
  });
});

describe("Ice Citadel: frost does not cover content", () => {
  const base =
    rules(css).find(
      ([sel]) => sel.endsWith(".right > *)::before") && sel.includes(":is(.side, .topbar, .flow-channels"),
    )?.[1] ?? "";

  it("under card content: z-index −1 in its own stacking context (isolation), no pointer events", () => {
    expect(base).toMatch(/z-index:\s*-1/);
    expect(base).toMatch(/pointer-events:\s*none/);
    expect(rule('[data-style="citadel"] :is(.side, .topbar, .flow-channels, .right > *)')).toMatch(
      /isolation:\s*isolate/,
    );
  });

  it("corner only: a square no larger than 220 px, resting opacity at most 0.6", () => {
    const sizes = [...css.matchAll(/--ic-fs:\s*(\d+)px/g)].map((m) => +m[1]);
    expect(sizes.length).toBeGreaterThanOrEqual(5);
    expect(Math.max(...sizes)).toBeLessThanOrEqual(220);
    for (const m of css.matchAll(/--ic-frost-a:\s*([\d.]+)/g)) expect(+m[1]).toBeLessThanOrEqual(0.6);
  });

  it("recedes under hover and focus (opacity 0)", () => {
    const away = rules(css).find(([sel]) => sel.includes(":is(:hover, :focus-within)::before"));
    expect(away?.[1]).toMatch(/opacity:\s*0/);
  });
});

describe("Ice Citadel: fonts", () => {
  it.each(["forum", "ysabeau-office", "ibm-plex-mono"])("%s is bundled with Cyrillic and Latin", (pkg) => {
    expect(fonts).toMatch(new RegExp(`@fontsource/${pkg}/cyrillic-[\\w-]+\\.css`));
    expect(fonts).toMatch(new RegExp(`@fontsource/${pkg}/latin-[\\w-]+\\.css`));
  });
});

describe("Ice Citadel: artwork", () => {
  it("identical between runs (no randomness)", () => {
    expect(citadelArtCss()).toBe(citadelArtCss());
    expect(frost("#ffffff")).toBe(frost("#ffffff"));
    expect(crack()).toBe(crack());
    expect(icicles()).toBe(icicles());
    expect(tracery(false, false)).not.toBe(tracery(true, false));
  });

  it("silver and ice follow the theme, gems follow the user's accent", () => {
    expect(citadelArtCss("dark", "#5fe3d4")).not.toBe(citadelArtCss("light", "#5fe3d4"));
    expect(citadelArtCss("dark", "#72f2ad")).toContain(encodeURIComponent("#72f2ad"));
  });

  it('all style variables are under [data-style="citadel"]', () => {
    const art = citadelArtCss();
    expect(art.startsWith(':root[data-style="citadel"]{')).toBe(true);
    for (const v of [
      "--ic-trc-tl",
      "--ic-trc-br",
      "--ic-flake",
      "--ic-div",
      "--ic-key",
      "--ic-logo",
      "--ic-shard",
      "--ic-wolf",
      "--ic-frost",
      "--ic-crack",
      "--ic-rose",
      "--ic-icicles",
      "--ic-cur1",
      "--ic-cur2",
      "--ic-cur3",
      "--ic-tex",
      "--ic-inc",
    ])
      expect(art).toContain(`${v}:`);
    for (const v of art.match(/var\(--ic-[\w-]+\)/g) ?? []) expect(art).not.toContain(v);
  });

  // Styles don't share emblems: the lancet window belongs to Cathedral, while Citadel marks the selected section with a
  // wolf and the page with an ice crystal.
  it("selected section is a wolf, page emblem is an ice crystal, no Cathedral window", () => {
    expect(css).not.toContain("--ic-lancet");
    expect(citadelArtCss()).not.toContain("--ic-lancet");
    const marker = css.match(/\.side \.nav-item\[aria-current="page"\]::before\s*\{[^}]*\}/)?.[0] ?? "";
    expect(marker).toContain("var(--ic-wolf)");
    const emb = css.match(/\.topbar-fx > \.emb\s*\{[^}]*\}/)?.[0] ?? "";
    expect(emb).toContain("var(--ic-shard)");
  });

  it("the wolf's eyes are accent-coloured, nothing on the forehead; the drawing is identical every time", () => {
    const w = wolf("dark", "#72f2ad");
    expect(w.match(/fill="#72f2ad"/g)).toHaveLength(2);
    expect(w).toBe(wolf("dark", "#72f2ad"));
    expect(wolf("light", "#72f2ad")).not.toBe(w);
    expect(shard("dark", "#72f2ad")).toContain("#72f2ad");
  });

  it("every artwork variable used by CSS exists in the artwork", () => {
    const art = citadelArtCss();
    const own = new Set([...css.matchAll(/(--ic-[\w-]+)\s*:/g)].map((m) => m[1]));
    for (const [, v] of css.matchAll(/var\((--ic-[\w-]+)/g)) expect(own.has(v) || art.includes(`${v}:`), v).toBe(true);
  });

  it("the rose and crack are single-colour masks (CSS supplies the colour: accent and theme)", () => {
    for (const s of [rose(), crack()]) expect(s.match(/#[0-9a-f]{3,6}\b/gi) ?? []).toEqual([]);
  });

  it("aurora curtains are no brighter than the contrast test assumes (CITADEL_ICE)", () => {
    for (const mode of ["dark", "light"] as const)
      CURTAIN_STOPS[mode].forEach((stops, i) => {
        const [peak, alpha] = CITADEL_ICE[mode].curtains[i];
        expect(Math.max(...stops.map(([, , a]) => a)), `${mode} ${i}`).toBeLessThanOrEqual(alpha);
        // The lightest curtain colour is no lighter than the one in the contrast test.
        const lum = (c: string) => contrastRatio(c, "#000000");
        for (const [, c] of stops) expect(lum(c), `${mode} ${i} ${c}`).toBeLessThanOrEqual(lum(peak) + 1e-9);
        expect(curtain(i as 0 | 1 | 2, mode)).toContain('preserveAspectRatio="none"');
      });
    // The maximum layer opacity (ic-fadeA/B keyframes at Glow = 1) stays within curtainMax.
    const fades =
      [...css.matchAll(/@keyframes ic-fade[AB][^}]*\}[^}]*\}/g)].map((m) => m[0]).join("") +
      rules(css)
        .filter(([sel]) => sel.includes(".ic-aurora > "))
        .map(([, b]) => b)
        .join("");
    const caps = [...fades.matchAll(/opacity:\s*calc\(([\d.]+)\s*\+\s*([\d.]+)\s*\*\s*var\(--glow\)\)/g)];
    expect(caps.length).toBeGreaterThanOrEqual(5);
    for (const m of caps) expect(+m[1] + +m[2]).toBeLessThanOrEqual(CITADEL_ICE.dark.curtainMax + 1e-9);
  });

  it("fixed colours in CSS match those checked by the contrast test", () => {
    const dark = rule('[data-style="citadel"]'),
      light = rule('[data-style="citadel"][data-mode="light"]');
    expect(dark).toContain(`--ic-ember: ${CITADEL_FIXED.ember.dark}`);
    expect(light).toContain(`--ic-ember: ${CITADEL_FIXED.ember.light}`);
    expect(dark).toContain(`--ic-violet: ${CITADEL_FIXED.violet.dark}`);
    expect(light).toContain(`--ic-violet: ${CITADEL_FIXED.violet.light}`);
    const [c, a] = CITADEL_ICE.dark.pane;
    const rgb = [1, 3, 5].map((k) => parseInt(c.slice(k, k + 2), 16)).join(", ");
    expect(dark).toContain(`rgba(${rgb}, ${a}) 0`);
  });
});
