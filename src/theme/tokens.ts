// Design tokens: three neumorphic styles and themed styles with effects × two themes, plus appearance settings.

export type StyleId =
  | "a"
  | "b"
  | "c"
  | "cyber"
  | "diesel"
  | "matrix"
  | "glass"
  | "cathedral"
  | "heraldic"
  | "grimoire"
  | "citadel"
  | "winter"
  | "hunter";
export const STYLES: StyleId[] = [
  "a",
  "b",
  "c",
  "cyber",
  "diesel",
  "matrix",
  "glass",
  "cathedral",
  "heraldic",
  "grimoire",
  "citadel",
  "winter",
  "hunter",
];
/** Themed styles: their own font, a second accent, effects and glow. */
export const THEMED: ReadonlySet<StyleId> = new Set<StyleId>([
  "cyber",
  "diesel",
  "matrix",
  "glass",
  "cathedral",
  "heraldic",
  "grimoire",
  "citadel",
  "winter",
  "hunter",
]);
/** Winter Forest mood: Fog, Frost, Dusk — each with its own palette, backdrop and selected-section marker. */
export type WinterMood = "fog" | "frost" | "dusk";
export const WINTER_MOODS: WinterMood[] = ["fog", "frost", "dusk"];
export type CursorStyle = "block" | "bar" | "underline";
export type ThemeMode = "system" | "light" | "dark";

export type Appearance = {
  style: StyleId;
  theme: ThemeMode;
  accent: string;
  /** Background tint: hue 0–360 and strength 0–1 (0 — neutral grey). */
  tintHue: number;
  tintStrength: number;
  /** Shadow depth 0–2 (1 — default). */
  depth: number;
  /** Text and border contrast 0–1. */
  contrast: number;
  fontSize: number;
  fontFamily: string;
  reduceMotion: boolean;
  /** Second accent of a themed style (warnings, "waiting for you", decoration). */
  accent2: string;
  /** Strength of background effects and animations 0–1 (0 — off). */
  effects: number;
  /** Glow strength 0–1. */
  glow: number;
  /** Cursor in Flow terminals. */
  cursor: CursorStyle;
  cursorBlink: boolean;
  /** Texture (stone grain, parchment) 0–1 — for styles that have it (STYLE_KNOBS). */
  texture: number;
  /** Particles (Cathedral embers). */
  particles: boolean;
  /** Fog at the bottom of the window. */
  fog: boolean;
  /** Candlelight follows the cursor (Grimoire). */
  candle: boolean;
  /** Aurora behind the cards (Ice Citadel). */
  aurora: boolean;
  /** Frost grows in card corners while idle (Ice Citadel). */
  frost: boolean;
  /** A great inscription with sound when a task is finished (Demon Hunter). */
  triumph: boolean;
  /** Winter Forest mood. */
  mood: WinterMood;
  /** "Mood by time of day": daytime (7:00–17:00) — Fog, evening and night — Dusk. */
  moodAuto: boolean;
  /**
   * Settings remembered separately for each style: accents, glow, effects, shadow depth, texture, particles, fog,
   * candle, aurora, frost. The current style lives in the fields above; this holds what was saved for other styles.
   */
  perStyle: Partial<Record<StyleId, StyleTuning>>;
};

/** What is remembered separately for each style. */
export const TUNING_KEYS = [
  "accent",
  "accent2",
  "glow",
  "effects",
  "depth",
  "texture",
  "particles",
  "fog",
  "candle",
  "aurora",
  "frost",
  "triumph",
] as const;
export type StyleTuning = Pick<Appearance, (typeof TUNING_KEYS)[number]>;
/** Extra knobs a style has: shown in settings only where the style actually uses them. */
export type StyleKnob = "texture" | "particles" | "fog" | "candle" | "aurora" | "frost" | "triumph" | "mood";
export const STYLE_KNOBS: Partial<Record<StyleId, readonly StyleKnob[]>> = {
  cathedral: ["texture", "particles", "fog"],
  // Heraldic: texture — subtle vertical embossing of cards; no particles or fog.
  heraldic: ["texture"],
  // Grimoire: texture — embossing and filigree, particles — dust motes in candlelight, the candle follows the cursor.
  grimoire: ["texture", "particles", "candle"],
  // Ice Citadel: ice texture, particles — snow and ice dust, aurora and frost — separate.
  citadel: ["texture", "particles", "aurora", "frost"],
  // Winter Forest: mood (Fog, Frost, Dusk), fog between the trees, and snow.
  winter: ["mood", "fog", "particles"],
  // Demon Hunter: cracks in the stone, motes and embers, haze, light at the pointer, the great inscription.
  hunter: ["texture", "particles", "fog", "candle", "triumph"],
};

export const DEFAULT_APPEARANCE: Appearance = {
  style: "a",
  theme: "system",
  accent: "#5b5ff0",
  tintHue: 220,
  tintStrength: 0.25,
  depth: 1,
  contrast: 0.75,
  fontSize: 15,
  fontFamily: "",
  reduceMotion: false,
  accent2: "#ff8a00",
  effects: 0.6,
  glow: 0.6,
  cursor: "block",
  cursorBlink: false,
  texture: 0.5,
  particles: true,
  fog: true,
  candle: true,
  aurora: true,
  frost: true,
  triumph: true,
  mood: "fog",
  moodAuto: false,
  perStyle: {},
};

/** Defaults of a themed style (its accents and, where needed, glow strength, texture); the rest comes from DEFAULT_APPEARANCE. */
export const STYLE_DEFAULTS: Partial<Record<StyleId, Partial<StyleTuning> & Pick<Appearance, "accent" | "accent2">>> = {
  cyber: { accent: "#00e5ff", accent2: "#ff8a00" },
  diesel: { accent: "#ff2d55", accent2: "#ffb020" },
  matrix: { accent: "#00e060", accent2: "#d4ff3d" },
  glass: { accent: "#8ab4ff", accent2: "#ffd27a" },
  cathedral: { accent: "#e0182a", accent2: "#ffb347", glow: 0.7, texture: 0.5, particles: true, fog: true },
  // Heraldic: old gold, calm glow, visible embossing.
  heraldic: { accent: "#c9a75f", accent2: "#d98f6a", glow: 0.35, texture: 0.6, effects: 0.6 },
  // Grimoire: amethyst and silver moon, moderate glow, visible embossing, candle and dust motes.
  grimoire: {
    accent: "#a678ff",
    accent2: "#c8cfe0",
    glow: 0.7,
    texture: 0.7,
    effects: 0.7,
    particles: true,
    candle: true,
  },
  // Ice Citadel: glacial turquoise and violet aurora, visible glow, snow, aurora and frost enabled.
  citadel: {
    accent: "#5fe3d4",
    accent2: "#a891ff",
    glow: 0.75,
    texture: 0.5,
    effects: 0.7,
    particles: true,
    aurora: true,
    frost: true,
  },
  // Winter Forest: monochrome — frost-white accent and cold steel, barely visible glow, fog and snow.
  winter: { accent: "#e8edf2", accent2: "#9fb4c6", glow: 0.3, effects: 0.6, particles: true, fog: true },
  // Demon Hunter: candle gold and dried blood, a strong warm glow, visible cracks, embers and smoke.
  hunter: { accent: "#f0b878", accent2: "#c8443c", glow: 0.7, texture: 0.7, effects: 0.7, particles: true, fog: true },
};

