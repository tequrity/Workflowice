// Stats chart geometry: scale, median of working days, smooth line, bar with a rounded top.

/** Median over the `window` days ending on this day, only among days with work (empty days do not pull it
 *  toward zero). `null` means no working day in the window, so there is no line there. After index `last` (today) it
 *  is also `null`: future days have not been worked yet, so the labelled line does not extend into them. */
export function trailingMedian(values: number[], window: number, last = values.length - 1): (number | null)[] {
  return values.map((_, i) => {
    if (i > last) return null;
    const worked = values
      .slice(Math.max(0, i - window + 1), i + 1)
      .filter((v) => v > 0)
      .sort((a, b) => a - b);
    if (!worked.length) return null;
    const mid = Math.floor(worked.length / 2);
    return worked.length % 2 ? worked[mid] : (worked[mid - 1] + worked[mid]) / 2;
  });
}

/** Index of the last day ("YYYY-MM-DD") not later than `today`; -1 means the whole period is still ahead. */
export function lastDayUpTo(days: string[], today: string): number {
  let k = -1;
  days.forEach((d, i) => {
    if (d <= today) k = i;
  });
  return k;
}

/** Round scale: top >= max and up to 3 intervals with a step from `steps` (for hours: 1, 2, 3, 4, 6, 8, 12). */
export function niceTicks(max: number, steps = [1, 2, 3, 4, 6, 8, 12, 24, 48]): number[] {
  const top = Math.max(max, 1e-9);
  const step = steps.find((s) => top / s <= 3) ?? Math.ceil(top / 3);
  const n = Math.max(1, Math.ceil(top / step - 1e-9));
  return Array.from({ length: n + 1 }, (_, i) => i * step);
}

/** Scale for counters (entries, tasks): integers, up to 4 intervals. */
export function countTicks(max: number): number[] {
  if (max <= 4) return Array.from({ length: Math.max(1, Math.ceil(max)) + 1 }, (_, i) => i);
  const raw = max / 4;
  const pow = 10 ** Math.floor(Math.log10(raw));
  const step = [1, 2, 5, 10].map((k) => k * pow).find((s) => s >= raw) ?? 10 * pow;
  return Array.from({ length: Math.ceil(max / step - 1e-9) + 1 }, (_, i) => i * step);
}

type Pt = [number, number];

/** Smooth line through the points that never overshoots neighbouring values (monotone cubic, Fritsch–Carlson):
 *  the median does not "jump" beyond its own values as with ordinary smoothing. Gaps (`null`) stay gaps. */
export function smoothPath(points: (Pt | null)[]): string {
  const runs: Pt[][] = [];
  let cur: Pt[] = [];
  for (const p of points) {
    if (p) cur.push(p);
    else if (cur.length) {
      runs.push(cur);
      cur = [];
    }
  }
  if (cur.length) runs.push(cur);
  return runs.map(segment).join("");
}

function segment(p: Pt[]): string {
  const f = (v: number) => +v.toFixed(1);
  if (p.length === 1) return `M${f(p[0][0])},${f(p[0][1])}`;
  const n = p.length;
  const d = p.slice(1).map((q, i) => (q[1] - p[i][1]) / (q[0] - p[i][0]));
  const m = p.map((_, i) =>
    i === 0 ? d[0] : i === n - 1 ? d[n - 2] : d[i - 1] * d[i] <= 0 ? 0 : (d[i - 1] + d[i]) / 2,
  );
  for (let i = 0; i < n - 1; i++) {
    if (d[i] === 0) {
      m[i] = 0;
      m[i + 1] = 0;
      continue;
    }
    const a = m[i] / d[i],
      b = m[i + 1] / d[i],
      s = a * a + b * b;
    if (s > 9) {
      const k = 3 / Math.sqrt(s);
      m[i] = k * a * d[i];
      m[i + 1] = k * b * d[i];
    }
  }
  let out = `M${f(p[0][0])},${f(p[0][1])}`;
  for (let i = 0; i < n - 1; i++) {
    const h = (p[i + 1][0] - p[i][0]) / 3;
    out += `C${f(p[i][0] + h)},${f(p[i][1] + m[i] * h)} ${f(p[i + 1][0] - h)},${f(p[i + 1][1] - m[i + 1] * h)} ${f(p[i + 1][0])},${f(p[i + 1][1])}`;
  }
  return out;
}

/** Bar from the axis upward: top corners rounded (up to 4 px), bottom ones square since the bar grows from the axis. */
export function barPath(x: number, y: number, w: number, h: number): string {
  if (h <= 0 || w <= 0) return "";
  const r = Math.min(4, w / 2, h);
  const f = (v: number) => +v.toFixed(1);
  return `M${f(x)},${f(y + h)}V${f(y + r)}Q${f(x)},${f(y)} ${f(x + r)},${f(y)}H${f(x + w - r)}Q${f(x + w)},${f(y)} ${f(x + w)},${f(y + r)}V${f(y + h)}Z`;
}
