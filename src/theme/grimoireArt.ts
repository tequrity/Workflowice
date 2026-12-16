// Artwork for the "Grimoire" style: rune sigils, filigree corners, a wax seal, token counter ticks.
// Everything is generated deterministically (no Math.random) - identical on every run and in tests. Sigils, seal and quill
// go into CSS as masks (the element's background provides the color, so they follow the user's accent) - single-color SVG;
// silver corners, clasp, watermark and divider are colored (silver per theme, gemstone = accent).

const f = (n: number) => (Math.abs(n) < 0.005 ? "0" : n.toFixed(2).replace(/\.?0+$/, ""));

/** Pseudo-random number 0...1 for the pair (i, k): the same every time. */
export function hash(i: number, k: number): number {
  const x = Math.sin(i * 127.1 + k * 311.7) * 43758.5453;
  return x - Math.floor(x);
}

/** A 5x9 rune: a stem and one to three branches. */
export function rune(i: number): string {
  const xs = [0, 2.5, 5];
  const stem = xs[Math.floor(hash(i, 1) * 3)];
  const ys = [0, 2.7, 4.5, 6.3];
  const parts = [`M${f(stem)} 0V9`];
  const n = 1 + Math.floor(hash(i, 2) * 3);
  for (let j = 0; j < n; j++) {
    const y = ys[Math.floor(hash(i, 3 + j) * ys.length)];
    const to = xs[Math.floor(hash(i, 7 + j) * 3)];
    const from = to === stem ? (stem === 0 ? 5 : 0) : stem;
    const dy = [-2.5, 0, 2.5, 3][Math.floor(hash(i, 11 + j) * 4)];
    parts.push(`M${f(from)} ${f(y)}L${f(to === from ? 5 - from : to)} ${f(y + dy)}`);
  }
  if (hash(i, 19) > 0.6) parts.push("M0 4.5h5");
  return parts.join("");
}

/** A ring of runes with radius `r` (runes stand "feet" toward the center). */
export function runeRing(count: number, r: number, scale: number, seed = 0): string {
  const out: string[] = [];
  for (let i = 0; i < count; i++) {
    const a = (i * 360) / count;
    out.push(
      `<path transform="rotate(${f(a)}) translate(${f(-2.5 * scale)} ${f(-r)}) scale(${f(scale)})" d="${rune(i + seed)}"/>`,
    );
  }
  return out.join("");
}

/** A star {n/k} with radius r, point up. */
export function star(n: number, k: number, r: number): string {
  const pts: string[] = [];
  for (let i = 0; i <= n; i++) {
    const a = ((i * k * 360) / n - 90) * (Math.PI / 180);
    pts.push(`${f(Math.cos(a) * r)} ${f(Math.sin(a) * r)}`);
  }
  return `M${pts.join("L")}Z`;
}

/** Circle ticks: `count` strokes between radii r1...r2, every `major`-th one longer. */
export function ticks(count: number, r1: number, r2: number, major = 0, r3 = r2): string {
  const out: string[] = [];
  for (let i = 0; i < count; i++) {
    const a = ((i * 360) / count - 90) * (Math.PI / 180);
    const outer = major && i % major === 0 ? r3 : r2;
    out.push(`M${f(Math.cos(a) * r1)} ${f(Math.sin(a) * r1)}L${f(Math.cos(a) * outer)} ${f(Math.sin(a) * outer)}`);
  }
  return out.join("");
}

const svg = (vb: string, body: string) => `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${vb}">${body}</svg>`;
/** SVG to a data: URL for CSS (masks and backgrounds). */
export const dataUri = (s: string) => `url("data:image/svg+xml,${encodeURIComponent(s).replace(/'/g, "%27")}")`;

