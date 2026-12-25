import {
  ACCENTS,
  CITADEL_FIXED,
  CITADEL_ICE,
  DEFAULT_APPEARANCE,
  GRIMOIRE_FIXED,
  GRIMOIRE_VELLUM,
  mix,
  PALETTES,
  STYLES,
  STYLE_ACCENTS,
  STYLE_DEFAULTS,
  STYLE_KNOBS,
  THEMED,
  WINTER_MOODS,
  WINTER_PALETTES,
  WINTER_SCENE,
  applyAppearance,
  computeVars,
  citadelSurfaces,
  contrastRatio,
  defaultTuning,
  msToMoodChange,
  normalizeAppearance,
  resolveMode,
  switchStyle,
  winterMood,
  winterSurfaces,
} from "./tokens";

describe("theme tokens", () => {
  it("the system picks the theme when 'follow system' is chosen", () => {
    expect(resolveMode("system", true)).toBe("dark");
    expect(resolveMode("light", true)).toBe("light");
  });

  it.each(STYLES)("style %s: text is readable in both themes at default contrast (≥ 7:1)", (style) => {
    for (const dark of [false, true]) {
      const v = computeVars({ ...DEFAULT_APPEARANCE, style, theme: dark ? "dark" : "light" }, false);
      expect(contrastRatio(v["--ink"], v["--base"])).toBeGreaterThanOrEqual(7);
      expect(contrastRatio(v["--muted"], v["--base"])).toBeGreaterThanOrEqual(3);
    }
  });

  it("the number on the Flow badge is readable in every style, theme and with any second accent (≥ 4.5:1)", () => {
    const accents = STYLES.map((s) => STYLE_DEFAULTS[s]?.accent2 ?? DEFAULT_APPEARANCE.accent2);
    for (const style of STYLES)
      for (const theme of ["light", "dark"] as const)
        for (const accent2 of [...accents, "#777777", "#7a7a7a", "#2040c0", "#ffffff"]) {
          const v = computeVars({ ...DEFAULT_APPEARANCE, style, theme, accent2 }, false);
          expect(contrastRatio(v["--warn-ink"], v["--warn"])).toBeGreaterThanOrEqual(4.5);
          expect(contrastRatio(v["--accent2-ink"], v["--accent2"])).toBeGreaterThanOrEqual(4.5);
          // Winter Forest writes the number in the background colour on the text colour.
          expect(contrastRatio(v["--base"], v["--ink"])).toBeGreaterThanOrEqual(4.5);
        }
    expect(contrastRatio("#2a1300", CITADEL_FIXED.ember.dark)).toBeGreaterThanOrEqual(4.5);
    expect(contrastRatio("#ffffff", CITADEL_FIXED.ember.light)).toBeGreaterThanOrEqual(4.5);
  });

  it("the lowest contrast stays readable (≥ 4.5:1)", () => {
    for (const style of STYLES) {
      expect(PALETTES[style]).toBeDefined();
      const v = computeVars({ ...DEFAULT_APPEARANCE, style, contrast: 0, theme: "light" }, false);
      expect(contrastRatio(v["--ink"], v["--base"])).toBeGreaterThanOrEqual(4.5);
    }
  });

  it("text on the accent button has enough contrast for every accent", () => {
    for (const accent of ACCENTS) {
      const v = computeVars({ ...DEFAULT_APPEARANCE, accent }, false);
      expect(contrastRatio(v["--accent-ink"], accent)).toBeGreaterThanOrEqual(3);
    }
  });

  it("shadow depth and font size are clamped to safe bounds", () => {
    const v = computeVars({ ...DEFAULT_APPEARANCE, depth: 9, fontSize: 80 }, false);
    expect(v["--depth"]).toBe("2");
    expect(v["--font-size"]).toBe("22px");
  });

  it("corrupted settings are replaced with defaults", () => {
    const a = normalizeAppearance({ style: "zzz", accent: "red", depth: 1.5 });
    expect(a.style).toBe("a");
    expect(a.accent).toBe(DEFAULT_APPEARANCE.accent);
    expect(a.depth).toBe(1.5);
  });

  it.each(["cyber", "diesel", "matrix", "glass", "cathedral"] as const)(
    "%s: a bright accent used for text in the light theme is darkened until readable (≥ 3:1)",
    (style) => {
      for (const accent of STYLE_ACCENTS[style]!) {
        const v = computeVars({ ...DEFAULT_APPEARANCE, style, theme: "light", accent }, false);
        expect(contrastRatio(v["--accent-text"], v["--base"])).toBeGreaterThanOrEqual(3);
        expect(contrastRatio(v["--accent"], v["--base"])).toBeGreaterThanOrEqual(3);
        expect(v["--neon"]).toBe(accent);
      }
    },
  );

  it("Cybermorph has its own fonts, but a user-chosen font takes precedence", () => {
    expect(computeVars({ ...DEFAULT_APPEARANCE, style: "cyber" }, false)["--font-family"]).toContain("Exo 2");
    expect(
      computeVars({ ...DEFAULT_APPEARANCE, style: "cyber", fontFamily: "Ubuntu" }, false)["--font-family"],
    ).toMatch(/^"Ubuntu"/);
    expect(STYLE_DEFAULTS.cyber?.accent).toBe("#00e5ff");
  });

  it("effect and glow strength are clamped to 0–1", () => {
    const v = computeVars({ ...DEFAULT_APPEARANCE, effects: 5, glow: -1 }, false);
    expect(v["--fx"]).toBe("1");
    expect(v["--glow"]).toBe("0");
  });

  it("effects turn on only for a themed style, without reduced motion and with strength > 0", () => {
    const root = document.createElement("div");
    applyAppearance({ ...DEFAULT_APPEARANCE, style: "cyber" }, false, root);
    expect(root.dataset.fx).toBe("on");
    applyAppearance({ ...DEFAULT_APPEARANCE, style: "cyber", reduceMotion: true }, false, root);
    expect(root.dataset.fx).toBe("off");
    applyAppearance({ ...DEFAULT_APPEARANCE, style: "cyber", effects: 0 }, false, root);
    expect(root.dataset.fx).toBe("off");
    applyAppearance({ ...DEFAULT_APPEARANCE, style: "a" }, false, root);
    expect(root.dataset.fx).toBe("off");
  });

  it("settings from a previous version are filled in with new defaults (cursor, second accent, effects)", () => {
    const a = normalizeAppearance({ style: "b", accent: "#5b5ff0" });
    expect(a).toMatchObject({
      style: "b",
      cursor: "block",
      cursorBlink: false,
      accent2: DEFAULT_APPEARANCE.accent2,
      effects: DEFAULT_APPEARANCE.effects,
    });
    const bad = normalizeAppearance({ cursor: "fancy", accent2: "x", cursorBlink: "yes" });
    expect(bad).toMatchObject({ cursor: "block", accent2: DEFAULT_APPEARANCE.accent2, cursorBlink: false });
    expect(normalizeAppearance({ cursor: "underline" }).cursor).toBe("underline");
  });
});

