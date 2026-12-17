// Flow channel metrics in the right column: "Tokens" (a cache-share ring and the total for the selected period), "Week"
// (tokens per day) and "Controls" (start, stop, spending and period). "Projects" follows below with its own scrolling;
// the Flow page renders both into the right column.
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { api, type FlowChannel, type FlowUsage } from "../api";
import { localeOf, useT } from "../i18n";
import { compactTokens, money, pricesFrom, summary, weekBars } from "../lib/costs";
import { parseDay, today } from "../lib/dates";
import { dateFormat } from "../lib/intl";
import { isTerminal } from "../lib/flow";
import { meterFill, meterSegments } from "../theme/grimoireArt";
import { useApp } from "../state/app";
import { Icon } from "./Icon";

const PERIODS = [1, 7, 30] as const;
/** Re-read spending once every two minutes: session files are large, and the numbers don't need to tick every second. */
const REFRESH_MS = 120_000;
const RING = 2 * Math.PI * 52;
/** Sigil ring of the counter (Grimoire): 24 ticks around the dial centre (hidden in other styles). */
const SEGS = meterSegments(24, 55, 65, 3.6);
/** Token crystal (Ice Citadel): 60 ticks around a circle, a hexagon and facets — constant, so computed once. */
const XTICKS = Array.from({ length: 60 }, (_, i) => {
  const a = (i / 60) * Math.PI * 2 - Math.PI / 2;
  return [70 + Math.cos(a) * 58, 70 + Math.sin(a) * 58, 70 + Math.cos(a) * 64, 70 + Math.sin(a) * 64].map(
    (v) => +v.toFixed(2),
  );
});
const HEX = Array.from({ length: 6 }, (_, i) => {
  const a = (i / 6) * Math.PI * 2 - Math.PI / 2;
  return [+(70 + Math.cos(a) * 44).toFixed(2), +(70 + Math.sin(a) * 44).toFixed(2)];
});

/** Spending period in days from the profile settings: 1, 7 or 30, "Today" by default. */
export function costDays(v: unknown): number {
  return (PERIODS as readonly number[]).includes(v as number) ? (v as number) : 1;
}

/** Width inside the ring at the label's height, in picture units. */
const LABEL_WIDTH = 72;

/** Label inside the ring: in a language or style where it is wider than the ring, its font shrinks to fit. */
function RingLabel({ text }: { text: string }) {
  const { appearance } = useApp();
  const ref = useRef<SVGTextElement>(null);
  useLayoutEffect(() => {
    const fit = () => {
      const el = ref.current;
      if (!el?.getComputedTextLength) return;
      el.style.fontSize = "";
      const width = el.getComputedTextLength();
      if (width > LABEL_WIDTH)
        el.style.fontSize = `${((parseFloat(getComputedStyle(el).fontSize) * LABEL_WIDTH) / width).toFixed(1)}px`;
    };
    fit();
    void document.fonts?.ready.then(fit);
  }, [text, appearance]);
  return (
    <text ref={ref} className="rl" x="70" y="98">
      {text}
    </text>
  );
}

