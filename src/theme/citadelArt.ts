// Artwork for the "Ice Citadel" style: aurora curtains, silver gothic tracery in the corners,
// frost, ice crack, ice rose window, icicles, keystone gem, ice crystal, wolf, ice texture. Everything is generated
// deterministically (no Math.random), identical on every run and in tests. Single-colour drawings (snowflake, rose,
// crack) are CSS masks; the element background supplies the colour, so they follow the accent and theme. The rest are coloured
// (silver follows the theme, aurora follows CITADEL_ICE in tokens.ts: a test uses the same numbers to measure text contrast over the aurora).
import { dataUri, hash } from "./grimoireArt";
import { CITADEL_ICE } from "./tokens";

type Mode = "light" | "dark";
const f = (n: number) => (Math.abs(n) < 0.005 ? "0" : n.toFixed(2).replace(/\.?0+$/, ""));
const svg = (vb: string, body: string, extra = "") =>
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${vb}"${extra}>${body}</svg>`;

/** Silver: "polished platinum", light highlights and cold grey shadows; darker on light theme so it reads on the ice. */
const SILVER: Record<Mode, string[]> = {
  dark: ["#4c5f6d", "#e2f0f8", "#7f95a4", "#f8fcff", "#5d7382", "#b7cad6"],
  light: ["#5d7484", "#c9d9e4", "#6f8899", "#f4f9fc", "#58707f", "#9fb4c2"],
};
const silver = (id: string, mode: Mode, x2 = "1", y2 = "1") =>
  `<linearGradient id="${id}" x1="0" y1="0" x2="${x2}" y2="${y2}">${SILVER[mode].map((c, i) => `<stop offset="${f(i / 5)}" stop-color="${c}"/>`).join("")}</linearGradient>`;
/** Ice gem: turquoise at the bottom → violet at the top (aurora colours) with an accent highlight. */
const aurV = (id: string, gem: string) =>
  `<linearGradient id="${id}" x1="0" y1="1" x2="0" y2="0"><stop offset="0" stop-color="#72f2ad"/><stop offset=".45" stop-color="${gem}"/><stop offset="1" stop-color="#8a73ff"/></linearGradient>`;

/**
 * Corner tracery 46×46 (top-left; `flipX`/`flipY` mirror it): double arc, trefoil curl, small diamond and icicle teeth
 * on the edges. CSS draws the frame line between the corners.
 */
export function tracery(flipX: boolean, flipY: boolean, mode: Mode = "dark"): string {
  const t = `translate(${flipX ? 46 : 0} ${flipY ? 46 : 0}) scale(${flipX ? -1 : 1} ${flipY ? -1 : 1})`;
  return svg(
    "0 0 46 46",
    `<defs>${silver("s", mode)}</defs><g transform="${t}" fill="none" stroke="url(#s)" stroke-linecap="round">` +
      `<path d="M2.5 44V14Q2.5 2.5 14 2.5H44" stroke-width="1.6"/><path d="M7 44V17Q7 7 17 7H44" stroke-width=".7" opacity=".7"/>` +
      `<path d="M7 28C13 28 17 24 17 17C24 17 28 13 28 7" stroke-width=".9"/>` +
      `<path d="M13 8.5L15.6 13L13 17.5L10.4 13Z" fill="url(#s)" stroke="none"/>` +
      `<path d="M30 2.5l1.4 5 1.4-5M37 2.5l1 3.2 1-3.2M2.5 30l5 1.4-5 1.4M2.5 37l3.2 1-3.2 1" fill="url(#s)" stroke-width=".5"/></g>`,
  );
}

/** Heading snowflake (single-colour mask). */
export function flake(): string {
  return svg(
    "0 0 24 24",
    `<g fill="none" stroke="black" stroke-width="1.6" stroke-linecap="round"><path d="M12 2V22M3.3 7L20.7 17M3.3 17L20.7 7"/>` +
      `<path d="M9.5 3.8L12 6l2.5-2.2M9.5 20.2L12 18l2.5 2.2M3.6 10.6l3.2-1.1-.6-3.3M20.4 13.4l-3.2 1.1.6 3.3M3.6 13.4l3.2 1.1-.6 3.3M20.4 10.6l-3.2-1.1.6-3.3"/></g>`,
  );
}