/** Full sigil (terminal and feed watermark): outer rings with ticks, a rune ring, a heptagram, triangles. */
export function sigilOuter(): string {
  return svg(
    "-50 -50 100 100",
    `<g fill="none" stroke="black" stroke-linecap="round">` +
      `<circle r="47" stroke-width=".8"/><circle r="44.6" stroke-width=".4" opacity=".6"/>` +
      `<path d="${ticks(72, 44.6, 46, 6, 47)}" stroke-width=".5"/>` +
      `<g stroke-width=".85">${runeRing(22, 40, 0.78, 3)}</g>` +
      `<circle r="34.5" stroke-width=".45" stroke-dasharray="1 2.2"/></g>`,
  );
}
/** Inner part of the sigil (rotates opposite to the outer one). */
export function sigilInner(): string {
  return svg(
    "-50 -50 100 100",
    `<g fill="none" stroke="black" stroke-linejoin="round">` +
      `<path d="${star(7, 3, 31)}" stroke-width=".6"/><circle r="31" stroke-width=".5"/>` +
      `<path d="${star(3, 1, 17)}" stroke-width=".7"/><path d="M0 17L-14.72 -8.5L14.72 -8.5Z" stroke-width=".7" opacity=".7"/>` +
      `<circle r="12" stroke-width=".5"/><circle r="4.2" fill="black" stroke="none"/></g>`,
  );
}
/** Small "agent working" sigil: rune ring, star and core - readable even at 20 px. */
export function sigilSmall(): string {
  return svg(
    "-50 -50 100 100",
    `<g fill="none" stroke="black" stroke-linecap="round" stroke-linejoin="round">` +
      `<circle r="46" stroke-width="4"/><g stroke-width="5">${runeRing(9, 38, 1.6, 7)}</g>` +
      `<path d="${star(7, 3, 22)}" stroke-width="3.4"/><circle r="8" fill="black" stroke="none"/></g>`,
  );
}
/** Ring mark next to the logo: ticks and a heptagram. */
export function sigilBrand(): string {
  return svg(
    "-50 -50 100 100",
    `<g fill="none" stroke="black" stroke-linecap="round">` +
      `<circle r="46" stroke-width="1.4"/><path d="${ticks(48, 42, 44, 4, 46)}" stroke-width="1.2"/>` +
      `<path d="${star(7, 3, 40)}" stroke-width="1" opacity=".55"/></g>`,
  );
}

/** Silver, "blued and polished": a light highlight, gray middle, blackened edge. */
const SILVER = {
  dark: ["#fbfaff", "#c9c5d6", "#8f8a9d", "#4a4658"],
  light: ["#3a3048", "#5e566c", "#7d7788", "#a29dab"],
} as const;
const grad = (id: string, mode: "light" | "dark", x2 = "1", y2 = "1") =>
  `<linearGradient id="${id}" x1="0" y1="0" x2="${x2}" y2="${y2}">${SILVER[mode].map((c, i) => `<stop offset="${f(i / 3)}" stop-color="${c}"/>`).join("")}</linearGradient>`;
const gemGrad = (id: string, gem: string) =>
  `<radialGradient id="${id}" cx="38%" cy="32%" r="75%"><stop offset="0" stop-color="#fff"/><stop offset=".3" stop-color="${gem}"/><stop offset="1" stop-color="${gem}" stop-opacity=".55"/></radialGradient>`;

/** A 40x40 filigree corner (top-left; `flipX`/`flipY` mirror it for other corners): a silver double frame with
 *  curls and an accent gemstone at the apex. The frame lines between corners are drawn by CSS (panel backgrounds). */
