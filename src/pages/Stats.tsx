// Dashboard. "My work": working time (union of intervals), task time (parallel tasks each counted in full),
// median of working days, tasks and events per day. "Agents" is a separate view.
import { useEffect, useMemo, useState } from "react";
import { api, type DayStats, type DayTask } from "../api";
import { DateInput, Segmented } from "../components/ui";
import { useLang, useT, weekStart } from "../i18n";
import { TopBar } from "../layout/Shell";
import { hhmm, today } from "../lib/dates";
import {
  RANGE_KINDS,
  daysOf,
  normalizeRange,
  rangeFor,
  rangeLabel,
  shiftAnchor,
  shiftRange,
  type Range,
  type RangeKind,
} from "../lib/statsRange";
import { DayTimeline } from "../components/DayTimeline";
import { Icon } from "../components/Icon";
import { duration, median } from "../lib/format";
import { barPath, countTicks } from "../lib/chart";
import { ChartTip, HitBands, HoursChart, Kpi, Legend, dayLabel, dayTitle, useWidth } from "../components/Chart";
import { AgentStats } from "../components/AgentStats";
import { useApp } from "../state/app";

type View = "me" | "agents";

function TasksChart({ data, lang }: { data: DayStats[]; lang: string }) {
  const t = useT();
  const [ref, W] = useWidth<HTMLDivElement>();
  const [hover, setHover] = useState<number | null>(null);
  const Ht = 190;
  const m = { l: 52, r: 64, t: 12, b: 26 };
  const iw = Math.max(10, W - m.l - m.r);
  const ih = Ht - m.t - m.b;
  const ticks = countTicks(Math.max(1, ...data.map((d) => Math.max(d.messages, d.tasksCreated, d.tasksDone))));
  const max = ticks[ticks.length - 1];
  const slot = iw / data.length;
  // Three bars per day with a 2 px gap; together no wider than 60 % of the day and each no thicker than 8 px.
  const bw = Math.min(8, Math.max(2, (slot * 0.6 - 4) / 3));
  const x = (i: number) => m.l + (i + 0.5) * slot;
  const y = (v: number) => m.t + ih - (v / max) * ih;
  const series = [
    { key: "messages" as const, color: "var(--muted)", label: t("stats.records"), cls: "chart-bar muted" },
    { key: "tasksCreated" as const, color: "var(--accent2)", label: t("stats.tasks"), cls: "chart-bar alt" },
    { key: "tasksDone" as const, color: "var(--accent)", label: t("stats.tasksDone"), cls: "chart-bar" },
  ];
  const labelEvery = Math.ceil(data.length / Math.max(2, Math.floor(iw / 44)));
  return (
    <div ref={ref} className="chart">
      <svg width={W} height={Ht} role="img" aria-label={t("stats.tasksChart")}>
        {ticks.map((v) => (
          <g key={v}>
            <line className="chart-grid" x1={m.l} x2={W - m.r} y1={y(v)} y2={y(v)} />
            <text className="chart-axis" x={m.l - 8} y={y(v) + 4} textAnchor="end">
              {v}
            </text>
          </g>
        ))}
        {hover !== null && (
          <rect className="chart-hover" x={x(hover) - slot / 2 + 1} y={m.t} width={slot - 2} height={ih} rx={6} />
        )}
        {data.map((d, i) =>
          series.map((s, k) => (
            <path
              key={`${d.day}-${s.key}`}
              className={s.cls}
              d={barPath(x(i) - (3 * bw + 4) / 2 + k * (bw + 2), y(d[s.key]), bw, y(0) - y(d[s.key]))}
            />
          )),
        )}
        {data.map(
          (d, i) =>
            i % labelEvery === 0 && (
              <text key={d.day} className="chart-axis" x={x(i)} y={Ht - 6} textAnchor="middle">
                {dayLabel(d.day, i === 0, lang)}
              </text>
            ),
        )}
        <HitBands
          n={data.length}
          x0={m.l}
          slot={slot}
          top={m.t}
          height={ih + m.b}
          onPick={setHover}
          labels={data.map(
            (d) => `${dayTitle(d.day, lang)}: ${series.map((s) => `${s.label} ${d[s.key]}`).join(", ")}`,
          )}
        />
      </svg>
      {hover !== null && (
        <ChartTip
          x={x(hover)}
          width={W}
          title={dayTitle(data[hover].day, lang)}
          rows={series.map((s) => ({ key: "bar", color: s.color, label: s.label, value: String(data[hover][s.key]) }))}
        />
      )}
      <Legend items={series.map((s) => ({ key: "bar", color: s.color, label: s.label }))} />
    </div>
  );
}

