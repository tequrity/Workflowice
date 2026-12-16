// Winter Forest backdrop: a procedural forest of trunks in fog (Fog and Dusk) or of spruces with birches (Frost). The
// generator takes width and height, so on the phone the forest isn't stretched but rebuilt for the narrow window.
// Everything is deterministic (no Math.random), identical every time and in tests. Colours come from WINTER_SCENE in
// tokens.ts: a test computes text contrast on card glass using the same numbers. Layers: `full` is the whole picture
// (page background); `near` holds only the near trees, placed over the slowly drifting fog (ThemeFx), so the fog drifts
// between the trees; `soft` is a pre-blurred picture for card glass without effects (with effects the blur is real, as
// in Frosted Glass); `mist` is a drifting fog band.
import type { ArtSource } from "./artRaster";
import { dataUri, hash } from "./grimoireArt";
import { WINTER_SCENE, type WinterMood, type WinterScene } from "./tokens";

type Mode = "light" | "dark";
export type ForestPart = "full" | "near" | "soft";

/** Pseudo-random 0…1 (hash(n)). */
const h1 = (n: number) => hash(n, 1);
const r = (n: number) => Math.round(n * 10) / 10;
const svg = (w: number, h: number, body: string) =>
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" width="${w}" height="${h}" preserveAspectRatio="xMidYMid slice">${body}</svg>`;
const stop = (o: number, c: string, a = 1) =>
  `<stop offset="${o}" stop-color="${c}"${a === 1 ? "" : ` stop-opacity="${a}"`}/>`;

/**
 * A forest of trunks: four layers from far to near with branches on the two nearest, bushes at the bottom, fog and snow
 * crust between layers, snow and a vignette; in Dusk, a moon with a halo behind the trees.
 */