export function cornerAt(flipX: boolean, flipY: boolean, mode: "light" | "dark" = "dark", gem = "#a678ff"): string {
  const t = `translate(${flipX ? 40 : 0} ${flipY ? 40 : 0}) scale(${flipX ? -1 : 1} ${flipY ? -1 : 1})`;
  return svg(
    "0 0 40 40",
    `<defs>${grad("s", mode)}${gemGrad("g", gem)}</defs><g transform="${t}">` +
      `<g fill="none" stroke="url(#s)" stroke-linecap="round">` +
      `<path d="M5 34V12Q5 5 12 5h22" stroke-width="1.3"/><path d="M9 30V14q0-5 5-5h16" stroke-width=".6" opacity=".6"/>` +
      `<path d="M5 12c4 0 7 3 7 7s-3 5-5 4-2-4 0-5M12 5c0 4 3 7 7 7s5-3 4-5-4-2-5 0" stroke-width=".9"/>` +
      `<path d="M14 14l4 4M19 21c3-1 5-3 5-6" stroke-width=".7" opacity=".8"/></g>` +
      `<path d="M6.6 3.9l2.7 2.7-2.7 2.7-2.7-2.7z" fill="url(#g)"/></g>`,
  );
}
/** Clasp between the top card and the content card: a silver setting with a gemstone. */
export function clasp(mode: "light" | "dark" = "dark", gem = "#a678ff"): string {
  return svg(
    "-80 -16 160 32",
    `<defs>${grad("c", mode, "0", "1")}${gemGrad("g", gem)}</defs>` +
      `<path d="M-78 0h44c6 0 8-7 14-7h40c6 0 8 7 14 7h44" fill="none" stroke="url(#c)" stroke-width="2"/>` +
      `<path d="M-40 0c-6-6-14-6-18 0 4 6 12 6 18 0zM40 0c6-6 14-6 18 0-4 6-12 6-18 0z" fill="none" stroke="url(#c)" stroke-width="1.2"/>` +
      `<path d="M-22-11h44l6 11-6 11h-44l-6-11z" fill="${mode === "dark" ? "#1a1422" : "#2a2131"}" stroke="url(#c)" stroke-width="2"/>` +
      `<ellipse rx="14" ry="7.5" fill="url(#g)"/><ellipse cx="-4" cy="-3" rx="4" ry="1.8" fill="rgba(255,255,255,.7)"/>`,
  );
}
/** Large watermark sigil (chat feed): thin silver lines with transparency baked into the image. */
export function watermark(mode: "light" | "dark" = "dark"): string {
  const c = mode === "dark" ? "#d6d2e0" : "#6e6a78";
  const inner = sigilInner()
    .replace(/^<svg[^>]*>|<\/svg>$/g, "")
    .replace(/black/g, c);
  const outer = sigilOuter()
    .replace(/^<svg[^>]*>|<\/svg>$/g, "")
    .replace(/black/g, c);
  return svg("-50 -50 100 100", `<g opacity="${mode === "dark" ? 0.09 : 0.1}">${outer}${inner}</g>`);
}
/** Divider with a rhombus and curls (under card headings). */
export function divider(mode: "light" | "dark" = "dark", gem = "#a678ff"): string {
  const c = mode === "dark" ? "#8f8a9d" : "#8e8a98";
  return svg(
    "0 0 200 14",
    `<g fill="none" stroke="${c}" stroke-width=".9"><path d="M100 1.5l5 5.5-5 5.5-5-5.5z"/>` +
      `<path d="M88 7c3-4 6-4 7 0M112 7c-3-4-6-4-7 0"/></g><circle cx="100" cy="7" r="1.6" fill="${gem}"/>`,
  );
}

/** Wax seal edge: an uneven circle (wax overflow). */
export function waxPath(): string {
  const pts: string[] = [];
  const n = 36;
  for (let i = 0; i <= n; i++) {
    const a = (i / n) * Math.PI * 2;
    const r = 29 + (hash(i % n, 5) - 0.5) * 2.6 + (i % 5 === 0 ? 1.3 : 0);
    pts.push(`${f(Math.cos(a) * r)} ${f(Math.sin(a) * r)}`);
  }
  return `M${pts.join("L")}Z`;
}
export function waxSeal(): string {
  return svg("-32 -32 64 64", `<path d="${waxPath()}"/>`);
}
/** Seal imprint: a ring of runes inside. */
export function sealRunes(): string {
  return svg(
    "-32 -32 64 64",
    `<g fill="none" stroke="black" stroke-linecap="round"><circle r="19" stroke-width="1.1"/>` +
      `<g stroke-width="1.1">${runeRing(14, 17.2, 0.45, 11)}</g><circle r="13.6" stroke-width=".6"/></g>`,
  );
}

