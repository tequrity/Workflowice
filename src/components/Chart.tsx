// Shared parts of the stats charts: width, day labels, tooltip, legend, hover bands and the hours-per-day chart, used
// by both "My work" and "Agents".
import { useLayoutEffect, useRef, useState } from "react";
import { barPath, lastDayUpTo, niceTicks, smoothPath, trailingMedian } from "../lib/chart";
import { parseDay, today } from "../lib/dates";
import { duration, hoursLabel } from "../lib/format";
import { dateFormat } from "../lib/intl";
import { localeOf } from "../i18n";

export const HOUR = 3_600_000;

export function useWidth<T extends HTMLElement>(): [React.RefObject<T | null>, number] {
  const ref = useRef<T>(null);
  const [w, setW] = useState(600);
  // Measured before the first frame, otherwise the chart would render twice, first at width 600, then at the real
  // width.
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const measure = () => setW(Math.max(200, Math.floor(el.getBoundingClientRect().width)));
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  return [ref, w];
}

/** Day label under the axis: the day number, plus the month on the first day of a month and on the first bar. */
export function dayLabel(day: string, first: boolean, lang: string): string {
  const d = parseDay(day);
  return first || d.getDate() === 1
    ? dateFormat(localeOf(lang), { day: "numeric", month: "short" }).format(d)
    : String(d.getDate());
}

export const dayTitle = (day: string, lang: string) =>
  dateFormat(localeOf(lang), { weekday: "short", day: "numeric", month: "long" }).format(parseDay(day));

/** Tooltip row: value first, series name dimmer. */
export type TipRow = { key: "bar" | "line" | "none"; color?: string; label: string; value: string };

export function ChartTip({ x, width, title, rows }: { x: number; width: number; title: string; rows: TipRow[] }) {
  const left = Math.min(Math.max(x, 90), width - 90);
  return (
    <div className="chart-tip" style={{ left }} role="status">
      <div className="chart-tip-title">{title}</div>
      {rows.map((r, i) => (
        <div key={i} className="chart-tip-row">
          <i className={`chart-key ${r.key}`} style={{ "--c": r.color } as React.CSSProperties} />
          <b>{r.value}</b>
          <span>{r.label}</span>
        </div>
      ))}
    </div>
  );
}

export function Legend({ items }: { items: { key: "bar" | "line"; color: string; label: string }[] }) {
  return (
    <div className="row wrap small muted chart-legend">
      {items.map((i) => (
        <span key={i.label} className="row">
          <i className={`chart-key ${i.key}`} style={{ "--c": i.color } as React.CSSProperties} />
          {i.label}
        </span>
      ))}
    </div>
  );
}

/** Hover bands: the full height of the day is the mouse and keyboard target, not just the bar itself. */
export function HitBands({
  n,
  x0,
  slot,
  top,
  height,
  labels,
  onPick,
}: {
  n: number;
  x0: number;
  slot: number;
  top: number;
  height: number;
  labels: string[];
  onPick: (i: number | null) => void;
}) {
  return (
    <g onPointerLeave={() => onPick(null)}>
      {Array.from({ length: n }, (_, i) => (
        <rect
          key={i}
          x={x0 + i * slot}
          y={top}
          width={slot}
          height={height}
          fill="transparent"
          tabIndex={0}
          aria-label={labels[i]}
          onPointerEnter={() => onPick(i)}
          onFocus={() => onPick(i)}
          onBlur={() => onPick(null)}
          style={{ outline: "none" }}
        />
      ))}
    </g>
  );
}

/** Hours per day: bars (accent), optionally the 7-day median of working days (second accent). `tip` is extra
 *  tooltip rows for the day after the main value. */