function trunks(s: WinterScene, w: number, h: number, part: ForestPart): string {
  const k = Math.min(1, Math.max(0.62, w / 1280));
  const trunk = (x: number, tw: number, seed: number) => {
    const lean = (h1(seed + 1.3) - 0.5) * tw * 1.6;
    const bend = (h1(seed + 2.7) - 0.5) * tw * 1.4;
    const top = -10,
      bot = h + 10;
    return `M${r(x - tw / 2)} ${bot}Q${r(x - tw * 0.42 + bend)} ${r(h * 0.5)} ${r(x - tw * 0.3 + lean)} ${top}L${r(x + tw * 0.3 + lean)} ${top}Q${r(x + tw * 0.42 + bend)} ${r(h * 0.5)} ${r(x + tw / 2)} ${bot}Z`;
  };
  const layer = (seed: number, n: number, minW: number, maxW: number) => {
    const count = Math.max(3, Math.round((n * w) / 1280));
    const xs: [number, number][] = [];
    let d = "";
    for (let i = 0; i < count; i++) {
      const x = (i + 0.15 + h1(seed * 31 + i) * 0.7) * (w / count);
      const tw = (minW + (maxW - minW) * h1(seed * 17 + i * 3.3)) * k;
      xs.push([x, tw]);
      d += trunk(x, tw, seed * 100 + i);
    }
    return { d, xs };
  };
  const L0 = layer(1, 30, 6, 15),
    L1 = layer(2, 19, 11, 24),
    L2 = layer(3, 11, 17, 34),
    L3 = layer(4, 5, 28, 56);
  const grow = (b: string[], x: number, y: number, ang: number, len: number, depth: number, seed: number) => {
    const ex = x + Math.cos(ang) * len,
      ey = y + Math.sin(ang) * len;
    const mx = (x + ex) / 2 - Math.sin(ang) * (h1(seed) - 0.5) * len * 0.22;
    const my = (y + ey) / 2 + Math.cos(ang) * (h1(seed) - 0.5) * len * 0.22;
    b[depth] += `M${r(x)} ${r(y)}Q${r(mx)} ${r(my)} ${r(ex)} ${r(ey)}`;
    if (depth === 0) return;
    const kids = 2 + (h1(seed + 5.1) > 0.6 ? 1 : 0);
    for (let j = 0; j < kids; j++) {
      const da = (j - (kids - 1) / 2) * (0.5 + h1(seed + j * 2.9) * 0.45);
      grow(b, ex, ey, ang + da, len * (0.58 + h1(seed + j * 4.1) * 0.18), depth - 1, seed * 1.7 + j * 13.1);
    }
  };
  const branches = (
    xs: [number, number][],
    seed: number,
    per: [number, number],
    minLen: number,
    maxLen: number,
    depth: number,
  ) => {
    const b: string[] = Array(depth + 1).fill("");
    xs.forEach(([x, tw], i) => {
      const n = per[0] + Math.floor(h1(seed + i * 5.5) * (per[1] - per[0] + 1));
      for (let j = 0; j < n; j++) {
        const side = h1(seed + i * 9.1 + j) > 0.5 ? 1 : -1;
        const y = h * (0.12 + h1(seed + i * 3.7 + j * 1.9) * 0.6);
        const ang = -Math.PI / 2 + side * (0.55 + h1(seed + i + j * 7.7) * 0.6);
        grow(
          b,
          x + side * tw * 0.3,
          y,
          ang,
          (minLen + (maxLen - minLen) * h1(seed + i * 2.2 + j)) * k,
          depth,
          seed + i * 41 + j * 7,
        );
      }
    });
    return b;
  };
  const sw3 = [0.7, 1.2, 1.9, 2.8, 4],
    sw2 = [0.6, 1, 1.5, 2.2];
  const b3 = branches(L3.xs, 7, [2, 3], 64, 118, 4);
  const nb = Math.max(3, Math.round((9 * w) / 1280));
  for (let i = 0; i < nb; i++) {
    const x = (i + h1(i + 70)) * (w / nb);
    for (let j = 0; j < 3; j++)
      grow(
        b3,
        x,
        h + 4,
        -Math.PI / 2 + (j - 1) * 0.55 + (h1(i * 3 + j) - 0.5) * 0.3,
        (45 + h1(i + j * 9) * 50) * k,
        3,
        900 + i * 17 + j,
      );
  }
  const b2 = branches(L2.xs, 3, [1, 2], 60, 110, 3);
  const strokes = (b: string[], sw: number[], c: string) =>
    b
      .map((d, i) =>
        d ? `<path d="${d}" fill="none" stroke="${c}" stroke-width="${r(sw[i] * k)}" stroke-linecap="round"/>` : "",
      )
      .join("");
  let ground = `M0 ${h}L0 ${r(h * 0.86)}`;
  for (let i = 1; i <= 8; i++)
    ground += `Q${r((w * (i - 0.5)) / 8)} ${r(h * (0.84 + h1(i + 300) * 0.05))} ${r((w * i) / 8)} ${r(h * (0.86 + h1(i + 400) * 0.03))}`;
  ground += `L${w} ${h}Z`;
  const grads =
    `<linearGradient id="g" x1="0" y1="0" x2="0" y2="1">${stop(0, s.ground[0], 0)}${stop(0.5, s.ground[0], s.ground[1])}${stop(1, s.ground[0], s.ground[1])}</linearGradient>` +
    `<radialGradient id="v" cx=".5" cy=".5" r=".75">${stop(0.55, s.vig[0], 0)}${stop(1, s.vig[0], s.vig[1])}</radialGradient>`;
  const near =
    `<g>${strokes(b2, sw2, s.trees[2])}<path d="${L2.d}" fill="${s.trees[2]}"/></g><path d="${ground}" fill="url(#g)"/>` +
    `<g>${strokes(b3, sw3, s.trees[3])}<path d="${L3.d}" fill="${s.trees[3]}"/></g>`;
  if (part === "near") {
    // Near trees over the fog — with the same vignette as on the full picture (only on the trunks themselves).
    return svg(
      w,
      h,
      `<defs>${grads}<clipPath id="c"><path d="${L2.d}${L3.d}"/></clipPath></defs>${near}<rect width="${w}" height="${h}" fill="url(#v)" clip-path="url(#c)"/>`,
    );
  }
  const back =
    `<defs><linearGradient id="s" x1="0" y1="0" x2="0" y2="1">${stop(0, s.sky[0])}${stop(0.55, s.sky[1])}${stop(1, s.sky[2])}</linearGradient>` +
    `<radialGradient id="l" cx=".5" cy=".45" r=".55">${stop(0, s.glow[0], s.glow[1])}${stop(1, s.glow[0], 0)}</radialGradient>` +
    `<linearGradient id="f" x1="0" y1="0" x2="0" y2="1">${stop(0, s.fog[0], 0)}${stop(0.7, s.fog[0], s.fog[1])}${stop(1, s.fog[0], s.fog[1] * 0.36)}</linearGradient>` +
    (s.moon
      ? `<radialGradient id="o" cx=".5" cy=".5" r=".5">${stop(0, s.moon[0], s.moon[1] * 0.6)}${stop(1, s.moon[0], 0)}</radialGradient>`
      : "") +
    grads;
  const moon = s.moon
    ? `<circle cx="${r(w * 0.79)}" cy="${r(h * 0.15)}" r="${r(150 * k)}" fill="url(#o)"/><circle cx="${r(w * 0.79)}" cy="${r(h * 0.15)}" r="${r(34 * k)}" fill="${s.moon[0]}" opacity="${s.moon[1]}"/>`
    : "";
  const sky =
    `<rect width="${w}" height="${h}" fill="url(#s)"/><rect width="${w}" height="${h}" fill="url(#l)"/>${moon}` +
    `<path d="${L0.d}" fill="${s.trees[0]}"/><rect width="${w}" height="${h}" fill="url(#f)"/><path d="${L1.d}" fill="${s.trees[1]}"/>` +
    `<rect width="${w}" height="${h}" fill="url(#l)" opacity=".45"/>`;
  if (part === "soft") {
    // Card glass without effects: the same picture without branches and snow (the blur erases them anyway), blurred once.
    const blur = Math.round(20 * k);
    return svg(
      w,
      h,
      `${back}<filter id="b" x="-5%" y="-5%" width="110%" height="110%"><feGaussianBlur stdDeviation="${blur}"/></filter></defs>` +
        `<g filter="url(#b)">${sky}<path d="${L2.d}" fill="${s.trees[2]}"/><path d="${ground}" fill="url(#g)"/><path d="${L3.d}" fill="${s.trees[3]}"/></g>` +
        `<rect width="${w}" height="${h}" fill="url(#v)"/>`,
    );
  }
  const snow = Array.from(
    { length: Math.round((46 * w) / 1280) + 12 },
    (_, i) =>
      `<circle cx="${r(h1(i + 0.5) * w)}" cy="${r(h1(i + 40.2) * h)}" r="${r(0.6 + h1(i + 80.9) * 1.4)}" opacity="${r(0.15 + h1(i + 120.4) * 0.45)}"/>`,
  ).join("");
  return svg(
    w,
    h,
    `${back}</defs>${sky}${near}<g fill="${s.snow}">${snow}</g><rect width="${w}" height="${h}" fill="url(#v)"/>`,
  );
}