export default function Stats() {
  const t = useT();
  const lang = useLang();
  const { day, setDay, settings, setSetting, range, setRange } = useApp();
  const view: View = settings.statsView === "agents" ? "agents" : "me";
  const kind: RangeKind = (RANGE_KINDS as readonly string[]).includes(settings.statsPeriod as string)
    ? (settings.statsPeriod as RangeKind)
    : "month";
  const saved = settings.statsCustom as Range | undefined;
  // A custom period lives in the calendar on the right (click = start, Shift+click = end) while it is selected.
  useEffect(() => {
    if (kind !== "custom") return;
    setRange(rangeFor("custom", day, saved));
    return () => setRange(null);
    // Only when "Custom" is chosen; after that the period is changed by the calendar, arrows and fields.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [kind]);
  const r = kind === "custom" ? (range ?? rangeFor("custom", day, saved)) : rangeFor(kind, day, null, weekStart(lang));
  useEffect(() => {
    if (kind === "custom" && range && (range.from !== saved?.from || range.to !== saved?.to))
      void setSetting("statsCustom", range);
  }, [kind, range, saved, setSetting]);
  const days = useMemo(() => daysOf(r), [r.from, r.to]); // eslint-disable-line react-hooks/exhaustive-deps
  const move = (dir: -1 | 1) =>
    kind === "custom" ? setRange(shiftRange(r, dir)) : setDay(shiftAnchor(kind, day, dir));
  // Swapped dates are put in order and a text says so, until the period is changed another way (calendar, arrows).
  // Limiting the fields' bounds instead would just turn a field red without an explanation.
  const [swappedTo, setSwappedTo] = useState<Range | null>(null);
  const setCustom = (from: string, to: string) => {
    if (!from || !to) return;
    const next = normalizeRange(from, to);
    setSwappedTo(from > to ? next : null);
    setRange(next);
  };
  const swapped = !!swappedTo && swappedTo.from === r.from && swappedTo.to === r.to;
  return (
    <>
      <TopBar title={t("stats.title")} />
      <div className="page stack" style={{ gap: 18 }}>
        <div className="row wrap stats-controls">
          <Segmented<View>
            value={view}
            onChange={(v) => void setSetting("statsView", v)}
            label={t("stats.view")}
            options={[
              { value: "me", label: t("stats.viewMe") },
              { value: "agents", label: t("stats.viewAgents") },
            ]}
          />
          <span className="grow" />
          <div className="row stats-nav" role="group" aria-label={t("stats.period")}>
            <button
              className="icon-btn sm"
              onClick={() => move(-1)}
              aria-label={t("stats.prev")}
              title={t("stats.prev")}
            >
              <Icon name="chevronLeft" />
            </button>
            <span className="stats-range nowrap">{rangeLabel(kind, r, lang)}</span>
            <button
              className="icon-btn sm"
              onClick={() => move(1)}
              aria-label={t("stats.next")}
              title={t("stats.next")}
            >
              <Icon name="chevronRight" />
            </button>
          </div>
          <Segmented<RangeKind>
            value={kind}
            onChange={(v) => void setSetting("statsPeriod", v)}
            label={t("stats.period")}
            options={RANGE_KINDS.map((k) => ({ value: k, label: t(`stats.range.${k}`) }))}
          />
        </div>
        {kind === "custom" && (
          <div className="row wrap small stats-custom">
            <span className="row">
              {t("stats.from")}{" "}
              <DateInput small value={r.from} label={t("stats.from")} onChange={(v) => setCustom(v, r.to)} />
            </span>
            <span className="row">
              {t("stats.to")}{" "}
              <DateInput small value={r.to} label={t("stats.to")} onChange={(v) => setCustom(r.from, v)} />
            </span>
            {swapped ? (
              <span className="muted" role="status">
                {t("stats.customSwapped")}
              </span>
            ) : (
              <span className="muted">{t("stats.customHint")}</span>
            )}
          </div>
        )}
        {view === "agents" ? <AgentStats days={days} /> : <MyStats days={days} />}
      </div>
    </>
  );
}

/** My work: the user's time, tasks and events (without agents); for a single day, a task timeline. */
function MyStats({ days }: { days: string[] }) {
  const t = useT();
  const lang = useLang();
  const { rev, fail } = useApp();
  const single = days.length === 1;
  // The response is tied to its request: if the period is switched quickly, a late response for the old one won't overwrite the new one.
  const key = `${days[0]}:${days.length}`;
  const [got, setGot] = useState<{ key: string; data: DayStats[]; tasks: DayTask[] } | null>(null);
  useEffect(() => {
    let live = true;
    const k = `${days[0]}:${days.length}`;
    Promise.all([api.stats(days), single ? api.statsDayTasks(days[0]) : Promise.resolve([] as DayTask[])])
      .then(([data, tasks]) => {
        if (live) setGot({ key: k, data, tasks });
      })
      .catch(fail);
    return () => {
      live = false;
    };
  }, [days, single, rev.tasks, rev.messages, rev.events, fail]);
  const data = useMemo(() => (got?.key === key ? got.data : []), [got, key]);
  const own = useMemo(() => (got?.key === key ? got.tasks.filter((x) => x.channelId === null) : []), [got, key]);

  const sum = useMemo(() => {
    const worked = data.filter((d) => d.workTimeMs > 0);
    const total = (k: keyof DayStats) => data.reduce((s, d) => s + (d[k] as number), 0);
    return {
      work: total("workTimeMs"),
      task: total("taskTimeMs"),
      avg: worked.length ? total("workTimeMs") / worked.length : 0,
      median: median(worked.map((d) => d.workTimeMs)),
      done: total("tasksDone"),
      created: total("tasksCreated"),
      evDone: total("eventsDone"),
      evMissed: total("eventsMissed"),
      records: total("messages"),
    };
  }, [data]);
  const span = useMemo(() => {
    const parts = own.flatMap((x) => x.parts);
    return parts.length
      ? `${hhmm(Math.min(...parts.map((p) => p[0])))}–${hhmm(Math.max(...parts.map((p) => p[1])))}`
      : "—";
  }, [own]);

  return (
    <>
      <div className="stats-kpis">
        <Kpi
          label={t("stats.workTime")}
          value={duration(sum.work, lang)}
          sub={`${t("stats.taskTime")}: ${duration(sum.task, lang)}`}
        />
        {single ? (
          <Kpi label={t("stats.daySpan")} value={span} sub={t("stats.daySpanHint")} />
        ) : (
          <Kpi
            label={t("stats.median")}
            value={duration(sum.median, lang)}
            sub={`⌀ ${duration(sum.avg, lang)} ${t("stats.perDay")}`}
          />
        )}
        <Kpi
          label={t("stats.tasksDone")}
          value={`${sum.done} / ${sum.created}`}
          sub={`${t("stats.records")}: ${sum.records}`}
        />
        <Kpi
          label={t("stats.events")}
          value={`${sum.evDone} / ${sum.evDone + sum.evMissed}`}
          sub={`${t("stats.eventsDone")} · ${sum.evMissed} ${t("stats.eventsMissed")}`}
        />
      </div>
      {sum.work === 0 && (
        <p className="muted small" style={{ margin: 0 }}>
          {t("stats.noTime")}
        </p>
      )}
      {single
        ? own.length > 0 && (
            <section className="content-card stack" style={{ padding: "14px 16px" }}>
              <h3>{t("stats.dayTasks")}</h3>
              <DayTimeline
                lang={lang}
                label={t("stats.dayTasks")}
                today={days[0] === today()}
                rows={own.map((x) => ({
                  key: String(x.id),
                  label: x.title,
                  parts: x.parts,
                  totalMs: x.totalMs,
                  done: x.done,
                }))}
              />
            </section>
          )
        : data.length > 0 && (
            <>
              <section className="content-card stack" style={{ padding: "14px 16px" }}>
                <h3>{t("stats.timeChart")}</h3>
                <HoursChart
                  days={data.map((d) => d.day)}
                  ms={data.map((d) => d.workTimeMs)}
                  label={t("stats.workTime")}
                  median={t("stats.medianCurve")}
                  lang={lang}
                  tip={(i) => [{ key: "none", label: t("stats.taskTime"), value: duration(data[i].taskTimeMs, lang) }]}
                />
              </section>
              <section className="content-card stack" style={{ padding: "14px 16px" }}>
                <h3>{t("stats.tasksChart")}</h3>
                <TasksChart data={data} lang={lang} />
              </section>
            </>
          )}
    </>
  );
}