export function HoursChart({
  days,
  ms,
  label,
  median,
  tip,
  lang,
}: {
  days: string[];
  ms: number[];
  label: string;
  median?: string;
  tip?: (i: number) => TipRow[];
  lang: string;
}) {
  const [ref, W] = useWidth<HTMLDivElement>();
  const [hover, setHover] = useState<number | null>(null);
  const Ht = 240;
  const m = { l: 52, r: median ? 64 : 12, t: 12, b: 26 };
  const iw = Math.max(10, W - m.l - m.r);
  const ih = Ht - m.t - m.b;
  const hours = ms.map((v) => v / HOUR);
  const med = median ? trailingMedian(hours, 7, lastDayUpTo(days, today())) : [];
  const ticks = niceTicks(Math.max(...hours, ...med.map((v) => v ?? 0)));
  const max = ticks[ticks.length - 1];
  const slot = iw / Math.max(1, days.length);
  const bw = Math.min(24, Math.max(3, slot * 0.56));
  const x = (i: number) => m.l + (i + 0.5) * slot;
  const y = (v: number) => m.t + ih - (v / max) * ih;
  const h = (v: number) => duration(v * HOUR, lang);
  const labelEvery = Math.ceil(days.length / Math.max(2, Math.floor(iw / 44)));
  const last = med.reduce<number>((k, v, i) => (v != null ? i : k), -1);
  return (
    <div ref={ref} className="chart">
      <svg width={W} height={Ht} role="img" aria-label={label}>
        {ticks.map((v) => (
          <g key={v}>
            <line className="chart-grid" x1={m.l} x2={W - m.r} y1={y(v)} y2={y(v)} />
            <text className="chart-axis" x={m.l - 8} y={y(v) + 4} textAnchor="end">
              {v ? hoursLabel(v, lang) : "0"}
            </text>
          </g>
        ))}
        {hover !== null && (
          <rect className="chart-hover" x={x(hover) - slot / 2 + 1} y={m.t} width={slot - 2} height={ih} rx={6} />
        )}
        {hours.map((v, i) => (
          <path key={days[i]} className="chart-bar" d={barPath(x(i) - bw / 2, y(v), bw, y(0) - y(v))} />
        ))}
        {median && <path className="chart-line" d={smoothPath(med.map((v, i) => (v == null ? null : [x(i), y(v)])))} />}
        {last >= 0 && (
          <g>
            <circle className="chart-dot" cx={x(last)} cy={y(med[last]!)} r={4} />
            <text className="chart-end" x={x(last) + 9} y={y(med[last]!) + 4}>
              {h(med[last]!)}
            </text>
          </g>
        )}
        {days.map(
          (d, i) =>
            i % labelEvery === 0 && (
              <text key={d} className="chart-axis" x={x(i)} y={Ht - 6} textAnchor="middle">
                {dayLabel(d, i === 0, lang)}
              </text>
            ),
        )}
        <HitBands
          n={days.length}
          x0={m.l}
          slot={slot}
          top={m.t}
          height={ih + m.b}
          onPick={setHover}
          labels={days.map((d, i) => `${dayTitle(d, lang)}: ${label} ${duration(ms[i], lang)}`)}
        />
      </svg>
      {hover !== null && (
        <ChartTip
          x={x(hover)}
          width={W}
          title={dayTitle(days[hover], lang)}
          rows={[
            { key: "bar", color: "var(--accent)", label, value: duration(ms[hover], lang) },
            ...(median
              ? [
                  {
                    key: "line" as const,
                    color: "var(--accent2)",
                    label: median,
                    value: med[hover] == null ? "—" : h(med[hover]!),
                  },
                ]
              : []),
            ...(tip?.(hover) ?? []),
          ]}
        />
      )}
      {median && (
        <Legend
          items={[
            { key: "bar", color: "var(--accent)", label },
            { key: "line", color: "var(--accent2)", label: median },
          ]}
        />
      )}
    </div>
  );
}

export function Kpi({ label, value, sub }: { label: string; value: string; sub?: string }) {
  return (
    <div className="content-card" style={{ padding: "14px 16px" }}>
      <div className="muted small">{label}</div>
      <div className="kpi-value nowrap">{value}</div>
      {sub && <div className="muted small">{sub}</div>}
    </div>
  );
}