/** Divider under a list heading (240×14): two silver lines fading to the edges with a snowflake in the middle. */
export function divider(mode: Mode = "dark"): string {
  const c = mode === "dark" ? "#b9cfdc" : "#5d7484";
  const arms = [0, 60, 120]
    .map(
      (r) => `<path transform="rotate(${r} 120 7)" d="M120 1.5V12.5M118 3.2L120 5 122 3.2M118 10.8L120 9 122 10.8"/>`,
    )
    .join("");
  return svg(
    "0 0 240 14",
    `<defs><linearGradient id="l" x1="0" x2="1"><stop offset="0" stop-color="${c}" stop-opacity="0"/><stop offset="1" stop-color="${c}" stop-opacity=".55"/></linearGradient>` +
      `<linearGradient id="r" x1="1" x2="0"><stop offset="0" stop-color="${c}" stop-opacity="0"/><stop offset="1" stop-color="${c}" stop-opacity=".55"/></linearGradient></defs>` +
      `<path d="M8 7H106" stroke="url(#l)"/><path d="M134 7H232" stroke="url(#r)"/><g fill="none" stroke="${c}" stroke-width="1.1" stroke-linecap="round">${arms}</g>`,
  );
}

/** Keystone gem between the top card and the content card: a hexagonal crystal in a silver setting, hanging line. */
export function keyGem(mode: Mode = "dark", gem = "#5fe3d4"): string {
  return svg(
    "-80 -16 160 32",
    `<defs>${silver("s", mode, "1", "0")}${aurV("a", gem)}</defs>` +
      `<path d="M-78 0H-20M20 0H78" stroke="url(#s)" stroke-width="1" opacity=".75"/>` +
      `<path d="M0-15L13-7.5V7.5L0 15L-13 7.5V-7.5Z" fill="url(#a)" stroke="url(#s)" stroke-width="1.3"/>` +
      `<path d="M0-15V15M-13-7.5L13 7.5M13-7.5L-13 7.5" stroke="rgba(255,255,255,.45)" stroke-width=".6"/>` +
      `<path d="M0-15L13-7.5L0 0Z" fill="rgba(255,255,255,.38)"/>`,
  );
}

/** Logo hexagon (ice crystal behind the app mark). */
export function logoHex(mode: Mode = "dark", gem = "#5fe3d4"): string {
  const fill = mode === "dark" ? "rgba(140,220,240,.16)" : "rgba(255,255,255,.75)";
  return svg(
    "0 0 46 52",
    `<defs>${silver("s", mode)}${aurV("a", gem)}</defs>` +
      `<path d="M23 1L45 13V39L23 51L1 39V13Z" fill="${fill}" stroke="url(#s)" stroke-width="1.4"/>` +
      `<path d="M23 1L45 13L23 26Z" fill="rgba(255,255,255,.16)"/><path d="M23 51L1 39L23 26Z" fill="url(#a)" opacity=".18"/>`,
  );
}

/** Ice crystal for the selected section and the page emblem (see shard). */
export function shard(mode: Mode = "dark", gem = "#5fe3d4"): string {
  // Ice crystal (hexagonal prism with sharp ends) marks the selected section and the page emblem: its own shape, not the
  // Cathedral window. Facets are light/dark stripes, with the aurora glowing inside.
  return svg(
    "0 0 44 52",
    `<defs>${silver("s", mode)}<linearGradient id="g" x1="0" y1="1" x2=".35" y2="0">` +
      `<stop offset="0" stop-color="#2fb98a"/><stop offset=".35" stop-color="${gem}"/><stop offset=".75" stop-color="#4f55c8"/><stop offset="1" stop-color="#7b4fd0"/></linearGradient></defs>` +
      `<path d="M22 1L37 13V39L22 51 7 39V13Z" fill="url(#g)" stroke="url(#s)" stroke-width="1.4" stroke-linejoin="round"/>` +
      `<path d="M22 1L16 13V39L22 51M22 1L28 13V39L22 51" fill="none" stroke="rgba(230,248,255,.38)" stroke-width=".7"/>` +
      `<path d="M7 13H37M7 39H37" stroke="rgba(230,248,255,.22)" stroke-width=".6"/>` +
      `<path d="M7 13L16 13 16 39 7 39Z" fill="rgba(255,255,255,.16)"/><path d="M28 13L37 13 37 39 28 39Z" fill="rgba(0,10,30,.18)"/>` +
      `<path d="M18.5 16L20 36" stroke="rgba(255,255,255,.55)" stroke-width="1" stroke-linecap="round"/>`,
  );
}

