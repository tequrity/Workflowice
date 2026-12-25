// Drawn artwork for the "Demon Hunter" style: cracks in the stone and the hunter's small mark. The frames, the sword, the
// circle and the landscape are pictures in ./hunter, used from hunter.css. Generated deterministically, like the other
// styles; the mark is a mask, so it takes the colour of the element's background.
import { dataUri, hash } from "./grimoireArt";

type Mode = "dark" | "light";
const n = (v: number) => (Math.abs(v) < 0.005 ? "0" : v.toFixed(2).replace(/\.?0+$/, ""));
const svg = (w: number, h: number, body: string, box = `0 0 ${w} ${h}`) =>
  `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="${box}">${body}</svg>`;

/** A cross whose arms end in points, drawn like a sword: the hunter's mark. Centre 0,0; `h` is the height. */
export function mark(h: number): string {
  const s = h / 100;
  const p = (x: number, y: number) => `${n(x * s)} ${n(y * s)}`;
  return (
    `M${p(0, -50)}L${p(3.6, -43)}L${p(1.5, -39)}L${p(1.5, -23.4)}L${p(21, -23.4)}L${p(23, -26)}L${p(31, -22)}L${p(23, -18)}L${p(21, -20.6)}` +
    `L${p(1.9, -20.6)}L${p(1.5, 38)}L${p(3.6, 42)}L${p(0, 50)}L${p(-3.6, 42)}L${p(-1.5, 38)}L${p(-1.9, -20.6)}L${p(-21, -20.6)}L${p(-23, -18)}` +
    `L${p(-31, -22)}L${p(-23, -26)}L${p(-21, -23.4)}L${p(-1.5, -23.4)}L${p(-1.5, -39)}L${p(-3.6, -43)}Z`
  );
}

/** Cracked stone: a tile of long broken lines, lighter on one side as if lit by a candle. */
export function cracks(mode: Mode): string {
  const c = mode === "dark" ? ["#c9a078", "#000"] : ["#fff", "#6b4a30"];
  let lines = "";
  for (let i = 0; i < 8; i++) {
    let x = hash(i, 1) * 600;
    let y = hash(i, 2) * 600;
    let a = hash(i, 3) * Math.PI * 2;
    let d = `M${n(x)} ${n(y)}`;
    for (let k = 0; k < 16; k++) {
      a += (hash(i, 10 + k) - 0.5) * 1.7;
      const len = 4 + hash(i, 40 + k) * 17;
      x += Math.cos(a) * len;
      y += Math.sin(a) * len;
      d += `L${n(x)} ${n(y)}`;
    }
    lines += d;
  }
  return svg(
    600,
    600,
    `<g fill="none" stroke-linejoin="round"><path d="${lines}" stroke="${c[1]}" stroke-width="${mode === "dark" ? 1.3 : 0.8}" opacity="${mode === "dark" ? 0.5 : 0.22}"/>` +
      `<path transform="translate(1.2 1.2)" d="${lines}" stroke="${c[0]}" stroke-width=".7" opacity=".28"/></g>`,
  );
}

/** Everything as CSS variables. The mark has heavy lines: at 10–20 px thin ones would fade away. */
export function hunterArtCss(mode: Mode): string {
  const small = `<path d="${mark(94)}" stroke="#000" stroke-width="7" stroke-linejoin="round"/>`;
  const vars = { "--dh-mark-sm": svg(72, 100, small, "-36 -50 72 100"), "--dh-cracks": cracks(mode) };
  return `:root[data-style="hunter"]{${Object.entries(vars)
    .map(([k, v]) => `${k}:${dataUri(v)};`)
    .join("")}}`;
}