/** Out-of-the-box style settings: app defaults with the style's own values on top. */
export function defaultTuning(style: StyleId): StyleTuning {
  const pick = Object.fromEntries(TUNING_KEYS.map((k) => [k, DEFAULT_APPEARANCE[k]])) as StyleTuning;
  return { ...pick, ...STYLE_DEFAULTS[style] };
}
const tuningOf = (a: Appearance): StyleTuning => Object.fromEntries(TUNING_KEYS.map((k) => [k, a[k]])) as StyleTuning;

/**
 * Switch style: the current style's settings are remembered; the new one gets its saved settings or its defaults.
 * Between plain styles (A, B, C) with nothing saved, the user's own accent stays; from a themed style to a plain one
 * with nothing saved, the default accents apply (a neon accent is unreadable in the light theme).
 */
export function switchStyle(a: Appearance, to: StyleId): Appearance {
  if (a.style === to) return a;
  const perStyle = { ...a.perStyle, [a.style]: tuningOf(a) };
  const saved = a.perStyle[to];
  const next = saved
    ? { ...defaultTuning(to), ...saved }
    : STYLE_DEFAULTS[to] || THEMED.has(a.style)
      ? defaultTuning(to)
      : tuningOf(a);
  return { ...a, ...next, style: to, perStyle };
}
/** Ready-made accent pairs for themed styles. */
export const STYLE_ACCENTS: Partial<Record<StyleId, string[]>> = {
  cyber: ["#00e5ff", "#39ff88", "#ff2bd6", "#ffd400", "#ff8a00", "#7a5cff"],
  diesel: ["#ff2d55", "#ffb020", "#2bd6c8", "#7aa2ff", "#ff6a00", "#e6e4df"],
  matrix: ["#00e060", "#39ffd0", "#d4ff3d", "#00b4ff", "#7a5cff", "#ff3d6e"],
  glass: ["#8ab4ff", "#7fe0d0", "#ffd27a", "#ff9bb3", "#c3a6ff", "#e9edf2"],
  // Cathedral: ruby, amber, amethyst, cold moon silver.
  cathedral: ["#e0182a", "#ffb347", "#8a3ad0", "#8aa6d8"],
  // Heraldic: gold, champagne, silver, rose gold.
  heraldic: ["#c9a75f", "#d8c49a", "#b9c0cc", "#c99a84"],
  // Grimoire: amethyst, silver moon, blood ruby, verdigris.
  grimoire: ["#a678ff", "#c8cfe0", "#d23b55", "#4fb3a0"],
  // Ice Citadel: glacial turquoise, green aurora, violet aurora, platinum.
  citadel: ["#5fe3d4", "#72f2ad", "#a891ff", "#d6e3ec"],
  // Winter Forest: frost, cold steel, blue hour, pine (monochrome).
  winter: ["#e8edf2", "#9fb4c6", "#a9b8e6", "#9cbfae"],
  // Demon Hunter: candle gold, blood, silver blade, holy blue.
  hunter: ["#f0b878", "#d8564c", "#c9ccd2", "#8fb4d8"],
};
/** Fonts of themed styles (bundled with the app): body and monospace. */
const JB = "'JetBrains Mono', ui-monospace, monospace";
const STYLE_FONTS: Partial<Record<StyleId, { body: string; mono: string; head?: string; num?: string }>> = {
  cyber: { body: "'Exo 2', system-ui, sans-serif", mono: JB },
  diesel: {
    body: "'IBM Plex Sans', system-ui, sans-serif",
    mono: "'IBM Plex Mono', ui-monospace, monospace",
    head: "'Unbounded', 'IBM Plex Sans', sans-serif",
  },
  matrix: { body: JB, mono: JB },
  glass: { body: "'Manrope', system-ui, sans-serif", mono: JB },
  cathedral: { body: "'Alegreya', Georgia, serif", mono: JB, head: "'Cormorant SC', 'Alegreya', Georgia, serif" },
  heraldic: {
    body: "'Ysabeau Office', system-ui, sans-serif",
    mono: JB,
    head: "'Cormorant SC', 'Cormorant Garamond', Georgia, serif",
    num: "'Cormorant Garamond', Georgia, serif",
  },
  // Grimoire: headings — Cormorant Unicase (small caps), body — Spectral, timers and code — IBM Plex Mono.
  grimoire: {
    body: "'Spectral', Georgia, serif",
    mono: "'IBM Plex Mono', 'JetBrains Mono', ui-monospace, monospace",
    head: "'Cormorant Unicase', 'Cormorant SC', Georgia, serif",
    num: "'IBM Plex Mono', ui-monospace, monospace",
  },
  // Ice Citadel: headings — Forum (Roman capitals, like carving in ice), body — Ysabeau Office, timers and code —
  // IBM Plex Mono.
  citadel: {
    body: "'Ysabeau Office', system-ui, sans-serif",
    mono: "'IBM Plex Mono', 'JetBrains Mono', ui-monospace, monospace",
    head: "'Forum', 'Cormorant SC', Georgia, serif",
    num: "'IBM Plex Mono', ui-monospace, monospace",
  },
  // Winter Forest: Inter everywhere (a strict neutral grotesque), code in JetBrains Mono.
  winter: { body: "'Inter', system-ui, sans-serif", mono: JB },
  // Demon Hunter: book serif for headings, plain Inter for text; section names are Cormorant SC (in the CSS).
  hunter: { body: "'Inter', system-ui, sans-serif", head: "'Spectral', serif", mono: JB },
};
/** Terminal of a themed style: its own "screen" (black in both themes for Diesel and Matrix). */
const TERMINALS: Partial<Record<StyleId, Record<"light" | "dark", { bg: string; ink: string }>>> = {
  diesel: { light: { bg: "#1c1c1e", ink: "#ecebe7" }, dark: { bg: "#0e0e0f", ink: "#e6e4df" } },
  matrix: { light: { bg: "#020804", ink: "#8dffb4" }, dark: { bg: "#000301", ink: "#caffd9" } },
  // Cathedral: dark — a black "screen" in a brass frame, light — cold parchment.
  cathedral: { light: { bg: "#f5f6f3", ink: "#1b1f25" }, dark: { bg: "#07090c", ink: "#e6dfcd" } },
  // Heraldic: dark — a night-blue well, light — ivory slightly darker than the card.
  heraldic: { light: { bg: "#efe8da", ink: "#161c2c" }, dark: { bg: "#080b13", ink: "#ede5d4" } },
  // Grimoire: dark — an obsidian well, light — warm parchment.
  grimoire: { light: { bg: "#f8f2e5", ink: "#2a1f28" }, dark: { bg: "#0b0812", ink: "#e3dcef" } },
  // Ice Citadel: dark — a well of black ice, light — white ice.
  citadel: { light: { bg: "#fbfdfe", ink: "#0e1f2b" }, dark: { bg: "#02070c", ink: "#d8e7f1" } },
  // Winter Forest: dark — a graphite well, light — rime.
  winter: { light: { bg: "#f4f7fa", ink: "#141a22" }, dark: { bg: "#060a12", ink: "#e3e9f0" } },
  // Demon Hunter: dark — soot, light — parchment.
  hunter: { light: { bg: "#f7f0e3", ink: "#2a1d13" }, dark: { bg: "#080707", ink: "#eadfce" } },
};