/**
 * Wolf as the selected-section mark: an original faceted front-facing wolf head made of ice and silver, eyes in the
 * accent colour. The left half is defined by facets, the right is a shaded mirror (light from the top left). viewBox
 * 106×115.
 */
const WOLF_P: Record<string, [number, number]> = {
  earT: [19, 1],
  earI: [35, 25],
  earO: [14, 34],
  earM: [25, 19],
  earIn: [27, 27],
  top: [50, 21],
  brow: [40, 40],
  fore: [50, 34],
  gem: [50, 30],
  r1: [9, 44],
  r1o: [1, 50],
  r2: [8, 58],
  r2o: [0, 67],
  r3: [12, 72],
  r3o: [6, 84],
  jaw: [26, 90],
  chin: [50, 112],
  cheek: [9, 44],
  tuft: [12, 72],
  eyeO: [26, 43],
  eyeI: [41, 50],
  eyeB: [34, 50],
  sn1: [44, 58],
  sn2: [45, 82],
  noseL: [44, 91],
  noseB: [50, 99],
  mid: [50, 56],
  mid2: [50, 84],
  cm: [23, 58],
  cl: [32, 74],
  mouth: [41, 100],
};
const WOLF_T: [string[], number][] = [
  [["earT", "earM", "earO"], 0.62],
  [["earT", "earI", "earM"], 0.88],
  [["earM", "earIn", "earO"], 0.18],
  [["earM", "earI", "earIn"], 0.25],
  [["earI", "top", "fore"], 0.92],
  [["earI", "fore", "brow"], 0.55],
  [["earO", "earIn", "brow"], 0.42],
  [["earIn", "earI", "brow"], 0.5],
  [["earO", "brow", "eyeO"], 0.2],
  [["earO", "eyeO", "r1"], 0.34],
  [["r1", "r1o", "r2"], 0.46],
  [["r1", "eyeO", "cm"], 0.4],
  [["r1", "cm", "r2"], 0.3],
  [["r2", "r2o", "r3"], 0.36],
  [["r2", "cm", "r3"], 0.24],
  [["eyeO", "eyeB", "cm"], 0.16],
  [["eyeI", "brow", "fore"], 0.3],
  [["eyeI", "fore", "mid"], 0.78],
  [["eyeI", "mid", "sn1"], 0.66],
  [["eyeB", "eyeI", "sn1"], 0.44],
  [["eyeB", "sn1", "cm"], 0.52],
  [["cm", "sn1", "cl"], 0.58],
  [["cm", "cl", "r3"], 0.32],
  [["r3", "r3o", "jaw"], 0.22],
  [["sn1", "mid", "mid2"], 0.95],
  [["sn1", "mid2", "sn2"], 0.76],
  [["cl", "sn1", "sn2"], 0.5],
  [["r3", "cl", "jaw"], 0.28],
  [["cl", "sn2", "jaw"], 0.4],
  [["sn2", "mid2", "noseL"], 0.7],
  [["jaw", "sn2", "mouth"], 0.3],
  [["sn2", "noseL", "mouth"], 0.46],
  [["mouth", "noseL", "noseB"], 0.38],
  [["jaw", "mouth", "chin"], 0.18],
  [["mouth", "noseB", "chin"], 0.26],
];
export function wolf(mode: Mode = "dark", gem = "#5fe3d4"): string {
  const hsl = (t: number) =>
    mode === "dark"
      ? `hsl(191 ${f((0.35 - 0.2 * t) * 100)}% ${f((0.16 + 0.62 * t) * 100)}%)`
      : `hsl(198 ${f((0.3 - 0.15 * t) * 100)}% ${f((0.3 + 0.52 * t) * 100)}%)`;
  const m = (p: [number, number]): [number, number] => [100 - p[0], p[1]];
  const path = (ps: [number, number][]) => "M" + ps.map(([x, y]) => `${f(x)} ${f(y)}`).join("L") + "Z";
  const faces: string[] = [];
  const edges: string[] = [];
  for (const [names, t] of WOLF_T) {
    const l = names.map((n) => WOLF_P[n]);
    faces.push(
      `<path d="${path(l)}" fill="${hsl(t)}"/>`,
      `<path d="${path(l.map(m))}" fill="${hsl(Math.max(0, t - 0.14))}"/>`,
    );
    edges.push(path(l), path(l.map(m)));
  }
  const side = ["earO", "r1", "r1o", "r2", "r2o", "r3", "r3o", "jaw"].map((n) => WOLF_P[n]);
  const sil = [
    WOLF_P.earT,
    WOLF_P.earI,
    WOLF_P.top,
    m(WOLF_P.earI),
    m(WOLF_P.earT),
    ...side.map(m),
    WOLF_P.chin,
    ...[...side].reverse(),
  ];
  const eye = [WOLF_P.eyeO, WOLF_P.eyeI, WOLF_P.eyeB];
  const [nl, nb] = [WOLF_P.noseL, WOLF_P.noseB];
  const line = mode === "dark" ? "rgba(225,245,255,.28)" : "rgba(255,255,255,.55)";
  return svg(
    "-3 -1 106 115",
    `<defs>${silver("s", mode)}<filter id="gl" x="-1" y="-1" width="3" height="3"><feGaussianBlur stdDeviation="1.2" result="b"/>` +
      `<feMerge><feMergeNode in="b"/><feMergeNode in="SourceGraphic"/></feMerge></filter></defs>` +
      faces.join("") +
      `<path d="${edges.join("")}" fill="none" stroke="${line}" stroke-width=".55" stroke-linejoin="round"/>` +
      `<path d="${path(sil)}" fill="none" stroke="url(#s)" stroke-width="1.6" stroke-linejoin="round"/>` +
      `<path d="M${f(nl[0])} ${f(nl[1])}L${f(100 - nl[0])} ${f(nl[1])}L50 ${f(nb[1])}Z" fill="#0b1622"/>` +
      `<path d="${path(eye)}" fill="${gem}" filter="url(#gl)"/><path d="${path(eye.map(m))}" fill="${gem}" filter="url(#gl)"/>`,
  );
}