/** Token counter ticks: `count` arcs between r1 and r2 with a `gap`-degree gap, clockwise from 12 o'clock. */
export function meterSegments(count = 24, r1 = 40, r2 = 46.5, gap = 3.2): string[] {
  const out: string[] = [];
  for (let i = 0; i < count; i++) {
    const a0 = ((i * 360) / count - 90 + gap / 2) * (Math.PI / 180);
    const a1 = (((i + 1) * 360) / count - 90 - gap / 2) * (Math.PI / 180);
    const p = (r: number, a: number) => `${f(Math.cos(a) * r)} ${f(Math.sin(a) * r)}`;
    out.push(`M${p(r2, a0)}A${r2} ${r2} 0 0 1 ${p(r2, a1)}L${p(r1, a1)}A${r1} ${r1} 0 0 0 ${p(r1, a0)}Z`);
  }
  return out;
}
/** How many ticks are "filled" for a fraction 0...1 (and which one is "filling" next). */
export function meterFill(share: number, count = 24): { full: number; next: number | null } {
  const full = Math.max(0, Math.min(count, Math.round((Number.isFinite(share) ? share : 0) * count)));
  return { full, next: full < count ? full : null };
}

/** Filigree and embossing revealed by candlelight (120x120 tile). */
export function filigreeTile(stroke: string, gem: string): string {
  return svg(
    "0 0 120 120",
    `<g fill="none" stroke="${stroke}" stroke-width=".9" stroke-linecap="round">` +
      `<path d="M0 60c20-22 40-22 60 0s40 22 60 0"/><path d="M60 0c-22 20-22 40 0 60s22 40 0 60"/>` +
      `<path d="M60 60c-9-3-13-11-8-16s13-1 11 6-9 6-10 1"/><path d="M60 60c9 3 13 11 8 16s-13 1-11-6 9-6 10-1"/>` +
      `<path d="M0 0c8 4 10 12 4 15M120 120c-8-4-10-12-4-15M120 0c-8 4-10 12-4 15M0 120c8-4 10-12 4-15" opacity=".8"/>` +
      `<circle cx="60" cy="60" r="2.2" fill="${stroke}"/></g>` +
      `<path d="M30 30l3 3-3 3-3-3zM90 90l3 3-3 3-3-3zM90 30l3 3-3 3-3-3zM30 90l3 3-3 3-3-3z" fill="${gem}"/>`,
  );
}
/** Embossing (rough parchment under light): noise with side lighting. */
export function embossTile(light: string): string {
  return svg(
    "0 0 240 240",
    `<filter id="e" x="0" y="0" width="100%" height="100%"><feTurbulence type="fractalNoise" baseFrequency=".55" numOctaves="3" seed="4" stitchTiles="stitch"/>` +
      `<feDiffuseLighting lighting-color="${light}" surfaceScale="1.6"><feDistantLight azimuth="235" elevation="38"/></feDiffuseLighting>` +
      `<feComponentTransfer><feFuncR type="linear" slope="1.4" intercept="-.75"/><feFuncG type="linear" slope="1.4" intercept="-.78"/>` +
      `<feFuncB type="linear" slope="1.4" intercept="-.8"/></feComponentTransfer></filter><rect width="240" height="240" filter="url(#e)"/>`,
  );
}
/** Ruled lines for the light "Scriptorium" variant. */
export function ruledTile(): string {
  return svg(
    "0 0 120 28",
    `<path d="M0 27.5h120" stroke="#6a5a88" stroke-width=".6" opacity=".55"/><circle cx="6" cy="27.5" r=".9" fill="#5a4080"/>`,
  );
}
/** Paper/stone grain (the "Texture" knob). */
export function grainTile(): string {
  return svg(
    "0 0 200 200",
    `<filter id="g"><feTurbulence type="fractalNoise" baseFrequency=".85" numOctaves="2" stitchTiles="stitch"/>` +
      `<feColorMatrix values="0 0 0 0 .5  0 0 0 0 .45  0 0 0 0 .55  0 0 0 .55 0"/></filter><rect width="200" height="200" filter="url(#g)"/>`,
  );
}