export const ACCENTS = ["#5b5ff0", "#0e9384", "#d9622b", "#c8336b", "#7c4dcc", "#2f80c2", "#b7791f", "#3d8b40"];

type Palette = { base: string; hi: string; lo: string; ink0: string; ink1: string; card: string };

export const PALETTES: Record<StyleId, Record<"light" | "dark", Palette>> = {
  a: {
    light: { base: "#e3e7ee", hi: "#ffffff", lo: "#b4bccb", ink0: "#4a5568", ink1: "#0e1218", card: "#eef1f5" },
    dark: { base: "#2a2e36", hi: "#363b45", lo: "#1b1e23", ink0: "#a7afbd", ink1: "#f2f4f8", card: "#30353e" },
  },
  b: {
    light: { base: "#dadfe5", hi: "#f6f8fb", lo: "#aab2bf", ink0: "#465061", ink1: "#0b0e13", card: "#e6eaef" },
    dark: { base: "#1d2025", hi: "#2a2e35", lo: "#0f1114", ink0: "#9aa2b1", ink1: "#f4f6fa", card: "#24282e" },
  },
  c: {
    light: { base: "#e6e9ef", hi: "#ffffff", lo: "#bac1cd", ink0: "#4a5262", ink1: "#0c0f14", card: "#ffffff" },
    dark: { base: "#262a31", hi: "#323740", lo: "#191c21", ink0: "#a3abb9", ink1: "#f3f5f9", card: "#1c1f24" },
  },
  // Cyber: panels pressed into the "screen" (neumorphism), edges and accents — neon.
  cyber: {
    light: { base: "#e2e9ed", hi: "#ffffff", lo: "#a9b8c0", ink0: "#36505b", ink1: "#04141a", card: "#edf2f4" },
    dark: { base: "#0a1016", hi: "#152029", lo: "#010203", ink0: "#8db0bd", ink1: "#e4fbff", card: "#060b0f" },
  },
  // Diesel: steel and ebonite, rivets, an indicator lamp; the "wells" are dark in both themes.
  diesel: {
    light: { base: "#dedcd7", hi: "#f4f3ef", lo: "#a9a7a1", ink0: "#4b4a47", ink1: "#151515", card: "#e6e4df" },
    dark: { base: "#232326", hi: "#333337", lo: "#0b0b0c", ink0: "#a8a6a0", ink1: "#efeee9", card: "#1e1e20" },
  },
  // Matrix: dark — "Code" (character rain, dark neumorphism), light — "Construct" (the white room).
  matrix: {
    light: { base: "#eef1ef", hi: "#ffffff", lo: "#c5cec8", ink0: "#4b5c50", ink1: "#0e1a12", card: "#f5f7f5" },
    dark: { base: "#04110a", hi: "#0f2a18", lo: "#000000", ink0: "#6cc487", ink1: "#caffd9", card: "#020a05" },
  },
  // Frosted Glass: colourless thick glass on graphite, behaves like water.
  glass: {
    light: { base: "#d9dce1", hi: "#f3f5f8", lo: "#aab0ba", ink0: "#4b5059", ink1: "#16181c", card: "#e4e7eb" },
    dark: { base: "#2a2c30", hi: "#3a3d42", lo: "#18191c", ink0: "#b3b8c1", ink1: "#f2f4f7", card: "#303236" },
  },
  // Cathedral: dark — cold blue-black stone, brass and ruby stained glass; light — "Cathedral by Day", cold
  // parchment and stone.
  cathedral: {
    light: { base: "#e6e9e6", hi: "#f6f7f4", lo: "#b3b9bc", ink0: "#46505b", ink1: "#12151a", card: "#f1f2ef" },
    dark: { base: "#12161c", hi: "#1c2129", lo: "#030406", ink0: "#9ea6b1", ink1: "#f3efe4", card: "#0b0d11" },
  },
  // Heraldic: dark — matte midnight blue and old gold; light — ivory on a warm background.
  heraldic: {
    light: { base: "#f7f2e8", hi: "#fffdf8", lo: "#d6ccb8", ink0: "#5b564b", ink1: "#161c2c", card: "#efe8da" },
    dark: { base: "#111726", hi: "#1a2134", lo: "#04060b", ink0: "#a9a294", ink1: "#f3ecdc", card: "#0d1220" },
  },
  // Grimoire: dark — obsidian and aubergine binding, raven silver; light "Scriptorium" — cold stone,
  // vellum and warm parchment (not an inversion of the dark one).
  grimoire: {
    light: { base: "#f2f2f1", hi: "#ffffff", lo: "#c4c1bb", ink0: "#5a5059", ink1: "#261c24", card: "#ebe9e4" },
    dark: { base: "#120d19", hi: "#1d1727", lo: "#030205", ink0: "#ada2bc", ink1: "#ece6f3", card: "#0c0911" },
  },
  // Ice Citadel: dark "Ice Night" — black ice and glacial stone under the aurora; light "Polar Day" —
  // white ice, silver and crisp cold shadows (not an inversion of the dark one).
  citadel: {
    light: { base: "#edf3f7", hi: "#ffffff", lo: "#b3c7d6", ink0: "#3a5164", ink1: "#06121c", card: "#f6f9fb" },
    dark: { base: "#081320", hi: "#10202f", lo: "#010409", ink0: "#a9bfcd", ink1: "#eef6fb", card: "#050c14" },
  },
  // Winter Forest: the "Fog" mood palette (other moods — WINTER_PALETTES; this one is for thumbnails and general checks).
  winter: {
    light: { base: "#ccd6e1", hi: "#f4f7fa", lo: "#9eacbb", ink0: "#37424f", ink1: "#0e141c", card: "#eef2f6" },
    dark: { base: "#070b14", hi: "#141c2a", lo: "#020408", ink0: "#b3c0d0", ink1: "#f2f5f9", card: "#101724" },
  },
  // Demon Hunter: dark — brown-black stone at dusk; light — parchment at dawn. Warm enough to stay so under the default
  // blue tint.
  hunter: {
    light: { base: "#f1e5cf", hi: "#fdf6e8", lo: "#b9a888", ink0: "#5a4632", ink1: "#1f150d", card: "#ecdfc6" },
    dark: { base: "#1c120b", hi: "#2e1f15", lo: "#040201", ink0: "#ad9c88", ink1: "#f3e7d6", card: "#140b06" },
  },
};
/**
 * Winter Forest mood palettes. "base" is the darkest spot of the scene, "card" is the glass over the forest (for fields
 * and menus).
 */