/** Frost's spruces and birches: three ridges of spruces, fog bands between them, four birches with bark marks. */
function pines(s: WinterScene, w: number, h: number, part: ForestPart): string {
  const sy = h / 800;
  const sx = Math.min(1, Math.max(0.62, w / 1280));
  const tree = (x: number, b: number, H: number) => {
    const tw = H * 0.44;
    const L = [
      [0.2, 0.7],
      [0.08, 0.7],
      [0.34, 0.42],
      [0.14, 0.42],
      [0.5, 0.1],
      [0.05, 0.1],
      [0.05, 0],
    ];
    const right = L.map(([dx, dy]) => `L${r(x + tw * dx)} ${r(b - H * dy)}`).join("");
    const left = L.slice()
      .reverse()
      .map(([dx, dy]) => `L${r(x - tw * dx)} ${r(b - H * dy)}`)
      .join("");
    return `M${r(x)} ${r(b - H)}${right}${left}Z`;
  };
  const ridge = (seed: number, base: number, minH: number, maxH: number, step: number) => {
    const y0 = base * sy;
    let d = `M0 ${h}L0 ${r(y0)}L${w} ${r(y0)}L${w} ${h}Z`;
    let x = -10,
      i = 0;
    while (x < w + 20) {
      d += tree(x, y0 + h1(seed + i * 3.1) * 12 * sy, (minH + (maxH - minH) * h1(seed + i * 7.3)) * sy);
      x += step * sx * (0.55 + h1(seed + i * 11.7) * 0.9);
      i++;
    }
    return d;
  };
  const far = ridge(1, 560, 110, 210, 24),
    mid = ridge(2, 650, 150, 290, 40),
    nearR = ridge(3, 770, 260, 470, 92);
  const birch = [70 / 1280, 118 / 1280, 1190 / 1280, 1236 / 1280]
    .map((fx, i) => {
      const x = w * fx,
        bw = (3 + h1(i + 9) * 4) * sx;
      let marks = "";
      for (let j = 0; j < 18; j++) marks += `M${r(x)} ${r(h1(i * 50 + j) * h)}h${r(bw * (0.4 + h1(j + i) * 0.6))}`;
      return `<rect x="${r(x)}" width="${r(bw)}" height="${h}" fill="${s.trees[3]}" opacity="${s.trees[3] === "#ffffff" ? 0.55 : 0.1}"/><path d="${marks}" stroke="${s.trees[2]}" stroke-width="1.4"/>`;
    })
    .join("");
  const near = `${birch}<path d="${nearR}" fill="${s.trees[2]}"/>`;
  const vig = `<radialGradient id="v" cx=".5" cy=".5" r=".75">${stop(0.55, s.vig[0], 0)}${stop(1, s.vig[0], s.vig[1])}</radialGradient>`;
  if (part === "near")
    return svg(
      w,
      h,
      `<defs>${vig}<clipPath id="c"><path d="${nearR}"/></clipPath></defs>${near}<rect width="${w}" height="${h}" fill="url(#v)" clip-path="url(#c)"/>`,
    );
  const defs =
    `<defs><linearGradient id="s" x1="0" y1="0" x2="0" y2="1">${stop(0, s.sky[0])}${stop(0.5, s.sky[1])}${stop(1, s.sky[2])}</linearGradient>` +
    `<radialGradient id="l" cx=".5" cy="0" r=".75">${stop(0, s.glow[0], s.glow[1])}${stop(1, s.glow[0], 0)}</radialGradient>` +
    `<linearGradient id="f" x1="0" y1="0" x2="0" y2="1">${stop(0, s.fog[0], 0)}${stop(0.5, s.fog[0], s.fog[1])}${stop(1, s.fog[0], 0)}</linearGradient>${vig}`;
  const back =
    `<rect width="${w}" height="${h}" fill="url(#s)"/><rect width="${w}" height="${r(520 * sy)}" fill="url(#l)"/>` +
    `<path d="${far}" fill="${s.trees[0]}"/><rect y="${r(470 * sy)}" width="${w}" height="${r(140 * sy)}" fill="url(#f)"/>` +
    `<path d="${mid}" fill="${s.trees[1]}"/><rect y="${r(590 * sy)}" width="${w}" height="${r(130 * sy)}" fill="url(#f)"/>`;
  if (part === "soft") {
    const blur = Math.round(18 * sx);
    return svg(
      w,
      h,
      `${defs}<filter id="b" x="-5%" y="-5%" width="110%" height="110%"><feGaussianBlur stdDeviation="${blur}"/></filter></defs>` +
        `<g filter="url(#b)">${back}<path d="${nearR}" fill="${s.trees[2]}"/></g><rect width="${w}" height="${h}" fill="url(#v)"/>`,
    );
  }
  return svg(w, h, `${defs}</defs>${back}${near}<rect width="${w}" height="${h}" fill="url(#v)"/>`);
}