/** Corner frost (top-left, 240×240): crystal trees growing from the corner, branches with spikes, side branches and snowflakes.
 *  `color` is the frost colour for the theme; the rime halo under the branches uses the same colour, barely visible. */
export function frost(color: string): string {
  const main: string[] = [];
  const barbs: string[] = [];
  const grow = (x: number, y: number, a: number, len: number, depth: number, seed: number) => {
    const pts = [`M${f(x)} ${f(y)}`];
    let cx = x,
      cy = y,
      ang = a;
    const steps = Math.floor(len / 5);
    for (let i = 1; i <= steps; i++) {
      ang += (hash(seed, i) - 0.5) * 0.22;
      cx += Math.cos(ang) * 5;
      cy += Math.sin(ang) * 5;
      pts.push(`L${f(cx)} ${f(cy)}`);
      // Spikes in pairs at ±55° every two steps, getting shorter towards the end of the branch.
      if (i % 2 === 0) {
        const b = (1 - i / steps) * (depth ? 7 : 11) + 1.5;
        for (const s of [-1, 1])
          barbs.push(`M${f(cx)} ${f(cy)}l${f(Math.cos(ang + s * 0.95) * b)} ${f(Math.sin(ang + s * 0.95) * b)}`);
      }
      // Side branch.
      if (depth < 2 && i > 3 && i % 6 === 0 && hash(seed, 50 + i) > 0.35) {
        const side = hash(seed, 70 + i) > 0.5 ? 1 : -1;
        grow(
          cx,
          cy,
          ang + side * (0.6 + hash(seed, 90 + i) * 0.35),
          len * (0.32 + hash(seed, 110 + i) * 0.18),
          depth + 1,
          seed * 13 + i,
        );
      }
    }
    main.push(pts.join(""));
  };
  for (let k = 0; k < 9; k++) grow(0, 0, 0.04 + (k / 8) * 1.49, 120 + hash(k, 3) * 70, 0, k + 1);
  const stars = [
    [57, 35, 3.4],
    [55, 136, 4],
    [43, 156, 5.4],
    [146, 50, 5],
  ]
    .map(([x, y, r]) =>
      [0, 60, 120]
        .map((d) => {
          const a = (d * Math.PI) / 180;
          return `M${f(x - Math.cos(a) * r)} ${f(y - Math.sin(a) * r)}L${f(x + Math.cos(a) * r)} ${f(y + Math.sin(a) * r)}`;
        })
        .join(""),
    )
    .join("");
  return svg(
    "0 0 240 240",
    `<defs><radialGradient id="r" cx="0" cy="0" r="1"><stop offset="0" stop-color="${color}" stop-opacity=".3"/>` +
      `<stop offset=".5" stop-color="${color}" stop-opacity=".08"/><stop offset="1" stop-color="${color}" stop-opacity="0"/></radialGradient></defs>` +
      `<path d="M0 0H192A192 192 0 0 1 0 192Z" fill="url(#r)"/>` +
      `<g fill="none" stroke="${color}" stroke-linecap="round"><path d="${main.join("")}" stroke-width="1.05" opacity=".95"/>` +
      `<path d="${barbs.join("")}" stroke-width=".6" opacity=".8"/><path d="${stars}" stroke-width=".7" opacity=".7"/></g>`,
  );
}