export const WINTER_PALETTES: Record<WinterMood, Record<"light" | "dark", Palette>> = {
  // Fog: graphite frosted glass over a deep blue misty forest; light "Morning Fog".
  fog: {
    light: { base: "#ccd6e1", hi: "#f4f7fa", lo: "#9eacbb", ink0: "#37424f", ink1: "#0e141c", card: "#eef2f6" },
    dark: { base: "#070b14", hi: "#141c2a", lo: "#020408", ink0: "#b3c0d0", ink1: "#f2f5f9", card: "#101724" },
  },
  // Frost: strict hairlines, nearly square corners, cold steel; light theme too.
  frost: {
    light: { base: "#d2d9dd", hi: "#f7f9fa", lo: "#a9b4ba", ink0: "#3a4850", ink1: "#0c1317", card: "#f3f6f8" },
    dark: { base: "#080b0e", hi: "#141b20", lo: "#020304", ink0: "#c4d1da", ink1: "#eef4f8", card: "#0f1519" },
  },
  // Dusk: blue hour, moon and snow; light "Snowy Noon".
  dusk: {
    light: { base: "#c3ccd9", hi: "#f1f4f9", lo: "#96a3b7", ink0: "#364357", ink1: "#0c111b", card: "#eef2f8" },
    dark: { base: "#080b13", hi: "#151d2e", lo: "#020308", ink0: "#bec8db", ink1: "#f1f4fb", card: "#10162a" },
  },
};
/** Mood backdrop scene: sky (top, middle, bottom), light between trunks, fog, four tree layers from
 *  far to near, snow crust, snow, vignette, moon (Dusk) and card glass (colour, opacity). winterArt.ts draws
 *  with these numbers, and a test computes text contrast on the glass over the brightest and darkest spots of the scene. */
export type WinterScene = {
  /** A forest of trunks (Fog, Dusk) or spruces with birches (Frost). */
  kind: "trunks" | "pines";
  sky: readonly [string, string, string];
  glow: readonly [string, number];
  fog: readonly [string, number];
  trees: readonly [string, string, string, string];
  ground: readonly [string, number];
  snow: string;
  vig: readonly [string, number];
  moon?: readonly [string, number];
  glass: readonly [string, number];
};
export const WINTER_SCENE: Record<WinterMood, Record<"light" | "dark", WinterScene>> = {
  fog: {
    dark: {
      kind: "trunks",
      sky: ["#05080f", "#14233a", "#0a1322"],
      glow: ["#7ea3cf", 0.55],
      fog: ["#4f6f98", 0.55],
      trees: ["#2c4364", "#1b2d47", "#0f1a2c", "#03060b"],
      ground: ["#5d7aa0", 0.35],
      snow: "#d6e5f5",
      vig: ["#020408", 0.75],
      glass: ["#0c121e", 0.5],
    },
    light: {
      kind: "trunks",
      sky: ["#f2f5f8", "#dbe3ec", "#ccd6e1"],
      glow: ["#ffffff", 0.9],
      fog: ["#ffffff", 0.55],
      trees: ["#bdc9d6", "#9babbd", "#718398", "#2a3545"],
      ground: ["#f5f8fb", 0.95],
      snow: "#ffffff",
      vig: ["#8d9bab", 0.35],
      glass: ["#f4f7fa", 0.74],
    },
  },
  frost: {
    dark: {
      kind: "pines",
      sky: ["#26323b", "#10161b", "#080b0e"],
      glow: ["#aac8dc", 0.1],
      fog: ["#96b4c8", 0.1],
      trees: ["#1e272e", "#141b20", "#0a0e11", "#cddce6"],
      ground: ["#080b0e", 0],
      snow: "#dbe9f2",
      vig: ["#020304", 0.5],
      glass: ["#c8e1f0", 0.05],
    },
    light: {
      kind: "pines",
      sky: ["#f7f9fa", "#e5eaed", "#d2d9dd"],
      glow: ["#ffffff", 0.6],
      fog: ["#ffffff", 0.65],
      trees: ["#c6cfd4", "#aab5bb", "#8b979e", "#ffffff"],
      ground: ["#d2d9dd", 0],
      snow: "#ffffff",
      vig: ["#8b979e", 0.25],
      glass: ["#ffffff", 0.62],
    },
  },
  dusk: {
    dark: {
      kind: "trunks",
      sky: ["#2c3b57", "#16203a", "#0a0e18"],
      glow: ["#7890d2", 0.35],
      fog: ["#5a6c9a", 0.45],
      trees: ["#283552", "#1c2538", "#121a29", "#05070d"],
      ground: ["#6a7cab", 0.3],
      snow: "#e8eeff",
      vig: ["#03050a", 0.7],
      moon: ["#e6edfb", 0.5],
      glass: ["#0a0f1e", 0.55],
    },
    light: {
      kind: "trunks",
      sky: ["#f1f4f9", "#dbe2ec", "#c3ccd9"],
      glow: ["#ffffff", 0.85],
      fog: ["#ffffff", 0.5],
      trees: ["#b5c0d0", "#96a3b7", "#76859b", "#34425a"],
      ground: ["#f3f6fa", 0.9],
      snow: "#ffffff",
      vig: ["#7c8aa0", 0.35],
      moon: ["#ffffff", 0.9],
      glass: ["#f6f8fb", 0.72],
    },
  },
};
/** Brightest and darkest spot of the scene under a card's glass (the glass blurs the backdrop, so thin branches and snowflakes vanish while
 *  wide trunks and the moon don't: the blur keeps ~80 % of their colour). */