/** The mood backdrop picture: a forest of trunks (Fog, Dusk) or spruces with birches (Frost). */
export function forest(mood: WinterMood, mode: Mode, w: number, h: number, part: ForestPart = "full"): string {
  const s = WINTER_SCENE[mood][mode];
  return s.kind === "pines" ? pines(s, w, h, part) : trunks(s, w, h, part);
}

/** A fog band drifting between the trees: a few soft blurred clouds along a band twice as wide as the window. */
export function mist(mood: WinterMood, mode: Mode): string {
  const s = WINTER_SCENE[mood][mode];
  const a = Math.min(0.9, s.fog[1] * (s.kind === "pines" ? 4 : 1) * (mode === "light" ? 1 : 1.1));
  const blobs = Array.from(
    { length: 9 },
    (_, i) =>
      `<ellipse cx="${r(60 + i * 220 + h1(i + 500) * 80)}" cy="${r(110 + (h1(i + 520) - 0.5) * 60)}" rx="${r(150 + h1(i + 540) * 120)}" ry="${r(34 + h1(i + 560) * 26)}" opacity="${r(0.45 + h1(i + 580) * 0.55)}"/>`,
  ).join("");
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 2000 220" width="2000" height="220" preserveAspectRatio="none"><filter id="b" x="-20%" y="-60%" width="140%" height="220%"><feGaussianBlur stdDeviation="26"/></filter>` +
    `<g fill="${s.fog[0]}" opacity="${r(a)}" filter="url(#b)">${blobs}</g></svg>`
  );
}