/** Ice crack from the impact point (200×200, centre = point): nine rays with kinks and side cracks,
 *  a ring of chips and a flash in the centre. Single-colour (colour is set in CSS). */
export function crack(): string {
  const rays: string[] = [];
  const sides: string[] = [];
  for (let i = 0; i < 9; i++) {
    let a = (i / 9) * Math.PI * 2 + (hash(i, 1) - 0.5) * 0.5,
      x = 100,
      y = 100;
    const pts = ["M100 100"];
    const n = 6 + Math.floor(hash(i, 2) * 4);
    for (let j = 0; j < n; j++) {
      a += (hash(i, 10 + j) - 0.5) * 0.7;
      const step = 8 + hash(i, 20 + j) * 6;
      x += Math.cos(a) * step;
      y += Math.sin(a) * step;
      pts.push(`L${f(x)} ${f(y)}`);
      if (j > 1 && hash(i, 30 + j) > 0.55) {
        const b = a + (hash(i, 40 + j) > 0.5 ? 1 : -1) * (0.7 + hash(i, 50 + j) * 0.5),
          l = 6 + hash(i, 60 + j) * 12;
        sides.push(`M${f(x)} ${f(y)}l${f(Math.cos(b) * l)} ${f(Math.sin(b) * l)}`);
      }
    }
    rays.push(pts.join(""));
  }
  const ring: string[] = [];
  for (let i = 0; i < 10; i++) {
    const a0 = (i / 10) * Math.PI * 2 + hash(i, 80) * 0.3,
      a1 = a0 + 0.3 + hash(i, 81) * 0.2,
      r = 24 + hash(i, 82) * 22;
    ring.push(
      `M${f(100 + Math.cos(a0) * r)} ${f(100 + Math.sin(a0) * r)}L${f(100 + Math.cos(a1) * (r + 3))} ${f(100 + Math.sin(a1) * (r + 3))}`,
    );
  }
  return svg(
    "0 0 200 200",
    `<defs><radialGradient id="r"><stop offset="0" stop-color="black"/><stop offset=".5" stop-color="black" stop-opacity=".6"/>` +
      `<stop offset="1" stop-color="black" stop-opacity="0"/></radialGradient></defs><circle cx="100" cy="100" r="16" fill="url(#r)"/>` +
      `<g fill="none" stroke="black" stroke-linecap="round" stroke-linejoin="round"><path d="${rays.join("")}${sides.join("")}" stroke-width="1.3"/>` +
      `<path d="${ring.join("")}" stroke-width=".8" opacity=".7"/></g>`,
  );
}

/** Ice rose window (200×200): two circles, 12 pointed petals, 12 small circles, a snowflake heart with a
 *  hexagram. Single-colour mask: spins for "agent working", smoulders like an ember for "waiting", terminal watermark. */