export function FlowMetrics({
  channel,
  onStart,
  onStop,
  onCosts,
}: {
  channel: FlowChannel;
  onStart: () => void;
  onStop: () => void;
  onCosts: () => void;
}) {
  const t = useT();
  const { settings, setSetting, lang } = useApp();
  // The period is shared with the Spending panel, so both always show the same numbers.
  const days = costDays(settings.flowCostDays);
  const setDays = (d: number) => {
    setSetting("flowCostDays", d).catch(() => {});
  };
  const [got, setGot] = useState<{ id: number; rows: FlowUsage[] } | null>(null);
  const counted = channel.agent === "claude" && !isTerminal(channel);
  useEffect(() => {
    if (!counted) return;
    let live = true;
    const id = channel.id;
    const load = () =>
      api
        .flowUsage(id, 30)
        .then((r) => {
          if (live) setGot({ id, rows: r });
        })
        .catch(() => {});
    void load();
    const iv = window.setInterval(load, REFRESH_MS);
    return () => {
      live = false;
      clearInterval(iv);
    };
  }, [channel.id, counted]);

  const rows = counted && got?.id === channel.id ? got.rows : null;
  const now = today();
  const s = rows ? summary(rows, pricesFrom(settings.flowPrices), days, now) : null;
  const bars = rows ? weekBars(rows, now) : null;
  const top = bars ? Math.max(1, ...bars.map((b) => b.tokens)) : 1;
  const pct = s ? Math.round(s.cacheShare * 100) : 0;
  const fill = meterFill(s?.cacheShare ?? 0);
  const wd = (day: string) => dateFormat(localeOf(lang), { weekday: "short" }).format(parseDay(day));
  const periodLabel = t(`cost.days${days}` as "cost.days1");

  return (
    <>
      {/* Tokens are counted only for Claude Code: for other agents and terminals these cards are absent and
          "Projects" takes the space. */}
      {counted && (
        <>
          <section className="content-card metric ring-card" aria-label={t("metrics.tokens")}>
            <h2>{t("metrics.tokens")}</h2>
            <div className="mring" style={{ ["--lv" as string]: (s?.cacheShare ?? 0).toFixed(2) }}>
              <svg
                className="mring-svg"
                viewBox="0 0 140 140"
                role="img"
                aria-label={t("metrics.cacheLabel", { n: pct })}
              >
                <title>{t("metrics.cacheHint")}</title>
                <circle className="spin" cx="70" cy="70" r="66" />
                <circle className="track" cx="70" cy="70" r="52" />
                <circle
                  className="arc"
                  cx="70"
                  cy="70"
                  r="52"
                  strokeDasharray={RING}
                  strokeDashoffset={RING * (1 - (s?.cacheShare ?? 0))}
                />
                <circle className="ticks" cx="70" cy="70" r="40" />
                {/* Sigil ticks (Grimoire): "filled" — the cache share, the next one is "filling"; hidden in other styles. */}
                <g className="segs" transform="translate(70 70)">
                  {SEGS.map((d, i) => (
                    <path key={i} d={d} className={i < fill.full ? "on" : i === fill.next ? "next" : undefined} />
                  ))}
                </g>
                {/* Dial needle (Cathedral); hidden in other styles. */}
                <g className="needle" transform={`rotate(${Math.round((s?.cacheShare ?? 0) * 360)} 70 70)`}>
                  <line x1="70" y1="36" x2="70" y2="22" />
                </g>
                {/* Crystal (Citadel): ticks around the circle light up by cache share, a hexagon with facets in the centre;
                  hidden in other styles. */}
                <g className="xtal">
                  <circle className="rim" cx="70" cy="70" r="67" />
                  {XTICKS.map(([x1, y1, x2, y2], i) => (
                    <line
                      key={i}
                      x1={x1}
                      y1={y1}
                      x2={x2}
                      y2={y2}
                      className={i < Math.round((s?.cacheShare ?? 0) * 60) ? "on" : undefined}
                    />
                  ))}
                  <path className="hex" d={`M${HEX.map((p) => p.join(" ")).join("L")}Z`} />
                  {HEX.map((p, i) => (
                    <path key={i} className="facet" d={`M70 70L${p.join(" ")}L${HEX[(i + 1) % 6].join(" ")}Z`} />
                  ))}
                  <path
                    className="core"
                    d={`M${HEX.map(([x, y]) => `${(70 + (x - 70) * 0.45).toFixed(2)} ${(70 + (y - 70) * 0.45).toFixed(2)}`).join("L")}Z`}
                  />
                </g>
                <text x="70" y="74">
                  {s ? `${pct}%` : "…"}
                </text>
                <RingLabel text={t("metrics.cache")} />
              </svg>
              <div className="mlegend tabular">
                <span>
                  <b>{s ? compactTokens(s.tokens) : "…"}</b> {t("metrics.total")}
                </span>
                <span>
                  <b>{s ? compactTokens(s.output) : "…"}</b> {t("metrics.output")}
                </span>
                <span title={t("metrics.cachedHint")}>
                  <b>{s ? compactTokens(s.cached) : "…"}</b> {t("metrics.cached")}
                </span>
                <span>
                  <b>{s ? money(s.cost) : "…"}</b> {periodLabel.toLowerCase()}
                </span>
              </div>
            </div>
          </section>
          <section className="content-card metric bars-card" aria-label={t("metrics.weekLabel")}>
            <h2>{t("metrics.week")}</h2>
            <div className="mbars">
              {(bars ?? weekBars([], now)).map((b) => (
                <div
                  key={b.day}
                  className={`mcol${b.day === now ? " today" : ""}`}
                  title={`${b.day}: ${compactTokens(b.tokens)}`}
                >
                  {/* --h — bar height for the candle's flame and smoke (Grimoire). */}
                  <div className="mtrack" style={{ ["--h" as string]: `${Math.round((b.tokens / top) * 100)}%` }}>
                    <div className="mbar" style={{ height: `${Math.round((b.tokens / top) * 100)}%` }} />
                  </div>
                  <span className="mday">{wd(b.day)}</span>
                </div>
              ))}
            </div>
          </section>
        </>
      )}
      <section className="content-card metric" aria-label={t("metrics.controls")}>
        <h2>{t("metrics.controls")}</h2>
        <div className="stack" style={{ gap: 10 }}>
          <div className="row">
            {channel.running ? (
              <button className="btn grow" onClick={onStop}>
                <Icon name="stop" size={15} />
                {t("flow.stop")}
              </button>
            ) : (
              <button className="btn primary grow" onClick={onStart}>
                <Icon name="play" size={15} />
                {channel.exit !== null ? t("flow.restart") : t("flow.start")}
              </button>
            )}
            {counted && (
              <button className="btn grow" title={t("cost.title")} onClick={onCosts}>
                <Icon name="stats" size={15} />
                {t("cost.button")}
              </button>
            )}
          </div>
          {counted && (
            <div className="seg metric-seg" role="group" aria-label={t("cost.period")}>
              {PERIODS.map((d) => (
                <button key={d} aria-pressed={d === days} onClick={() => setDays(d)}>
                  {t(`cost.days${d}` as "cost.days1")}
                </button>
              ))}
            </div>
          )}
        </div>
      </section>
    </>
  );
}