describe("terminal in themed styles", () => {
  it("in Diesel and Matrix the 'screen' is dark in both themes and its text is readable (≥ 7:1)", () => {
    for (const style of ["diesel", "matrix"] as const) {
      for (const theme of ["light", "dark"] as const) {
        const v = computeVars({ ...DEFAULT_APPEARANCE, style, theme }, false);
        expect(contrastRatio(v["--term-ink"], v["--term-bg"])).toBeGreaterThanOrEqual(7);
        expect(contrastRatio(v["--term-bg"], "#000000")).toBeLessThan(1.5);
      }
    }
  });
  it("in other styles the terminal looks like a card", () => {
    const v = computeVars({ ...DEFAULT_APPEARANCE, style: "a" }, false);
    expect(v["--term-bg"]).toBe(v["--card"]);
  });
});

describe("applyAppearance without transitions", () => {
  it("transitions are disabled while the theme changes and restored afterwards; no change means no marker", async () => {
    const root = document.createElement("div");
    applyAppearance(DEFAULT_APPEARANCE, false, root);
    expect(root.dataset.switching).toBe("1");
    await new Promise((r) => setTimeout(r, 120));
    expect(root.dataset.switching).toBeUndefined();
    applyAppearance(DEFAULT_APPEARANCE, false, root);
    expect(root.dataset.switching).toBeUndefined();
    applyAppearance({ ...DEFAULT_APPEARANCE, theme: "dark" }, false, root);
    expect(root.dataset.switching).toBe("1");
  });
});

describe("applyAppearance without redundant work", () => {
  it("applying the same theme twice rewrites nothing, even quoted fonts the browser normalizes", async () => {
    const root = document.createElement("div");
    const a = normalizeAppearance({ ...DEFAULT_APPEARANCE, style: "matrix", theme: "dark" });
    applyAppearance(a, false, root);
    await new Promise((r) => setTimeout(r, 120));
    // The browser returns the font name with double quotes instead of single ones.
    for (let i = 0; i < root.style.length; i++) {
      const k = root.style[i];
      const v = root.style.getPropertyValue(k);
      if (v.includes("'")) root.style.setProperty(k, v.replaceAll("'", '"'));
    }
    const writes: string[] = [];
    const set = root.style.setProperty.bind(root.style);
    root.style.setProperty = (k: string, v: string | null) => {
      writes.push(k);
      set(k, v);
    };
    applyAppearance(a, false, root);
    expect(writes).toEqual([]);
    expect(root.dataset.switching).toBeUndefined();
  });
});