/** Sizes the forest is drawn for: a desktop window (16:10) and a phone (narrow portrait). */
export const FOREST_SIZE = { desk: [1600, 1000], phone: [420, 900] } as const;

/** Mood and theme backdrop pictures for CSS variables: desktop (`desk`) and phone (`phone`, `-p`) separately — the raster is made only
 *  for the set currently shown (artRaster.ts). Fog is shared. */
export function winterArtSources(
  mood: WinterMood = "fog",
  mode: Mode = "dark",
): { desk: Record<string, ArtSource>; phone: Record<string, ArtSource> } {
  const [dw, dh] = FOREST_SIZE.desk,
    [pw, ph] = FOREST_SIZE.phone;
  const m: ArtSource = { svg: mist(mood, mode), w: 2000, h: 220, soft: true };
  return {
    desk: {
      "--wf-bg": { svg: forest(mood, mode, dw, dh), w: dw, h: dh },
      "--wf-near": { svg: forest(mood, mode, dw, dh, "near"), w: dw, h: dh },
      "--wf-soft": { svg: forest(mood, mode, dw, dh, "soft"), w: dw, h: dh, soft: true },
      "--wf-mist": m,
    },
    phone: {
      "--wf-bg-p": { svg: forest(mood, mode, pw, ph), w: pw, h: ph },
      "--wf-near-p": { svg: forest(mood, mode, pw, ph, "near"), w: pw, h: ph },
      "--wf-soft-p": { svg: forest(mood, mode, pw, ph, "soft"), w: pw, h: ph, soft: true },
      "--wf-mist": m,
    },
  };
}

/** A rule with picture CSS variables: SVG (`data:`) or, where already available, a raster (`blob:`). */
export function winterVarsCss(urls: Record<string, string>): string {
  return `:root[data-style="winter"]{${Object.entries(urls)
    .map(([k, x]) => `${k}:${x}`)
    .join(";")}}`;
}

/** All pictures of a set as SVG (`data:`), values for winterVarsCss. */
export function svgVars(src: ReturnType<typeof winterArtSources>): Record<string, string> {
  return Object.fromEntries(Object.entries({ ...src.desk, ...src.phone }).map(([k, a]) => [k, dataUri(a.svg)]));
}

/** CSS variables with pictures for `[data-style="winter"]` for the current mood and theme (SVG). Rewritten only when they change. */
export function winterArtCss(mood: WinterMood = "fog", mode: Mode = "dark"): string {
  return winterVarsCss(svgVars(winterArtSources(mood, mode)));
}
