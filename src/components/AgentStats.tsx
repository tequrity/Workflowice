// Agent stats: agents' active time in Flow channels, commits and costs, kept separate from the user's own work.
// Costs come from Claude Code logs, which are kept per project folder: channels in the same folder share costs, and
// the folder is counted once in the total. For a single day, a channel timeline is shown.
import { useEffect, useMemo, useState } from "react";
import { api, type AgentDay, type DayTask, type FlowUsage } from "../api";
import { useLang, useT } from "../i18n";
import { agentSummary, usageDaysFor } from "../lib/agentStats";
import { money, pricesFrom } from "../lib/costs";
import { today } from "../lib/dates";
import { duration } from "../lib/format";
import { useApp } from "../state/app";
import { HoursChart, Kpi } from "./Chart";
import { DayTimeline } from "./DayTimeline";

type Usage = { folders: Map<string, FlowUsage[]>; folderOf: Map<number, string> };

export function AgentStats({ days }: { days: string[] }) {
  const t = useT();
  const lang = useLang();
  const { rev, settings, fail } = useApp();
  const single = days.length === 1;
  const key = `${days[0]}:${days.length}`;
  // Responses are tied to the request: a late response for an old period will not overwrite the new one.
  const [got, setGot] = useState<{ key: string; rows: AgentDay[]; tasks: DayTask[] } | null>(null);
  useEffect(() => {
    let live = true;
    const k = `${days[0]}:${days.length}`;
    Promise.all([api.statsAgents(days), single ? api.statsDayTasks(days[0]) : Promise.resolve([] as DayTask[])])
      .then(([rows, tasks]) => {
        if (live) setGot({ key: k, rows, tasks });
      })
      .catch(fail);
    return () => {
      live = false;
    };
  }, [days, single, rev.tasks, fail]);
  const rows = useMemo(() => (got?.key === key ? got.rows : []), [got, key]);

  // Costs come from Claude Code logs for channel folders that still exist (read from today backwards).
  const [usage, setUsage] = useState<{ key: string } & Usage>({ key: "", folders: new Map(), folderOf: new Map() });
  useEffect(() => {
    let live = true;
    const k = `${days[0]}:${days.length}`;
    const back = usageDaysFor(days[0] ?? today(), today());
    api
      .flowChannels()
      .then(async (list) => {
        const claude = list.filter((c) => c.agent === "claude");
        const folderOf = new Map(claude.map((c) => [c.id, c.dir]));
        // One folder, one request: its log is shared by all its channels.
        const firsts = [...new Map(claude.map((c) => [c.dir, c.id])).entries()];
        const pairs = await Promise.all(
          firsts.map(([dir, id]) =>
            api
              .flowUsage(id, back)
              .then((u) => [dir, u] as const)
              .catch(() => [dir, [] as FlowUsage[]] as const),
          ),
        );
        if (live) setUsage({ key: k, folders: new Map(pairs), folderOf });
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [days]);

  const s = useMemo(
    () =>
      agentSummary(
        rows,
        days,
        usage.key === key ? usage.folders : new Map(),
        usage.folderOf,
        pricesFrom(settings.flowPrices),
      ),
    [rows, days, usage, key, settings.flowPrices],
  );
  const byDay = useMemo(() => {
    const m = new Map<string, AgentDay[]>();
    for (const r of rows) m.set(r.day, [...(m.get(r.day) ?? []), r]);
    return m;
  }, [rows]);
  const timeline = useMemo(
    () =>
      (got?.key === key ? got.tasks : [])
        .filter((x) => x.channelId !== null)
        .map((x) => ({ key: String(x.id), label: x.title.split(" · ")[0], parts: x.parts, totalMs: x.totalMs })),
    [got, key],
  );

  const costHint = s.unpriced.length
    ? t("stats.costUnpriced", { models: s.unpriced.join(", ") })
    : s.partial
      ? t("stats.costPartial")
      : t("stats.costHint");

  return (
    <>
      <div className="stats-kpis">
        <Kpi
          label={t("stats.agentTime")}
          value={duration(s.totalMs, lang)}
          sub={
            !single && s.activeDays
              ? `⌀ ${duration(s.totalMs / s.activeDays, lang)} ${t("stats.perActiveDay")}`
              : undefined
          }
        />
        <Kpi
          label={single ? t("stats.agentChannelsDay") : t("stats.agentDays")}
          value={single ? String(s.channels.length) : `${s.activeDays} / ${days.length}`}
          sub={single ? undefined : t("stats.agentChannels", { n: s.channels.length })}
        />
        <Kpi label={t("stats.commits")} value={String(s.commits)} />
        <Kpi
          label={t("stats.cost")}
          value={s.cost === null ? "—" : `${s.partial ? "≥ " : ""}${money(s.cost)}`}
          sub={costHint}
        />
      </div>
      {s.totalMs === 0 ? (
        <p className="muted small" style={{ margin: 0 }}>
          {t("stats.agentsEmpty")}
        </p>
      ) : (
        <>
          <section className="content-card stack" style={{ padding: "14px 16px" }}>
            <h3>{single ? t("stats.agentDayChart") : t("stats.agentChart")}</h3>
            {single ? (
              <DayTimeline lang={lang} label={t("stats.agentDayChart")} rows={timeline} today={days[0] === today()} />
            ) : (
              <HoursChart
                days={days}
                ms={s.perDay}
                label={t("stats.agentTime")}
                lang={lang}
                tip={(i) =>
                  [...(byDay.get(days[i]) ?? [])]
                    .sort((a, b) => b.activeMs - a.activeMs)
                    .slice(0, 4)
                    .map((r) => ({ key: "none" as const, label: r.name, value: duration(r.activeMs, lang) }))
                }
              />
            )}
          </section>
          <section className="content-card stack" style={{ padding: "14px 16px" }}>
            <h3>{t("stats.agentTable")}</h3>
            <table className="cost-table agent-table">
              <thead>
                <tr>
                  <th>{t("stats.channel")}</th>
                  <th>{t("stats.agentTime")}</th>
                  <th>{t("stats.days")}</th>
                  <th>{t("stats.commits")}</th>
                  <th>{t("stats.cost")}</th>
                </tr>
              </thead>
              <tbody>
                {s.channels.map((c) => (
                  <tr key={c.channelId}>
                    <td>{c.name}</td>
                    <td>{duration(c.ms, lang)}</td>
                    <td>{c.days}</td>
                    <td>{c.commits}</td>
                    <td
                      title={
                        c.cost === null
                          ? t("stats.costUnknown")
                          : c.sharedWith.length
                            ? t("stats.costShared", { names: c.sharedWith.join(", ") })
                            : undefined
                      }
                    >
                      {c.cost === null ? "—" : `${money(c.cost)}${c.sharedWith.length ? " *" : ""}`}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
            {s.channels.some((c) => c.sharedWith.length) && (
              <p className="muted small" style={{ margin: 0 }}>
                * {t("stats.costSharedNote")}
              </p>
            )}
          </section>
        </>
      )}
    </>
  );
}