/** Torn parchment edge - clip-path: polygon() in px from the edge (independent of the entry's size). Deterministic. */
export function deckle(top = 36, side = 10, depth = 2.4): string {
  const j = (i: number, k: number) => f(hash(i, k) * depth);
  const pts: string[] = [];
  for (let i = 0; i <= top; i++) pts.push(`${f((i / top) * 100)}% ${j(i, 21)}px`);
  for (let i = 1; i < side; i++) pts.push(`calc(100% - ${j(i, 22)}px) ${f((i / side) * 100)}%`);
  for (let i = top; i >= 0; i--) pts.push(`${f((i / top) * 100)}% calc(100% - ${j(i, 23)}px)`);
  for (let i = side - 1; i > 0; i--) pts.push(`${j(i, 24)}px ${f((i / side) * 100)}%`);
  return `polygon(${pts.join(",")})`;
}

/** Quill cursor for the terminal (single-color). */
export function quill(): string {
  return svg(
    "0 0 11 19",
    `<path d="M10.4.6C6 1.7 2.6 5.6 1.9 11.2l-.6 4.6L.6 18.4l1.4-2.3 2.3-.9C8.3 13.4 10.6 7.2 10.4.6z"/>` +
      `<path d="M8.6 3 3.2 13.6" stroke="white" stroke-width=".6" fill="none"/>`,
  );
}

/** CSS variables with artwork for `[data-style="grimoire"]`. Masks are single-color (the element's background gives the color);
 *  corners, clasp, watermark and divider are already colored (silver per theme, gemstone = user's accent), so the style
 *  is rewritten when the theme or accent changes (rarely: only when the user changes them). */
export function grimoireArtCss(mode: "light" | "dark" = "dark", gem = "#a678ff"): string {
  const v: Record<string, string> = {
    "--gr-sigil-out": dataUri(sigilOuter()),
    "--gr-sigil-in": dataUri(sigilInner()),
    "--gr-sigil-sm": dataUri(sigilSmall()),
    "--gr-sigil-brand": dataUri(sigilBrand()),
    "--gr-c-tl": dataUri(cornerAt(false, false, mode, gem)),
    "--gr-c-tr": dataUri(cornerAt(true, false, mode, gem)),
    "--gr-c-bl": dataUri(cornerAt(false, true, mode, gem)),
    "--gr-c-br": dataUri(cornerAt(true, true, mode, gem)),
    "--gr-clasp": dataUri(clasp(mode, gem)),
    "--gr-wm": dataUri(watermark(mode)),
    "--gr-div": dataUri(divider(mode, gem)),
    "--gr-wax": dataUri(waxSeal()),
    "--gr-seal-runes": dataUri(sealRunes()),
    "--gr-quill": dataUri(quill()),
    "--gr-grain": dataUri(grainTile()),
    "--gr-fil-d": dataUri(filigreeTile("#d9d4ea", "#b896ff")),
    "--gr-emb-d": dataUri(embossTile("#c9bfe6")),
    "--gr-fil-l": dataUri(filigreeTile("#7d6a9e", "#7a52c8")),
    "--gr-rule-l": dataUri(ruledTile()),
    "--gr-dk": deckle(),
  };
  return `:root[data-style="grimoire"]{${Object.entries(v)
    .map(([k, x]) => `${k}:${x}`)
    .join(";")}}`;
}
