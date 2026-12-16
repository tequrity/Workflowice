// Single-day timeline: one row per task - title, its segments on an hour scale and the total; longest first.
// The scale spans the first to the last working hour (at least 6 h), so a short day isn't squeezed into a corner.
import { useEffect, useState } from "react";
import { hhmm } from "../lib/dates";
import { duration } from "../lib/format";
import { useT } from "../i18n";

export type TimelineRow = { key: string; label: string; parts: [number, number][]; totalMs: number; done?: boolean };

const H = 3_600_000;
const MAX_ROWS = 15;

/** Scale bounds: from the hour of the first segment to the hour after the last one, at least `minHours`. */
export function timelineBounds(rows: TimelineRow[], minHours = 6): [number, number] | null {
  const all = rows.flatMap((r) => r.parts);
  if (!all.length) return null;
  const first = Math.min(...all.map((p) => p[0]));
  const last = Math.max(...all.map((p) => p[1]));
  const from = new Date(first);
  from.setMinutes(0, 0, 0);
  const to = new Date(last);
  if (to.getMinutes() || to.getSeconds() || to.getMilliseconds()) {
    to.setHours(to.getHours() + 1);
  }
  to.setMinutes(0, 0, 0);
  let [a, b] = [from.getTime(), to.getTime()];
  if (b - a < minHours * H) {
    const pad = minHours * H - (b - a);
    a -= Math.floor(pad / H / 2) * H;
    b = a + minHours * H;
  }
  return [a, b];
}

/** `today` - show the "now" line (updated every minute). */
export function DayTimeline({
  rows,
  lang,
  today,
  label,
}: {
  rows: TimelineRow[];
  lang: string;
  today: boolean;
  label: string;
}) {
  const t = useT();
  const [clock, setClock] = useState(() => Date.now());
  useEffect(() => {
    if (!today) return;
    const id = setInterval(() => setClock(Date.now()), 60_000);
    return () => clearInterval(id);
  }, [today]);
  const now = today ? clock : undefined;
  const bounds = timelineBounds(rows);
  if (!bounds)
    return (
      <p className="muted small" style={{ margin: 0 }}>
        {t("stats.dayEmpty")}
      </p>
    );
  const [a, b] = bounds;
  const pos = (ms: number) => `${((Math.min(Math.max(ms, a), b) - a) / (b - a)) * 100}%`;
  const hours = (b - a) / H;
  const step = hours > 12 ? 2 : 1;
  const ticks = Array.from({ length: Math.floor(hours / step) + 1 }, (_, i) => a + i * step * H);
  const shown = rows.slice(0, MAX_ROWS);
  const rest = rows.slice(MAX_ROWS);
  return (
    <div className="day-tl" role="table" aria-label={label}>
      <div className="day-tl-row day-tl-axis" role="row" aria-hidden="true">
        <span />
        <div className="day-tl-track">
          {ticks.map((x) => (
            <span key={x} className="day-tl-tick" style={{ left: pos(x) }}>
              {hhmm(x).slice(0, 2)}
            </span>
          ))}
        </div>
        <span />
      </div>
      {shown.map((r) => (
        <div key={r.key} className="day-tl-row" role="row">
          <span className="day-tl-name" role="cell" title={r.label}>
            {r.done && (
              <span className="day-tl-done" aria-label={t("stats.done")}>
                ✓{" "}
              </span>
            )}
            {r.label}
          </span>
          <div className="day-tl-track" role="cell">
            {ticks.map((x) => (
              <i key={x} className="day-tl-grid" style={{ left: pos(x) }} />
            ))}
            {r.parts.map(([s, e]) => (
              <span
                key={s}
                className="day-tl-bar"
                style={{ left: pos(s), width: `max(3px, calc(${pos(e)} - ${pos(s)}))` }}
                title={`${hhmm(s)}–${hhmm(e)} · ${duration(e - s, lang)}`}
              />
            ))}
            {now !== undefined && now > a && now < b && <i className="day-tl-now" style={{ left: pos(now) }} />}
          </div>
          <b className="day-tl-sum" role="cell">
            {duration(r.totalMs, lang)}
          </b>
        </div>
      ))}
      {rest.length > 0 && (
        <div className="day-tl-row day-tl-more" role="row">
          <span className="muted small" role="cell">
            {t("stats.dayMore", { n: rest.length })}
          </span>
          <span role="cell" />
          <b className="day-tl-sum muted" role="cell">
            {duration(
              rest.reduce((s, r) => s + r.totalMs, 0),
              lang,
            )}
          </b>
        </div>
      )}
    </div>
  );
}