export function winterSurfaces(mood: WinterMood, mode: "light" | "dark"): string[] {
  const s = WINTER_SCENE[mood][mode];
  const [top, mid, bot] = s.sky;
  const lit = s.kind === "trunks" ? mix(mid, s.glow[0], s.glow[1]) : mix(top, s.glow[0], s.glow[1]);
  const mist = mix(mix(s.kind === "trunks" ? bot : mid, s.glow[0], s.glow[1] * 0.4), s.fog[0], s.fog[1]);
  const moon = s.moon ? mix(top, s.moon[0], s.moon[1] * 0.8) : lit;
  const trunk = s.kind === "trunks" ? mix(bot, s.trees[3], 0.85) : s.trees[2];
  const under = (c: string) => mix(c, s.glass[0], s.glass[1]);
  return [lit, mist, moon, trunk].map(under);
}
/** Grimoire message parchment (a sheet with a torn edge) — accent text is written on it too (drop cap, links). */
export const GRIMOIRE_VELLUM = { light: "#fbf3e2", dark: "#2a2236" } as const;

const hex = (h: string) => {
  const s = h.replace("#", "");
  const full =
    s.length === 3
      ? s
          .split("")
          .map((c) => c + c)
          .join("")
      : s;
  return [0, 2, 4].map((i) => parseInt(full.slice(i, i + 2), 16));
};
const toHex = (rgb: number[]) =>
  "#" +
  rgb
    .map((v) =>
      Math.round(Math.min(255, Math.max(0, v)))
        .toString(16)
        .padStart(2, "0"),
    )
    .join("");

export function mix(a: string, b: string, t: number): string {
  const p = hex(a);
  const q = hex(b);
  return toHex(p.map((v, i) => v + (q[i] - v) * t));
}

export function hslToHex(h: number, s: number, l: number): string {
  const k = (n: number) => (n + h / 30) % 12;
  const a = s * Math.min(l, 1 - l);
  const f = (n: number) => l - a * Math.max(-1, Math.min(k(n) - 3, Math.min(9 - k(n), 1)));
  return toHex([f(0) * 255, f(8) * 255, f(4) * 255]);
}