export function rose(): string {
  const petals: string[] = [];
  const circles: string[] = [];
  for (let i = 0; i < 12; i++) {
    const r = i * 30;
    petals.push(
      `<path transform="rotate(${r} 100 100)" d="M93.5 76V36Q93.5 22 100 15 106.5 22 106.5 36V76Z" fill="black" fill-opacity=".06" stroke-width="1.5"/>` +
        `<path transform="rotate(${r} 100 100)" d="M100 72V40" stroke-width=".6" opacity=".6"/>`,
    );
    const a = ((i * 30 + 15) * Math.PI) / 180;
    circles.push(
      `<circle cx="${f(100 + Math.sin(a) * 80)}" cy="${f(100 - Math.cos(a) * 80)}" r="5.5" stroke-width="1.1"/>`,
    );
  }
  const arms = [0, 60, 120, 180, 240, 300]
    .map(
      (r) =>
        `<path transform="rotate(${r} 100 100)" d="M100 100V73M100 86l-6-6M100 86l6-6M100 79l-4-4M100 79l4-4" stroke-width="1.3"/>`,
    )
    .join("");
  return svg(
    "0 0 200 200",
    `<g fill="none" stroke="black" stroke-linecap="round"><circle cx="100" cy="100" r="97" stroke-width="2.4"/>` +
      `<circle cx="100" cy="100" r="89" stroke-width=".9" opacity=".7"/>${petals.join("")}${circles.join("")}` +
      `<circle cx="100" cy="100" r="30" stroke-width="1.6"/>${arms}<path d="M100 82L115.6 109H84.4ZM100 118L84.4 91H115.6Z" stroke-width=".8" opacity=".75"/>` +
      `<circle cx="100" cy="100" r="5" fill="black" stroke="none"/></g>`,
  );
}

/** Icicles above the terminal (1000×22): an uneven row of triangles of different lengths, ice as a downward gradient. */
export function icicles(mode: Mode = "dark"): string {
  const pts: string[] = ["M0 0"];
  let x = 0,
    i = 0;
  while (x < 1000) {
    const w = 6 + hash(i, 1) * 9,
      d = hash(i, 2) > 0.72 ? 12 + hash(i, 3) * 10 : 3.5 + hash(i, 4) * 7;
    pts.push(`L${f(x + w / 2)} ${f(d)}L${f(Math.min(1000, x + w))} 0`);
    x += w + hash(i, 5) * 4;
    pts.push(`L${f(Math.min(1000, x))} 0`);
    i++;
  }
  const [a, b, c] = mode === "dark" ? ["#e6f6ff", "#8fc4dc", "#5fa8c8"] : ["#d4e8f3", "#8fbfd8", "#5f9cc0"];
  return svg(
    "0 0 1000 22",
    `<defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${a}" stop-opacity=".95"/>` +
      `<stop offset=".5" stop-color="${b}" stop-opacity=".7"/><stop offset="1" stop-color="${c}" stop-opacity=".2"/></linearGradient></defs>` +
      `<path d="${pts.join("")}Z" fill="url(#g)"/>`,
    ` preserveAspectRatio="none"`,
  );
}

/** Aurora band edge: 25 points every 72 units, a smooth wave (sum of sines, deterministic from seed). */
export function curtainEdge(seed: number, y0: number, amp: number): number[] {
  return Array.from(
    { length: 25 },
    (_, i) =>
      y0 +
      amp *
        (Math.sin(i * 0.55 + seed * 1.7) * 0.6 + Math.sin(i * 0.23 + seed * 3.1) * 0.4 + (hash(seed, i) - 0.5) * 0.15),
  );
}

/**
 * Curtain bands: [offset, colour, opacity] top to bottom. The brightest is near the bottom edge of the band (where a
 * real aurora has the curtain's "skirt"). Each curtain's highest opacity and lightest colour are in CITADEL_ICE (the
 * contrast test computes exactly those and checks them against this table).
 */