describe("theme-change marker under rapid changes", () => {
  it("a new change cancels the previous countdown, so the marker is not removed mid-change", () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "requestAnimationFrame", "cancelAnimationFrame"] });
    try {
      const root = document.createElement("div");
      applyAppearance({ ...DEFAULT_APPEARANCE, theme: "dark" }, false, root);
      vi.advanceTimersByTime(16);
      applyAppearance({ ...DEFAULT_APPEARANCE, theme: "light" }, false, root);
      vi.advanceTimersByTime(20);
      expect(root.dataset.switching).toBe("1");
      vi.advanceTimersByTime(60);
      expect(root.dataset.switching).toBeUndefined();
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("Colour contrast", () => {
  it("the yellow warning is readable in the light theme of every regular style (≥ 4.5:1)", () => {
    for (const style of STYLES) {
      const v = computeVars({ ...DEFAULT_APPEARANCE, style, theme: "light" }, false);
      expect(contrastRatio(v["--warn"], v["--base"]), style).toBeGreaterThanOrEqual(4.5);
    }
  });
  it("themed to regular style resets accents to defaults; between regular styles a custom accent is kept", () => {
    const glass = { ...DEFAULT_APPEARANCE, style: "glass" as const, accent: "#ff9bb3" };
    expect(switchStyle(glass, "a")).toMatchObject({
      style: "a",
      accent: DEFAULT_APPEARANCE.accent,
      accent2: DEFAULT_APPEARANCE.accent2,
    });
    const mine = { ...DEFAULT_APPEARANCE, accent: "#0e9384" };
    expect(switchStyle(mine, "b").accent).toBe("#0e9384");
    expect(switchStyle(mine, "cyber")).toMatchObject(STYLE_DEFAULTS.cyber!);
    expect(switchStyle(glass, "glass")).toBe(glass);
  });

  it("status badges (done, skipped, running) are readable in both themes of every style with any accent (≥ 4.5:1)", () => {
    // As in styles.css: text is the status colour mixed half-and-half with --ink, background is 14–18 % of the colour
    // over --base.
    for (const style of STYLES)
      for (const theme of ["dark", "light"] as const)
        for (const accent of ACCENTS) {
          const v = computeVars({ ...DEFAULT_APPEARANCE, style, theme, accent }, false);
          const on = (c: string, bg: number) => contrastRatio(mix(c, v["--ink"], 0.5), mix(v["--base"], c, bg));
          expect(on(v["--ok"], 0.16), `${style} ${theme} ok`).toBeGreaterThanOrEqual(4.5);
          expect(on(v["--danger"], 0.14), `${style} ${theme} danger`).toBeGreaterThanOrEqual(4.5);
          expect(on(v["--accent"], 0.18), `${style} ${theme} ${accent}`).toBeGreaterThanOrEqual(4.5);
        }
  });
});

describe("Cathedral", () => {
  it("themed style with its own fonts: Cormorant SC for headings, Alegreya for body text", () => {
    expect(THEMED.has("cathedral")).toBe(true);
    const v = computeVars({ ...DEFAULT_APPEARANCE, style: "cathedral" }, false);
    expect(v["--font-head"]).toContain("Cormorant SC");
    expect(v["--font-family"]).toContain("Alegreya");
  });

  it.each(["light", "dark"] as const)(
    "%s: text, muted text, terminal and accents are readable with every Cathedral accent",
    (theme) => {
      for (const accent of STYLE_ACCENTS.cathedral!)
        for (const contrast of [0, 0.75, 1]) {
          const v = computeVars({ ...DEFAULT_APPEARANCE, style: "cathedral", theme, accent, contrast }, false);
          expect(contrastRatio(v["--ink"], v["--base"]), `${theme} ${accent} ink`).toBeGreaterThanOrEqual(4.5);
          expect(contrastRatio(v["--ink"], v["--card"]), `${theme} ${accent} ink/card`).toBeGreaterThanOrEqual(4.5);
          expect(contrastRatio(v["--term-ink"], v["--term-bg"]), `${theme} term`).toBeGreaterThanOrEqual(7);
          expect(contrastRatio(v["--accent-text"], v["--base"]), `${theme} ${accent} accent`).toBeGreaterThanOrEqual(3);
          // Text on stained glass (button, segment, "Running"): both on the light centre and the deep edge.
          expect(contrastRatio(v["--neon-ink"], v["--neon"]), `${theme} ${accent} on glass`).toBeGreaterThanOrEqual(3);
          expect(
            contrastRatio(v["--neon-ink"], v["--accent-dark"]),
            `${theme} ${accent} on deep glass`,
          ).toBeGreaterThanOrEqual(4.5);
        }
    },
  );

  it("has texture, particle and fog controls; Heraldic only texture; Grimoire texture, dust motes and candle; other styles none", () => {
    expect(STYLE_KNOBS.cathedral).toEqual(["texture", "particles", "fog"]);
    expect(STYLE_KNOBS.heraldic).toEqual(["texture"]);
    expect(STYLE_KNOBS.grimoire).toEqual(["texture", "particles", "candle"]);
    expect(STYLE_KNOBS.citadel).toEqual(["texture", "particles", "aurora", "frost"]);
    expect(STYLE_KNOBS.winter).toEqual(["mood", "fog", "particles"]);
    expect(STYLE_KNOBS.hunter).toEqual(["texture", "particles", "fog", "candle", "triumph"]);
    for (const s of STYLES.filter(
      (x) => !["cathedral", "heraldic", "grimoire", "citadel", "winter", "hunter"].includes(x),
    ))
      expect(STYLE_KNOBS[s]).toBeUndefined();
    expect(computeVars({ ...DEFAULT_APPEARANCE, texture: 3 }, false)["--texture"]).toBe("1");
  });
});

describe("Heraldic", () => {
  const PRESETS = STYLE_ACCENTS.heraldic!;
  it("themed style with its own fonts: Cormorant SC for headings, Ysabeau Office for body text, Cormorant Garamond for digits", () => {
    expect(THEMED.has("heraldic")).toBe(true);
    const v = computeVars({ ...DEFAULT_APPEARANCE, style: "heraldic" }, false);
    expect(v["--font-head"]).toContain("Cormorant SC");
    expect(v["--font-family"]).toContain("Ysabeau Office");
    expect(v["--font-num"]).toContain("Cormorant Garamond");
    expect(v["--font-mono"]).toContain("JetBrains Mono");
    // In other styles digits use the body font.
    expect(computeVars({ ...DEFAULT_APPEARANCE, style: "a" }, false)["--font-num"]).toBe("inherit");
  });

  it("preset accents are gold, champagne, silver, rose gold; defaults are gold and a calm glow", () => {
    expect(PRESETS).toEqual(["#c9a75f", "#d8c49a", "#b9c0cc", "#c99a84"]);
    expect(defaultTuning("heraldic")).toMatchObject({ accent: "#c9a75f", glow: 0.35, texture: 0.6 });
  });

  it.each(["light", "dark"] as const)(
    "%s: text, terminal and gold are readable with every preset accent and a custom one",
    (theme) => {
      for (const accent of [...PRESETS, "#ffe9a8", "#8a6a2a"])
        for (const contrast of [0, 0.75, 1]) {
          const v = computeVars({ ...DEFAULT_APPEARANCE, style: "heraldic", theme, accent, contrast }, false);
          expect(contrastRatio(v["--ink"], v["--base"]), `${theme} ${accent} ink`).toBeGreaterThanOrEqual(4.5);
          expect(contrastRatio(v["--ink"], v["--card"]), `${theme} ${accent} ink/card`).toBeGreaterThanOrEqual(4.5);
          expect(contrastRatio(v["--term-ink"], v["--term-bg"]), `${theme} term`).toBeGreaterThanOrEqual(7);
          // Gold timers and titles: ≥ 4.5:1 on both card and background.
          expect(contrastRatio(v["--accent"], v["--base"]), `${theme} ${accent} gold/base`).toBeGreaterThanOrEqual(4.5);
          expect(contrastRatio(v["--accent"], v["--card"]), `${theme} ${accent} gold/card`).toBeGreaterThanOrEqual(4.5);
          // "Done" badge: in dark, bright gold on 22 % accent over the card, in light, bronze on 14 % of the darkened
          // accent (as in heraldic.css).
          const plate = theme === "dark" ? mix(v["--base"], accent, 0.22) : mix(v["--base"], v["--accent"], 0.14);
          expect(contrastRatio(v["--accent-hi"], plate), `${theme} ${accent} badge`).toBeGreaterThanOrEqual(4.5);
          // Dark text on the gold "Start" button (dark theme) and light gold on blue (light theme).
          if (theme === "dark")
            expect(contrastRatio("#12161f", v["--accent"]), `${accent} primary`).toBeGreaterThanOrEqual(4.5);
        }
    },
  );

  it("the light variant darkens gold to bronze rather than grey", () => {
    const v = computeVars({ ...DEFAULT_APPEARANCE, style: "heraldic", theme: "light", accent: "#c9a75f" }, false);
    const [r, g, b] = [1, 3, 5].map((i) => parseInt(v["--accent"].slice(i, i + 2), 16));
    expect(r).toBeGreaterThan(b + 20);
    expect(g).toBeGreaterThan(b);
    // Other styles unchanged (3:1 threshold, darkening towards black).
    const c = computeVars({ ...DEFAULT_APPEARANCE, style: "cathedral", theme: "light", accent: "#ffb347" }, false);
    expect(contrastRatio(c["--accent"], c["--base"])).toBeLessThan(4.5);
  });

  it("switching to Heraldic and back keeps its settings separately", () => {
    let a = switchStyle({ ...DEFAULT_APPEARANCE }, "heraldic");
    expect(a).toMatchObject({ style: "heraldic", accent: "#c9a75f", glow: 0.35, texture: 0.6 });
    a = switchStyle({ ...a, accent: "#b9c0cc", texture: 0.2 }, "cathedral");
    expect(a.accent).toBe("#e0182a");
    expect(switchStyle(a, "heraldic")).toMatchObject({ accent: "#b9c0cc", texture: 0.2 });
  });
});

describe("Grimoire", () => {
  const PRESETS = STYLE_ACCENTS.grimoire!;
  it("themed style with its own fonts: Cormorant Unicase for headings, Spectral for body text, IBM Plex Mono for digits and code", () => {
    expect(THEMED.has("grimoire")).toBe(true);
    const v = computeVars({ ...DEFAULT_APPEARANCE, style: "grimoire" }, false);
    expect(v["--font-head"]).toContain("Cormorant Unicase");
    expect(v["--font-family"]).toContain("Spectral");
    expect(v["--font-num"]).toContain("IBM Plex Mono");
    expect(v["--font-mono"]).toContain("IBM Plex Mono");
  });

  it("preset accents are amethyst, moon silver, blood ruby, patina; defaults are amethyst with candle and dust motes on", () => {
    expect(PRESETS).toEqual(["#a678ff", "#c8cfe0", "#d23b55", "#4fb3a0"]);
    expect(defaultTuning("grimoire")).toMatchObject({
      accent: "#a678ff",
      glow: 0.7,
      texture: 0.7,
      effects: 0.7,
      particles: true,
      candle: true,
    });
  });

  it.each(["light", "dark"] as const)(
    "%s: all text is readable at ≥ 4.5:1 with every preset accent and a custom one, on background, card and parchment",
    (theme) => {
      const vellum = GRIMOIRE_VELLUM[theme];
      for (const accent of [...PRESETS, "#2a1a40", "#f0e8ff", "#ffcc00", "#3355ff"])
        for (const contrast of [0, 0.75, 1]) {
          const v = computeVars({ ...DEFAULT_APPEARANCE, style: "grimoire", theme, accent, contrast }, false);
          const id = `${theme} ${accent} ${contrast}`;
          for (const [name, bg] of [
            ["base", v["--base"]],
            ["card", v["--card"]],
            ["vellum", vellum],
          ] as const) {
            expect(contrastRatio(v["--ink"], bg), `${id} ink/${name}`).toBeGreaterThanOrEqual(4.5);
            // Muted text: at default contrast and above (lowering the Contrast slider is a deliberate user choice).
            if (contrast >= DEFAULT_APPEARANCE.contrast)
              expect(contrastRatio(v["--muted"], bg), `${id} muted/${name}`).toBeGreaterThanOrEqual(4.5);
            // The accent is used for drop caps, links, marks and selected days.
            expect(contrastRatio(v["--accent"], bg), `${id} accent/${name}`).toBeGreaterThanOrEqual(4.5);
            // "Done" / "Not done" use the style's own colours.
            expect(contrastRatio(v["--ok"], bg), `${id} ok/${name}`).toBeGreaterThanOrEqual(4.5);
            expect(contrastRatio(v["--danger"], bg), `${id} danger/${name}`).toBeGreaterThanOrEqual(4.5);
            expect(contrastRatio(GRIMOIRE_FIXED.wait[theme], bg), `${id} wait/${name}`).toBeGreaterThanOrEqual(4.5);
          }
          // "Running": bright accent on 12 % accent over the card.
          expect(
            contrastRatio(v["--accent-hi"], mix(v["--base"], accent, 0.12)),
            `${id} progress`,
          ).toBeGreaterThanOrEqual(4.5);
          // Gem (primary button, seal, selected segment and today) has its own label colour.
          expect(contrastRatio(v["--accent-btn-ink"], v["--accent-btn"]), `${id} gem`).toBeGreaterThanOrEqual(4.5);
          // Timer digits capsule.
          const timer =
            theme === "dark"
              ? [v["--accent-hi"], GRIMOIRE_FIXED.timer.dark.bg]
              : [GRIMOIRE_FIXED.timer.light.ink, GRIMOIRE_FIXED.timer.light.bg];
          expect(contrastRatio(timer[0], timer[1]), `${id} timer`).toBeGreaterThanOrEqual(4.5);
          expect(contrastRatio(v["--term-ink"], v["--term-bg"]), `${id} term`).toBeGreaterThanOrEqual(7);
        }
    },
  );

  it("on dark, a custom dark accent is lightened towards (cold) moon silver rather than ivory", () => {
    const v = computeVars({ ...DEFAULT_APPEARANCE, style: "grimoire", theme: "dark", accent: "#2a1a40" }, false);
    const [r, , b] = [1, 3, 5].map((i) => parseInt(v["--accent"].slice(i, i + 2), 16));
    expect(b).toBeGreaterThan(r);
  });

  it("switching to Grimoire and back keeps its settings, including the candle", () => {
    let a = switchStyle({ ...DEFAULT_APPEARANCE }, "grimoire");
    expect(a).toMatchObject({ style: "grimoire", accent: "#a678ff", candle: true });
    a = switchStyle({ ...a, accent: "#4fb3a0", candle: false, particles: false }, "heraldic");
    expect(a).toMatchObject({ accent: "#c9a75f", candle: true });
    expect(switchStyle(a, "grimoire")).toMatchObject({ accent: "#4fb3a0", candle: false, particles: false });
  });

  it("a corrupted candle value falls back to the default (on)", () => {
    expect(normalizeAppearance({ candle: "так" }).candle).toBe(true);
    expect(normalizeAppearance({ candle: false }).candle).toBe(false);
  });
});

describe("Ice Citadel", () => {
  const PRESETS = STYLE_ACCENTS.citadel!;
  it("themed style with its own fonts: Forum for headings, Ysabeau Office for body text, IBM Plex Mono for digits and code", () => {
    expect(THEMED.has("citadel")).toBe(true);
    const v = computeVars({ ...DEFAULT_APPEARANCE, style: "citadel" }, false);
    expect(v["--font-head"]).toContain("Forum");
    expect(v["--font-family"]).toContain("Ysabeau Office");
    expect(v["--font-num"]).toContain("IBM Plex Mono");
    expect(v["--font-mono"]).toContain("IBM Plex Mono");
  });

  it("preset accents are glacier turquoise, green and violet aurora, platinum; aurora, frost and snow are on by default", () => {
    expect(PRESETS).toEqual(["#5fe3d4", "#72f2ad", "#a891ff", "#d6e3ec"]);
    expect(defaultTuning("citadel")).toMatchObject({
      accent: "#5fe3d4",
      accent2: "#a891ff",
      glow: 0.75,
      particles: true,
      aurora: true,
      frost: true,
    });
  });

  it("the brightest spot under the ice is lighter than the background itself (the aurora is really accounted for)", () => {
    const [pane, title] = citadelSurfaces("dark");
    expect(contrastRatio(pane, "#000000")).toBeGreaterThan(contrastRatio(CITADEL_ICE.dark.sky, "#000000") * 0.9);
    expect(title).toMatch(/^#[0-9a-f]{6}$/);
  });

  it.each(["light", "dark"] as const)(
    "%s: all text is readable at ≥ 4.5:1 over the aurora with every preset accent and a custom one",
    (theme) => {
      const ice = citadelSurfaces(theme);
      for (const accent of [...PRESETS, "#0b2a3a", "#f2fbff", "#ffcc00", "#3355ff"])
        for (const contrast of [0, 0.75, 1]) {
          const v = computeVars({ ...DEFAULT_APPEARANCE, style: "citadel", theme, accent, contrast }, false);
          const id = `${theme} ${accent} ${contrast}`;
          for (const [name, bg] of [
            ["base", v["--base"]],
            ["card", v["--card"]],
            ["ice", ice[0]],
            ["title", ice[1]],
          ] as const) {
            expect(contrastRatio(v["--ink"], bg), `${id} ink/${name}`).toBeGreaterThanOrEqual(4.5);
            if (contrast >= DEFAULT_APPEARANCE.contrast)
              expect(contrastRatio(v["--muted"], bg), `${id} muted/${name}`).toBeGreaterThanOrEqual(4.5);
            expect(contrastRatio(v["--accent"], bg), `${id} accent/${name}`).toBeGreaterThanOrEqual(4.5);
            expect(contrastRatio(v["--ok"], bg), `${id} ok/${name}`).toBeGreaterThanOrEqual(4.5);
            expect(contrastRatio(v["--danger"], bg), `${id} danger/${name}`).toBeGreaterThanOrEqual(4.5);
            for (const k of ["ember", "violet"] as const)
              expect(contrastRatio(CITADEL_FIXED[k][theme], bg), `${id} ${k}/${name}`).toBeGreaterThanOrEqual(4.5);
          }
          // "Running": bright accent on 12 % accent over the background.
          expect(
            contrastRatio(v["--accent-hi"], mix(v["--base"], accent, 0.12)),
            `${id} progress`,
          ).toBeGreaterThanOrEqual(4.5);
          // Gem (primary button, selected segment, today) has its own label colour.
          expect(contrastRatio(v["--accent-btn-ink"], v["--accent-btn"]), `${id} gem`).toBeGreaterThanOrEqual(4.5);
          expect(contrastRatio(v["--term-ink"], v["--term-bg"]), `${id} term`).toBeGreaterThanOrEqual(7);
        }
    },
  );

  it("on light the gem is dark turquoise with a white label; on dark it is light turquoise with a dark one", () => {
    const light = computeVars({ ...DEFAULT_APPEARANCE, style: "citadel", theme: "light", accent: "#5fe3d4" }, false);
    expect(light["--accent-btn-ink"]).toBe("#ffffff");
    const dark = computeVars({ ...DEFAULT_APPEARANCE, style: "citadel", theme: "dark", accent: "#5fe3d4" }, false);
    expect(dark["--accent-btn-ink"]).toBe("#03161b");
    expect(dark["--accent-btn"]).toBe("#5fe3d4");
  });

  it("Grimoire is unchanged: the gem comes from the plain accent, the dark label is ink", () => {
    const v = computeVars({ ...DEFAULT_APPEARANCE, style: "grimoire", theme: "light", accent: "#c8cfe0" }, false);
    expect(v["--accent-btn-ink"]).toBe("#1d1626");
  });

  it("switching to Citadel and back keeps its settings, including aurora and frost", () => {
    let a = switchStyle({ ...DEFAULT_APPEARANCE }, "citadel");
    expect(a).toMatchObject({ style: "citadel", accent: "#5fe3d4", aurora: true, frost: true });
    a = switchStyle({ ...a, accent: "#a891ff", aurora: false, frost: false }, "grimoire");
    expect(a).toMatchObject({ accent: "#a678ff", aurora: true, frost: true });
    expect(switchStyle(a, "citadel")).toMatchObject({ accent: "#a891ff", aurora: false, frost: false });
  });

  it("corrupted aurora and frost values fall back to defaults (on)", () => {
    expect(normalizeAppearance({ aurora: "так", frost: 1 })).toMatchObject({ aurora: true, frost: true });
    expect(normalizeAppearance({ aurora: false, frost: false })).toMatchObject({ aurora: false, frost: false });
    expect(
      normalizeAppearance({ perStyle: { citadel: { aurora: "ні", frost: false } } }).perStyle.citadel,
    ).toMatchObject({ aurora: true, frost: false });
  });

  it("the 'Northern lights' and 'Frost' toggles are root attributes (CSS turns them off without a re-render)", () => {
    const root = document.createElement("div");
    applyAppearance({ ...DEFAULT_APPEARANCE, style: "citadel" }, false, root);
    expect(root.dataset).toMatchObject({ aurora: "on", frost: "on" });
    applyAppearance({ ...DEFAULT_APPEARANCE, style: "citadel", aurora: false, frost: false }, false, root);
    expect(root.dataset).toMatchObject({ aurora: "off", frost: "off" });
  });
});

describe("Winter Forest", () => {
  const PRESETS = STYLE_ACCENTS.winter!;
  it("themed style with Inter for body text and titles, JetBrains Mono for code", () => {
    expect(THEMED.has("winter")).toBe(true);
    const v = computeVars({ ...DEFAULT_APPEARANCE, style: "winter" }, false);
    expect(v["--font-family"]).toContain("Inter");
    expect(v["--font-head"]).toContain("Inter");
    expect(v["--font-mono"]).toContain("JetBrains Mono");
  });

  it("preset accents are frost, cold steel, blue hour, pine; mist and snow are on by default, mood is Fog", () => {
    expect(PRESETS).toEqual(["#e8edf2", "#9fb4c6", "#a9b8e6", "#9cbfae"]);
    expect(defaultTuning("winter")).toMatchObject({ accent: "#e8edf2", glow: 0.3, particles: true, fog: true });
    expect(DEFAULT_APPEARANCE).toMatchObject({ mood: "fog", moodAuto: false });
  });

  it("each mood has its own palette and corner radii: Frost is nearly square", () => {
    const at = (mood: (typeof WINTER_MOODS)[number]) =>
      computeVars({ ...DEFAULT_APPEARANCE, style: "winter", theme: "dark", mood }, false);
    expect(at("fog")["--base"]).not.toBe(at("dusk")["--base"]);
    expect(at("frost")["--radius"]).toBe("4px");
    expect(at("fog")["--radius"]).toBe("18px");
    expect(WINTER_PALETTES.fog).toBe(WINTER_PALETTES.fog);
    expect(PALETTES.winter).toEqual(WINTER_PALETTES.fog);
  });

  it("time-of-day mood: Fog from 7:00 to 17:00, Dusk in the evening and at night; otherwise the chosen one", () => {
    const d = (h: number, m = 0) => new Date(2026, 11, 7, h, m);
    const auto = { mood: "frost" as const, moodAuto: true };
    expect(winterMood(auto, d(6, 59))).toBe("dusk");
    expect(winterMood(auto, d(7))).toBe("fog");
    expect(winterMood(auto, d(16, 59))).toBe("fog");
    expect(winterMood(auto, d(17))).toBe("dusk");
    expect(winterMood(auto, d(23, 30))).toBe("dusk");
    expect(winterMood({ mood: "frost", moodAuto: false }, d(12))).toBe("frost");
    expect(msToMoodChange(d(6, 30))).toBe(30 * 60_000);
    expect(msToMoodChange(d(12))).toBe(5 * 3_600_000);
    expect(msToMoodChange(d(22))).toBe(9 * 3_600_000);
    const day = computeVars({ ...DEFAULT_APPEARANCE, style: "winter", theme: "dark", moodAuto: true }, false, d(12));
    const night = computeVars({ ...DEFAULT_APPEARANCE, style: "winter", theme: "dark", moodAuto: true }, false, d(21));
    expect(day["--base"]).toBe(
      computeVars({ ...DEFAULT_APPEARANCE, style: "winter", theme: "dark", mood: "fog" }, false)["--base"],
    );
    expect(night["--base"]).toBe(
      computeVars({ ...DEFAULT_APPEARANCE, style: "winter", theme: "dark", mood: "dusk" }, false)["--base"],
    );
  });

  it("glass over the forest: the lightest spot (light between trunks, moon) and the darkest (nearest trunk) differ", () => {
    for (const mood of WINTER_MOODS)
      for (const mode of ["light", "dark"] as const) {
        const s = winterSurfaces(mood, mode);
        expect(s).toHaveLength(4);
        for (const c of s) expect(c).toMatch(/^#[0-9a-f]{6}$/);
      }
    // In the light theme the nearest trunk is dark: the glass over it is the darkest spot that carries text.
    const [lit, , , trunk] = winterSurfaces("fog", "light");
    expect(contrastRatio(lit, "#ffffff")).toBeLessThan(contrastRatio(trunk, "#ffffff"));
    expect(WINTER_SCENE.dusk.dark.moon).toBeDefined();
  });

  it.each(WINTER_MOODS.flatMap((mood) => (["light", "dark"] as const).map((theme) => [mood, theme] as const)))(
    "%s, %s: all text is readable at ≥ 4.5:1 on glass over the lightest and darkest spots of the forest, with every accent",
    (mood, theme) => {
      const glass = winterSurfaces(mood, theme);
      for (const accent of [...PRESETS, "#0b1a2a", "#ffffff", "#ffcc00", "#3355ff"])
        for (const contrast of [0, 0.75, 1]) {
          const v = computeVars({ ...DEFAULT_APPEARANCE, style: "winter", theme, mood, accent, contrast }, false);
          const id = `${mood} ${theme} ${accent} ${contrast}`;
          for (const [i, bg] of [v["--base"], v["--card"], ...glass].entries()) {
            expect(contrastRatio(v["--ink"], bg), `${id} ink/${i}`).toBeGreaterThanOrEqual(4.5);
            if (contrast >= DEFAULT_APPEARANCE.contrast)
              expect(contrastRatio(v["--muted"], bg), `${id} muted/${i}`).toBeGreaterThanOrEqual(4.5);
            expect(contrastRatio(v["--accent"], bg), `${id} accent/${i}`).toBeGreaterThanOrEqual(4.5);
            expect(contrastRatio(v["--ok"], bg), `${id} ok/${i}`).toBeGreaterThanOrEqual(4.5);
            expect(contrastRatio(v["--danger"], bg), `${id} danger/${i}`).toBeGreaterThanOrEqual(4.5);
          }
          // Pill (primary button, selected section, "Send") has its own label colour.
          expect(contrastRatio(v["--accent-btn-ink"], v["--accent-btn"]), `${id} pill`).toBeGreaterThanOrEqual(4.5);
          expect(contrastRatio(v["--term-ink"], v["--term-bg"]), `${id} term`).toBeGreaterThanOrEqual(7);
        }
    },
  );

  it("pill: on dark it is light with a dark label, on light it is dark with a white one", () => {
    const dark = computeVars({ ...DEFAULT_APPEARANCE, style: "winter", theme: "dark", accent: "#e8edf2" }, false);
    expect(dark["--accent-btn"]).toBe("#e8edf2");
    expect(dark["--accent-btn-ink"]).toBe("#0d1320");
    const light = computeVars({ ...DEFAULT_APPEARANCE, style: "winter", theme: "light", accent: "#e8edf2" }, false);
    expect(light["--accent-btn-ink"]).toBe("#ffffff");
    expect(contrastRatio(light["--accent-btn"], "#ffffff")).toBeGreaterThanOrEqual(7);
  });

  it("switching to Winter Forest and back keeps its mist and snow; the mood is shared", () => {
    let a = switchStyle({ ...DEFAULT_APPEARANCE }, "winter");
    expect(a).toMatchObject({ style: "winter", accent: "#e8edf2", fog: true, particles: true });
    a = switchStyle({ ...a, accent: "#9cbfae", fog: false, mood: "dusk" }, "citadel");
    expect(switchStyle(a, "winter")).toMatchObject({ accent: "#9cbfae", fog: false, mood: "dusk" });
  });

  it("a corrupted mood falls back to Fog; time-of-day mood only accepts a real true", () => {
    expect(normalizeAppearance({ mood: "sunny", moodAuto: "так" })).toMatchObject({ mood: "fog", moodAuto: false });
    expect(normalizeAppearance({ mood: "dusk", moodAuto: true })).toMatchObject({ mood: "dusk", moodAuto: true });
  });

  it("the mood is a root attribute (background, corners and selection mark are in CSS); other styles have none", () => {
    const root = document.createElement("div");
    applyAppearance({ ...DEFAULT_APPEARANCE, style: "winter", mood: "frost" }, false, root);
    expect(root.dataset.mood).toBe("frost");
    applyAppearance({ ...DEFAULT_APPEARANCE, style: "citadel", mood: "frost" }, false, root);
    expect(root.dataset.mood).toBe("none");
  });
});

describe("per-style settings", () => {
  it("switching remembers a style's settings and switching back restores them", () => {
    let a = switchStyle({ ...DEFAULT_APPEARANCE }, "cathedral");
    expect(a).toMatchObject({ style: "cathedral", accent: "#e0182a", accent2: "#ffb347", glow: 0.7 });
    a = { ...a, accent: "#8a3ad0", glow: 0.3, depth: 1.6, texture: 0.9, particles: false, fog: false, effects: 0.2 };
    a = switchStyle(a, "diesel");
    expect(a).toMatchObject({
      style: "diesel",
      ...STYLE_DEFAULTS.diesel,
      glow: DEFAULT_APPEARANCE.glow,
      depth: DEFAULT_APPEARANCE.depth,
      particles: true,
    });
    a = { ...a, accent: "#2bd6c8" };
    a = switchStyle(a, "cathedral");
    expect(a).toMatchObject({
      style: "cathedral",
      accent: "#8a3ad0",
      glow: 0.3,
      depth: 1.6,
      texture: 0.9,
      particles: false,
      fog: false,
      effects: 0.2,
    });
    expect(switchStyle(a, "diesel").accent).toBe("#2bd6c8");
  });

  it("settings unrelated to the style (theme, font, cursor) do not change on switch", () => {
    const a = { ...DEFAULT_APPEARANCE, theme: "dark" as const, fontSize: 18, cursor: "bar" as const, tintHue: 40 };
    expect(switchStyle(a, "cathedral")).toMatchObject({ theme: "dark", fontSize: 18, cursor: "bar", tintHue: 40 });
  });

  it("a style's defaults come from the app defaults plus the style's own values", () => {
    expect(defaultTuning("a")).toMatchObject({
      accent: DEFAULT_APPEARANCE.accent,
      glow: DEFAULT_APPEARANCE.glow,
      texture: DEFAULT_APPEARANCE.texture,
    });
    expect(defaultTuning("cathedral")).toMatchObject({ accent: "#e0182a", glow: 0.7 });
  });

  it("settings from 0.49 (without per-style memory) carry over without loss", () => {
    const old = {
      style: "glass",
      theme: "dark",
      accent: "#ff9bb3",
      accent2: "#c3a6ff",
      glow: 0.25,
      effects: 0.4,
      depth: 1.4,
      fontSize: 17,
    };
    const a = normalizeAppearance(old);
    expect(a).toMatchObject({
      ...old,
      perStyle: {},
      texture: DEFAULT_APPEARANCE.texture,
      particles: true,
      fog: true,
      candle: true,
      aurora: true,
      frost: true,
      triumph: true,
    });
    const b = switchStyle(a, "cathedral");
    expect(b.perStyle.glass).toEqual({
      accent: "#ff9bb3",
      accent2: "#c3a6ff",
      glow: 0.25,
      effects: 0.4,
      depth: 1.4,
      texture: DEFAULT_APPEARANCE.texture,
      particles: true,
      fog: true,
      candle: true,
      aurora: true,
      frost: true,
      triumph: true,
    });
    expect(switchStyle(b, "glass")).toMatchObject({ style: "glass", accent: "#ff9bb3", glow: 0.25, depth: 1.4 });
  });

  it("corrupted per-style memory is cleared instead of breaking the appearance", () => {
    const a = normalizeAppearance({
      perStyle: { zzz: { accent: "#000000" }, cyber: { accent: "red", glow: "x", particles: "yes" }, diesel: 5 },
    });
    expect(Object.keys(a.perStyle)).toEqual(["cyber"]);
    expect(a.perStyle.cyber).toMatchObject({
      accent: STYLE_DEFAULTS.cyber!.accent,
      glow: DEFAULT_APPEARANCE.glow,
      particles: true,
    });
    expect(normalizeAppearance({ particles: false, fog: false, texture: "x" })).toMatchObject({
      particles: false,
      fog: false,
      texture: DEFAULT_APPEARANCE.texture,
    });
  });
});

describe("Demon Hunter", () => {
  const PRESETS = STYLE_ACCENTS.hunter!;
  it("themed style: Spectral for headings, Inter for text, JetBrains Mono for the terminal", () => {
    expect(THEMED.has("hunter")).toBe(true);
    const v = computeVars({ ...DEFAULT_APPEARANCE, style: "hunter" }, false);
    expect(v["--font-family"]).toContain("Inter");
    expect(v["--font-head"]).toContain("Spectral");
    expect(v["--font-mono"]).toContain("JetBrains Mono");
    expect(defaultTuning("hunter")).toMatchObject({
      accent: "#f0b878",
      particles: true,
      fog: true,
      candle: true,
      triumph: true,
    });
  });

  it.each(["light", "dark"] as const)("%s: text, status and buttons are readable with every preset accent", (theme) => {
    for (const accent of PRESETS)
      for (const contrast of [DEFAULT_APPEARANCE.contrast, 1]) {
        const v = computeVars({ ...DEFAULT_APPEARANCE, style: "hunter", theme, accent, contrast }, false);
        const at = `${theme} ${accent} ${contrast}`;
        for (const surface of ["--base", "--card"]) {
          expect(contrastRatio(v["--ink"], v[surface]), `${at} text on ${surface}`).toBeGreaterThanOrEqual(7);
          for (const c of ["--muted", "--accent", "--ok", "--danger"])
            expect(contrastRatio(v[c], v[surface]), `${at} ${c} on ${surface}`).toBeGreaterThanOrEqual(4.5);
        }
        expect(contrastRatio(v["--accent-btn-ink"], v["--accent-btn"]), `${at} button`).toBeGreaterThanOrEqual(4.5);
      }
  });

  it("switching to Demon Hunter and back keeps its own effects", () => {
    let a = switchStyle({ ...DEFAULT_APPEARANCE }, "hunter");
    a = switchStyle({ ...a, candle: false, fog: false, triumph: false }, "grimoire");
    expect(a.candle).toBe(true);
    expect(switchStyle(a, "hunter")).toMatchObject({ candle: false, fog: false, triumph: false, particles: true });
  });
});