export function luminance(color: string): number {
  const [r, g, b] = hex(color).map((v) => {
    const c = v / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

export function contrastRatio(a: string, b: string): number {
  const [x, y] = [luminance(a), luminance(b)].sort((m, n) => n - m);
  return (x + 0.05) / (y + 0.05);
}

/** Text colour for a filled badge: white or near-black, whichever reads better; always at least 4.5:1. */
export function inkOn(bg: string): string {
  const dark = contrastRatio(bg, "#0b0e13") >= 4.5 ? "#0b0e13" : "#000000";
  return contrastRatio(bg, "#ffffff") >= contrastRatio(bg, dark) ? "#ffffff" : dark;
}

export function resolveMode(theme: ThemeMode, systemDark: boolean): "light" | "dark" {
  return theme === "system" ? (systemDark ? "dark" : "light") : theme;
}

/** Day boundaries for "Mood by time of day": from 7:00 to 17:00 — Fog, the rest of the time — Dusk. */
export const WINTER_DAY = { from: 7, to: 17 } as const;
/** The mood in effect now: chosen by the user or, with "Mood by time of day", by the clock. */
export function winterMood(a: Pick<Appearance, "mood" | "moodAuto">, now: Date = new Date()): WinterMood {
  if (!a.moodAuto) return WINTER_MOODS.includes(a.mood) ? a.mood : "fog";
  const h = now.getHours();
  return h >= WINTER_DAY.from && h < WINTER_DAY.to ? "fog" : "dusk";
}
/** Milliseconds until the next time-of-day mood change (7:00 or 17:00) — one timer instead of polling. */
export function msToMoodChange(now: Date = new Date()): number {
  const next = new Date(now);
  const h = now.getHours();
  next.setHours(
    h < WINTER_DAY.from ? WINTER_DAY.from : h < WINTER_DAY.to ? WINTER_DAY.to : 24 + WINTER_DAY.from,
    0,
    0,
    0,
  );
  return Math.max(1000, next.getTime() - now.getTime());
}

/** CSS variable values for the current settings. `now` is used only for Winter Forest's "Mood by time of day". */
export function computeVars(a: Appearance, systemDark: boolean, now: Date = new Date()): Record<string, string> {
  const mode = resolveMode(a.theme, systemDark);
  const mood = winterMood(a, now);
  const p = a.style === "winter" ? WINTER_PALETTES[mood][mode] : PALETTES[a.style][mode];
  const tint = hslToHex(a.tintHue, 0.45, mode === "dark" ? 0.35 : 0.6);
  const strength = Math.min(1, Math.max(0, a.tintStrength)) * 0.18;
  const base = mix(p.base, tint, strength);
  const hi = mix(p.hi, tint, strength * 0.5);
  const lo = mix(p.lo, tint, strength);
  const card = mix(p.card, tint, strength * 0.6);
  const k = Math.min(1, Math.max(0, a.contrast));
  const ink = mix(p.ink0, p.ink1, 0.45 + 0.55 * k);
  const muted = mix(base, p.ink0, 0.6 + 0.4 * k);
  const line = mix(base, p.ink0, 0.1 + 0.3 * k);
  const fonts = STYLE_FONTS[a.style];
  const term = TERMINALS[a.style]?.[mode];
  const clamp01 = (x: number) => String(Math.min(1, Math.max(0, Number.isFinite(x) ? x : 0)));
  // A neon accent on a light background is unreadable as text — darken it for text and lines.
  let accentText = a.accent;
  const need = ACCENT_TEXT_MIN[a.style] ?? 3;
  const lift = ACCENT_LIFT[a.style] ?? "#fff6e0";
  // With its own threshold — readable both on the background and on the card (in Heraldic the card is darker than the background), and on other
  // style surfaces where accent text is written (Grimoire message parchment).
  const surfaces = [
    base,
    card,
    ...(a.style === "winter" ? winterSurfaces(mood, mode) : (ACCENT_SURFACES[a.style]?.[mode] ?? [])),
  ];
  const onBg = (c: string) =>
    ACCENT_TEXT_MIN[a.style] ? Math.min(...surfaces.map((x) => contrastRatio(c, x))) : contrastRatio(c, base);
  for (let k = 0.15; mode === "light" && onBg(accentText) < need && k <= 0.9; k += 0.15)
    accentText = mix(a.accent, ACCENT_SHADE[a.style] ?? "#000000", k);
  // Own threshold and dark theme: a user's accent that is too dark gets lightened (Heraldic — towards ivory,
  // Grimoire — towards moon silver).
  for (let k = 0.15; mode === "dark" && ACCENT_TEXT_MIN[a.style] && onBg(accentText) < need && k <= 0.9; k += 0.15)
    accentText = mix(a.accent, lift, k);
  // In a themed style on a light background the accent is the darkened one (used for text, statuses, markers);
  // pure neon stays for the glow (--neon).
  const accent = THEMED.has(a.style) ? accentText : a.accent;
  const accentInk = contrastRatio(accent, "#ffffff") >= 3 ? "#ffffff" : "#0b0e13";
  // Stained glass (Cathedral) uses the pure accent colour, not the darkened one: its own text colour and a deep edge on which
  // that text stays readable (≥ 4.5:1) — under light text the edge is darker, under dark text only slightly.
  const neonInk = contrastRatio(a.accent, "#ffffff") >= 3 ? "#ffffff" : "#0b0e13";
  const light = neonInk === "#ffffff";
  const readable = (k: number) => contrastRatio(neonInk, mix(a.accent, "#000000", k)) >= 4.5;
  let deep = light ? 0.6 : 0.3;
  while (!readable(deep) && (light ? deep < 0.9 : deep > 0)) deep += light ? 0.05 : -0.05;
  const accentDark = mix(a.accent, "#000000", Math.max(0, deep));
  // A bright accent shade for text on an accent chip (Heraldic: "Done", timer, selected badges): in the
  // dark theme — the accent lightened towards warm ivory until it reads ≥ 4.5:1 on 22 % accent over the
  // background; in the light theme — the darkened accent over 14 % of itself.
  let accentHi = accentText;
  if (mode === "dark") {
    const plate = mix(base, a.accent, 0.22);
    for (let k = 0.38; k <= 1; k += 0.08) {
      accentHi = mix(a.accent, lift, k);
      if (contrastRatio(accentHi, plate) >= 4.5) break;
    }
  } else {
    // Light: over 14 % of the darkened accent on the background — a little darker still, if needed.
    const plate = mix(base, accentText, 0.14);
    for (let k = 0.1; contrastRatio(accentHi, plate) < 4.5 && k <= 0.9; k += 0.1)
      accentHi = mix(accentText, ACCENT_SHADE[a.style] ?? "#000000", k);
  }
  // Gem button (Grimoire: primary button, seal, selected segment): the smallest darkening of the pure accent at which
  // the label reads ≥ 4.5:1, white on dark accents, ink on light ones (silver moon). Ice Citadel in light: the gem
  // starts from the already darkened accent (dark turquoise with a white label).
  const gem = mode === "light" && GEM_FROM_TEXT.has(a.style) ? accentText : a.accent;
  const darkInk = GEM_DARK_INK[a.style] ?? "#1d1626";
  const btnInk = contrastRatio(gem, "#ffffff") >= contrastRatio(gem, darkInk) ? "#ffffff" : darkInk;
  let accentBtn = gem;
  const toward = btnInk === "#ffffff" ? (ACCENT_SHADE[a.style] ?? "#000000") : "#ffffff";
  for (let k = 0.05; contrastRatio(btnInk, accentBtn) < 4.5 && k <= 0.95; k += 0.05) accentBtn = mix(gem, toward, k);
  // Light theme: a darker yellow, because #e8a317 has a contrast of only 1.7:1 on the light background.
  const warn = mode === "dark" ? "#e8a317" : "#7a4900";
  return {
    "--base": base,
    "--hi": hi,
    "--lo": lo,
    "--card": card,
    "--ink": ink,
    "--muted": muted,
    "--line": line,
    "--accent": accent,
    "--neon": a.accent,
    "--accent-ink": accentInk,
    "--accent-soft": mix(base, accent, 0.16),
    "--accent-dark": accentDark,
    "--accent-hi": accentHi,
    "--accent-btn": accentBtn,
    "--accent-btn-ink": btnInk,
    "--neon-ink": neonInk,
    "--danger": STATUS[a.style]?.[mode].danger ?? (mode === "dark" ? "#ff7b7b" : "#c53030"),
    "--ok": STATUS[a.style]?.[mode].ok ?? (mode === "dark" ? "#5fd394" : "#2f855a"),
    "--warn": warn,
    "--warn-ink": inkOn(warn),
    "--depth": String(Math.min(2, Math.max(0, a.depth))),
    "--font-size": `${Math.min(22, Math.max(12, a.fontSize))}px`,
    "--font-family": a.fontFamily
      ? `"${a.fontFamily.replace(/"/g, "")}", system-ui, sans-serif`
      : (fonts?.body ?? "system-ui, 'Segoe UI', Ubuntu, sans-serif"),
    "--font-mono": fonts?.mono ?? "ui-monospace, 'JetBrains Mono', 'DejaVu Sans Mono', monospace",
    "--font-num": fonts?.num ?? "inherit",
    "--font-head": a.fontFamily
      ? `"${a.fontFamily.replace(/"/g, "")}", system-ui, sans-serif`
      : (fonts?.head ?? fonts?.body ?? "inherit"),
    "--term-bg": term?.bg ?? card,
    "--term-ink": term?.ink ?? ink,
    "--radius": a.style === "winter" ? WINTER_RADIUS[mood] : (RADIUS[a.style] ?? "18px"),
    "--accent2": a.accent2,
    "--accent2-ink": inkOn(a.accent2),
    "--accent-text": accentText,
    "--fx": clamp01(a.effects),
    "--glow": clamp01(a.glow),
    "--texture": clamp01(a.texture),
    "--motion": a.reduceMotion ? "0s" : "0.18s",
  };
}

const RADIUS: Partial<Record<StyleId, string>> = {
  b: "12px",
  cyber: "4px",
  diesel: "22px",
  matrix: "16px",
  glass: "24px",
  cathedral: "6px",
  heraldic: "2px",
  grimoire: "10px",
  citadel: "9px",
  hunter: "10px",
};
/**
 * Minimum contrast of accent text on a light background (3:1 by default). Heraldic writes large timers and titles in
 * gold and Grimoire writes rubrics, timers and drop caps in the accent, so both need 4.5:1.
 */
const ACCENT_TEXT_MIN: Partial<Record<StyleId, number>> = {
  heraldic: 4.5,
  grimoire: 4.5,
  citadel: 4.5,
  winter: 7,
  hunter: 4.5,
};
/** Winter Forest corners per mood: Fog pills, Frost nearly square, Dusk soft. */
const WINTER_RADIUS: Record<WinterMood, string> = { fog: "18px", frost: "4px", dusk: "14px" };
/** What to darken the accent towards in light themes: Heraldic gold — towards warm bronze, Grimoire amethyst — towards iron
 *  ink, not grey. */
const ACCENT_SHADE: Partial<Record<StyleId, string>> = {
  heraldic: "#2b1d05",
  grimoire: "#140a22",
  citadel: "#02262c",
  winter: "#0b1119",
  hunter: "#2a1204",
};
/** What to lighten the accent towards in dark themes (default — warm ivory): Grimoire — cold moon silver. */
const ACCENT_LIFT: Partial<Record<StyleId, string>> = {
  grimoire: "#f4efff",
  citadel: "#effcff",
  winter: "#f5f8fb",
  hunter: "#fff0d8",
};
/** Dark label on a light gem (primary button): Grimoire — ink, Citadel — black ice. */
const GEM_DARK_INK: Partial<Record<StyleId, string>> = { citadel: "#03161b", winter: "#0d1320", hunter: "#1c0f05" };
/** Styles where the light-theme gem is the darkened accent (not the pure one). */
const GEM_FROM_TEXT: ReadonlySet<StyleId> = new Set<StyleId>(["citadel", "winter", "hunter"]);
/** The style's own "Done" / "Not done" colours (Grimoire — mint and pink on obsidian, emerald and garnet on stone). */
const STATUS: Partial<Record<StyleId, Record<"light" | "dark", { ok: string; danger: string }>>> = {
  grimoire: { dark: { ok: "#86d1b4", danger: "#ff8597" }, light: { ok: "#1f6b52", danger: "#a3243a" } },
  // Ice Citadel: green aurora and frost pink on ice; emerald and garnet on white ice.
  citadel: { dark: { ok: "#72f2ad", danger: "#ff93a3" }, light: { ok: "#0a7448", danger: "#ad1f38" } },
  // Winter Forest: muted pine and cold cranberry — no bright spots in the monochrome.
  winter: { dark: { ok: "#9ad8b8", danger: "#ffb1b5" }, light: { ok: "#145c3c", danger: "#9a2033" } },
  // Demon Hunter: moss and fresh blood by candlelight; the same, darker, on parchment.
  hunter: { dark: { ok: "#a5c98a", danger: "#ff8a7c" }, light: { ok: "#3a5a1c", danger: "#98211f" } },
};
/** Fixed Grimoire colours in CSS that text is written on (grimoire.css): the timer digit capsule and the "waiting for you" amber. */
export const GRIMOIRE_FIXED = {
  timer: { dark: { bg: "#050308" }, light: { bg: "#2a2131", ink: "#efe6ff" } },
  wait: { dark: "#ffb86b", light: "#8a4a00" },
} as const;
/** Ice Citadel: cards are translucent ice with the aurora shining through. These are the
 *  brightest points of the layers (colour and opacity at full glow and effect strength), to measure text contrast where
 *  the aurora is strongest. The same numbers draw the layers: curtains — citadelArt.ts, card ice and the top card's aurora —
 *  citadel.css (a test cross-checks them). */
export const CITADEL_ICE = {
  dark: {
    /** Brightest spot of the background — the turquoise glow at the top of the window. */
    sky: "#133241",
    /** Aurora curtains: the brightest colour of a band and its opacity in the drawing. */
    curtains: [
      ["#e0fff2", 0.85],
      ["#efe6ff", 0.8],
      ["#6fe8ff", 0.7],
    ],
    /** Maximum opacity of a curtain layer (full glow). */
    curtainMax: 0.9,
    /** Card ice at its most transparent spot (top). */
    pane: ["#0a1a2a", 0.82],
    /** Aurora flowing in the top card behind the title, and the shading right under the title. */
    banner: [
      ["#6effc8", 0.55],
      ["#a082ff", 0.55],
      ["#50d2ff", 0.45],
    ],
    scrim: ["#03090f", 0.66],
  },
  light: {
    sky: "#ffffff",
    curtains: [
      ["#93ecc8", 0.6],
      ["#ffbfdc", 0.5],
      ["#ffe3a8", 0.5],
    ],
    curtainMax: 0.9,
    pane: ["#ffffff", 0.74],
    banner: [
      ["#78e6d2", 0.45],
      ["#c8aaff", 0.45],
      ["#ffd2a0", 0.4],
    ],
    scrim: ["#ffffff", 0.62],
  },
} as const;
/** Worst (brightest) Citadel surfaces with text on them: card ice over all curtains combined, and the top card
 *  under the title (ice → card aurora → shading). */
export function citadelSurfaces(mode: "light" | "dark"): string[] {
  const c = CITADEL_ICE[mode];
  const over = (base: string, layers: readonly (readonly [string, number])[], k = 1) =>
    layers.reduce((acc, [col, a]) => mix(acc, col, a * k), base);
  const pane = over(over(c.sky, c.curtains, c.curtainMax), [c.pane]);
  const title = over(over(pane, c.banner), [c.scrim]);
  return [pane, title];
}
/** Fixed Citadel colours in CSS used for text: the "urgent" ember (only for urgent markers) and aurora violet
 *  (weekends in the calendar, "scheduled"). */
export const CITADEL_FIXED = {
  ember: { dark: "#ffb56e", light: "#9a4c00" },
  violet: { dark: "#b7a4ff", light: "#5a3fcb" },
} as const;
/** Extra surfaces where accent text is written (besides the background and card). */
const ACCENT_SURFACES: Partial<Record<StyleId, Record<"light" | "dark", string[]>>> = {
  grimoire: { light: [GRIMOIRE_VELLUM.light], dark: [GRIMOIRE_VELLUM.dark] },
  citadel: { light: citadelSurfaces("light"), dark: citadelSurfaces("dark") },
};

export function normalizeAppearance(raw: unknown): Appearance {
  const r = (raw && typeof raw === "object" ? raw : {}) as Partial<Appearance>;
  const out = { ...DEFAULT_APPEARANCE, ...r };
  if (!STYLES.includes(out.style)) out.style = "a";
  if (!/^#[0-9a-fA-F]{6}$/.test(out.accent2)) out.accent2 = DEFAULT_APPEARANCE.accent2;
  if (!["block", "bar", "underline"].includes(out.cursor)) out.cursor = "block";
  out.cursorBlink = out.cursorBlink === true;
  if (!["system", "light", "dark"].includes(out.theme)) out.theme = "system";
  if (!/^#[0-9a-fA-F]{6}$/.test(out.accent)) out.accent = DEFAULT_APPEARANCE.accent;
  const num = (v: unknown, d: number) => (typeof v === "number" && Number.isFinite(v) ? v : d);
  out.texture = num(out.texture, DEFAULT_APPEARANCE.texture);
  out.particles = out.particles !== false;
  out.fog = out.fog !== false;
  out.candle = out.candle !== false;
  out.aurora = out.aurora !== false;
  out.frost = out.frost !== false;
  out.triumph = out.triumph !== false;
  if (!WINTER_MOODS.includes(out.mood)) out.mood = "fog";
  out.moodAuto = out.moodAuto === true;
  // Settings saved before 0.50.0 have no per-style memory: current values stay as they are (they belong to the current
  // style), the other styles get their defaults on the first switch. Corrupted entries are discarded.
  const per: Appearance["perStyle"] = {};
  const raw2 = (r.perStyle && typeof r.perStyle === "object" ? r.perStyle : {}) as Record<string, unknown>;
  for (const [k, v] of Object.entries(raw2)) {
    if (!STYLES.includes(k as StyleId) || !v || typeof v !== "object") continue;
    const t = v as Partial<StyleTuning>;
    const d = defaultTuning(k as StyleId);
    const hex6 = (x: unknown, dd: string) => (typeof x === "string" && /^#[0-9a-fA-F]{6}$/.test(x) ? x : dd);
    per[k as StyleId] = {
      accent: hex6(t.accent, d.accent),
      accent2: hex6(t.accent2, d.accent2),
      glow: num(t.glow, d.glow),
      effects: num(t.effects, d.effects),
      depth: num(t.depth, d.depth),
      texture: num(t.texture, d.texture),
      particles: typeof t.particles === "boolean" ? t.particles : d.particles,
      fog: typeof t.fog === "boolean" ? t.fog : d.fog,
      candle: typeof t.candle === "boolean" ? t.candle : d.candle,
      aurora: typeof t.aurora === "boolean" ? t.aurora : d.aurora,
      frost: typeof t.frost === "boolean" ? t.frost : d.frost,
      triumph: typeof t.triumph === "boolean" ? t.triumph : d.triumph,
    };
  }
  out.perStyle = per;
  return out;
}

/** Apply the appearance. Colour and shadow transitions are disabled meanwhile: otherwise every element in the window
 *  animates background and shadow separately, and changing the theme or a slider costs dozens of heavy frames instead of one repaint. */
export function applyAppearance(a: Appearance, systemDark: boolean, root: HTMLElement = document.documentElement) {
  const vars = computeVars(a, systemDark);
  // Compare with the values written here earlier, not with `getPropertyValue`: the browser normalises values (quotes in
  // font names), so the theme would seem changed on every call, causing a full style recalculation and font reload.
  const last = applied.get(root) ?? {};
  const diff = Object.entries(vars).filter(([k, v]) => last[k] !== v);
  const attrs = {
    style: a.style,
    mode: resolveMode(a.theme, systemDark),
    motion: a.reduceMotion ? "reduced" : "full",
    fx: THEMED.has(a.style) && !a.reduceMotion && a.effects > 0 ? "on" : "off",
    // Winter Forest mood: the palette comes from the variables above, while backdrop, corners and selected marker come from an attribute.
    mood: a.style === "winter" ? winterMood(a) : "none",
    // Ice Citadel toggles are attributes: the aurora in the top card and frost in card corners are
    // CSS rather than ThemeFx layers, so a selector turns them off without rebuilding the DOM.
    aurora: a.aurora ? "on" : "off",
    frost: a.frost ? "on" : "off",
  };
  const attrDiff = Object.entries(attrs).filter(([k, v]) => root.dataset[k] !== v);
  if (!diff.length && !attrDiff.length) return;
  quietSwitch(root);
  for (const [k, v] of diff) root.style.setProperty(k, v);
  for (const [k, v] of attrDiff) root.dataset[k] = v;
  applied.set(root, vars);
}

/** Last written variables of each root. */
const applied = new WeakMap<HTMLElement, Record<string, string>>();

let quietTimer: ReturnType<typeof setTimeout> | undefined;
let quietFrame = 0;

/**
 * A "theme is switching" flag for two frames: CSS disables transitions (`[data-switching]`) only on elements that have
 * them, because a selector over the whole tree would turn the flag itself into two full style recalculations.
 */
function quietSwitch(root: HTMLElement) {
  root.dataset.switching = "1";
  // The previous countdown is cancelled entirely (both frames and timer): otherwise with rapid changes (a slider) it
  // would remove the flag in the middle of a new change.
  clearTimeout(quietTimer);
  if (quietFrame && typeof cancelAnimationFrame === "function") cancelAnimationFrame(quietFrame);
  const off = () => {
    delete root.dataset.switching;
  };
  if (typeof requestAnimationFrame === "function")
    quietFrame = requestAnimationFrame(() => {
      quietFrame = requestAnimationFrame(() => {
        quietFrame = 0;
        quietTimer = setTimeout(off, 0);
      });
    });
  else quietTimer = setTimeout(off, 50);
}