export const CURTAIN_STOPS: Record<Mode, [number, string, number][][]> = {
  dark: [
    [
      [0, "#2de0b0", 0],
      [0.4, "#2fdcb0", 0.35],
      [0.68, "#5fffc0", 0.85],
      [0.78, "#e0fff2", 0.85],
      [0.9, "#2de0b0", 0.25],
      [1, "#2de0b0", 0],
    ],
    [
      [0, "#7a5cff", 0],
      [0.4, "#8d6bff", 0.35],
      [0.68, "#b292ff", 0.8],
      [0.78, "#efe6ff", 0.6],
      [0.9, "#7a5cff", 0.22],
      [1, "#7a5cff", 0],
    ],
    [
      [0, "#1fb6d8", 0],
      [0.45, "#2fc3e0", 0.28],
      [0.75, "#6fe8ff", 0.7],
      [1, "#1fb6d8", 0],
    ],
  ],
  light: [
    [
      [0, "#7fd6e0", 0],
      [0.45, "#7fdcd2", 0.35],
      [0.75, "#93ecc8", 0.6],
      [1, "#7fd6e0", 0],
    ],
    [
      [0, "#c6b6ff", 0],
      [0.45, "#c9b6ff", 0.4],
      [0.75, "#ffbfdc", 0.5],
      [1, "#c6b6ff", 0],
    ],
    [
      [0, "#ffe3a8", 0],
      [0.45, "#ffe0a0", 0.35],
      [0.75, "#a8dcff", 0.5],
      [1, "#ffe3a8", 0],
    ],
  ],
};

/** Aurora curtain (1440×900, stretched over the layer): a band with a vertical gradient and blur, with vertical
 *  rays over it. Colours from CURTAIN_STOPS. */
export function curtain(i: 0 | 1 | 2, mode: Mode = "dark"): string {
  const alpha = CITADEL_ICE[mode].curtains[i][1];
  const top = curtainEdge(i + 1, [40, -30, 180][i], [70, 90, 60][i]);
  const bot = curtainEdge(i + 7, [300, 230, 430][i], [40, 60, 45][i]);
  const xs = top.map((_, k) => -144 + k * 72);
  const d = `M${xs.map((x, k) => `${x} ${f(top[k])}`).join("L")}L${xs
    .map((x, k) => [x, f(bot[k])])
    .reverse()
    .map(([x, y]) => `${x} ${y}`)
    .join("L")}Z`;
  const stops = CURTAIN_STOPS[mode][i]
    .map(([o, c, a]) => `<stop offset="${f(o)}" stop-color="${c}" stop-opacity="${f(a)}"/>`)
    .join("");
  return svg(
    "0 0 1440 900",
    `<defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1">${stops}</linearGradient>` +
      `<filter id="b" x="-10%" y="-30%" width="120%" height="160%"><feGaussianBlur stdDeviation="16 18"/></filter>` +
      `<filter id="b2" x="-10%" y="-30%" width="120%" height="160%"><feGaussianBlur stdDeviation="2.2"/></filter>` +
      `<pattern id="p" width="31" height="10" patternUnits="userSpaceOnUse"><rect x="2" width="2" height="10" fill="#fff" opacity=".5"/>` +
      `<rect x="9" width="1" height="10" fill="#fff" opacity=".3"/><rect x="14" width="3" height="10" fill="#fff" opacity=".4"/>` +
      `<rect x="22" width="1.5" height="10" fill="#fff" opacity=".55"/><rect x="27" width="1" height="10" fill="#fff" opacity=".28"/></pattern>` +
      `<linearGradient id="mg" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity="0"/><stop offset=".7" stop-color="#fff" stop-opacity=".9"/>` +
      `<stop offset="1" stop-color="#fff" stop-opacity="0"/></linearGradient><mask id="m" maskContentUnits="objectBoundingBox"><rect width="1" height="1" fill="url(#mg)"/></mask></defs>` +
      `<g filter="url(#b)"><path d="${d}" fill="url(#g)"/></g>` +
      `<g filter="url(#b2)" mask="url(#m)" opacity="${f(mode === "dark" ? alpha * 0.45 : alpha * 0.5)}"><path d="${d}" fill="url(#p)"/></g>`,
    ` preserveAspectRatio="none"`,
  );
}

/** Ice texture (300×300 tile): cloudy haze and fine rime (noise). */
export function iceTile(mode: Mode = "dark"): string {
  const [r, g, b, a] = mode === "dark" ? [".5", ".8", "1", ".5"] : [".35", ".55", ".7", ".35"];
  return svg(
    "0 0 300 300",
    `<filter id="m" x="0" y="0" width="100%" height="100%"><feTurbulence type="fractalNoise" baseFrequency=".012 .02" numOctaves="3" seed="9" stitchTiles="stitch"/>` +
      `<feColorMatrix values="0 0 0 0 ${r} 0 0 0 0 ${g} 0 0 0 0 ${b} 0 0 0 ${a} -.22"/></filter>` +
      `<filter id="n" x="0" y="0" width="100%" height="100%"><feTurbulence type="fractalNoise" baseFrequency=".9" numOctaves="2" seed="4" stitchTiles="stitch"/>` +
      `<feColorMatrix values="0 0 0 0 .85 0 0 0 0 .95 0 0 0 0 1 3.2 0 0 0 -2.15"/></filter>` +
      `<rect width="300" height="300" filter="url(#m)"/><rect width="300" height="300" filter="url(#n)" opacity="${mode === "dark" ? ".4" : ".55"}"/>`,
  );
}

/** Cracks and bubbles inside the ice (400×400, no repeat, different spot on different cards). */
export function inclusions(mode: Mode = "dark"): string {
  const line = mode === "dark" ? "rgba(225,245,255,.5)" : "rgba(70,120,160,.45)";
  const cracks: string[] = [];
  for (let c = 0; c < 3; c++) {
    let x = [232, 157, 281][c],
      y = [78, 152, 177][c],
      a = [-0.55, 2.8, -0.9][c];
    const pts = [`M${x} ${y}`];
    for (let j = 0; j < 8; j++) {
      a += (hash(c, j) - 0.5) * 0.6;
      x += Math.cos(a) * (10 + hash(c, 20 + j) * 9);
      y += Math.sin(a) * (10 + hash(c, 20 + j) * 9);
      pts.push(`L${f(x)} ${f(y)}`);
      if (hash(c, 40 + j) > 0.5)
        cracks.push(`M${f(x)} ${f(y)}l${f((hash(c, 60 + j) - 0.5) * 18)} ${f((hash(c, 70 + j) - 0.5) * 18)}`);
    }
    cracks.push(pts.join(""));
  }
  const bub = [
    [328, 344, 3.5],
    [356, 188, 2.5],
    [200, 236, 3],
    [86, 330, 2],
  ]
    .map(
      ([x, y, r]) =>
        `<circle cx="${x}" cy="${y}" r="${r}" fill="${mode === "dark" ? "rgba(220,245,255,.16)" : "rgba(255,255,255,.8)"}" stroke="${line}" stroke-width=".5"/>`,
    )
    .join("");
  return svg("0 0 400 400", `<path d="${cracks.join("")}" fill="none" stroke="${line}" stroke-width=".7"/>${bub}`);
}

/** CSS variables with artwork for `[data-style="citadel"]`. Masks are single-colour; silver follows the theme; gems and
 *  crystal depth use the user's accent; frost, curtains and texture follow the theme. Rewritten only when the theme or accent changes. */
export function citadelArtCss(mode: Mode = "dark", gem = "#5fe3d4"): string {
  const frostColor = mode === "dark" ? "#dceffd" : "#5f93b9";
  const v: Record<string, string> = {
    "--ic-trc-tl": dataUri(tracery(false, false, mode)),
    "--ic-trc-tr": dataUri(tracery(true, false, mode)),
    "--ic-trc-bl": dataUri(tracery(false, true, mode)),
    "--ic-trc-br": dataUri(tracery(true, true, mode)),
    "--ic-flake": dataUri(flake()),
    "--ic-div": dataUri(divider(mode)),
    "--ic-key": dataUri(keyGem(mode, gem)),
    "--ic-logo": dataUri(logoHex(mode, gem)),
    "--ic-shard": dataUri(shard(mode, gem)),
    "--ic-wolf": dataUri(wolf(mode, gem)),
    "--ic-frost": dataUri(frost(frostColor)),
    "--ic-crack": dataUri(crack()),
    "--ic-rose": dataUri(rose()),
    "--ic-icicles": dataUri(icicles(mode)),
    "--ic-cur1": dataUri(curtain(0, mode)),
    "--ic-cur2": dataUri(curtain(1, mode)),
    "--ic-cur3": dataUri(curtain(2, mode)),
    "--ic-tex": dataUri(iceTile(mode)),
    "--ic-inc": dataUri(inclusions(mode)),
  };
  return `:root[data-style="citadel"]{${Object.entries(v)
    .map(([k, x]) => `${k}:${x}`)
    .join(";")}}`;
}
