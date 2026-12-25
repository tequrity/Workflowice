// Channel agent costs: tokens per day from Claude Code session files and their cost from the price table in
// "Settings → Flow". For Pro/Max subscriptions it is only an estimate.
import { costDays } from "./FlowMetrics";
import { useEffect, useState } from "react";
import type { FlowUsage } from "../api";
import { useT } from "../i18n";
import { byDay, compactTokens, costOf, money, pricesFrom, tokensOf } from "../lib/costs";
import { SETTINGS_TAB_KEY } from "../lib/flow";
import { useApp } from "../state/app";
import { Icon } from "./Icon";

const PERIODS = [1, 7, 30] as const;

export function ChannelCosts({
  id,
  read,
  agent,
  onClose,
  onPrices,
}: {
  /** The channel; a new one needs new numbers. */
  id: number | string;
  /** What it used in the last days, here or on another computer. */
  read: (days: number) => Promise<FlowUsage[]>;
  agent: string;
  onClose: () => void;
  onPrices: () => void;
}) {
  const t = useT();
  const { settings, setSetting, fail } = useApp();
  const days = costDays(settings.flowCostDays);
  const setDays = (d: number) => {
    setSetting("flowCostDays", d).catch(fail);
  };
  // The response is tied to its request: until the new one arrives, show "loading" rather than the old period.
  const [got, setGot] = useState<{ key: string; rows: FlowUsage[] } | null>(null);
  const key = `${id}:${days}`;
  const rows = got?.key === key ? got.rows : undefined;
  useEffect(() => {
    let live = true;
    read(days)
      .then((r) => {
        if (live) setGot({ key: `${id}:${days}`, rows: r });
      })
      .catch(fail);
    return () => {
      live = false;
    };
  }, [id, read, days, fail]);

  const prices = pricesFrom(settings.flowPrices);
  const daysList = rows ? byDay(rows, prices) : [];
  const total = daysList.reduce((s, d) => s + d.cost, 0);
  const tokens = daysList.reduce((s, d) => s + d.tokens, 0);
  const cached = daysList.reduce((s, d) => s + d.cached, 0);
  const models = new Map<string, { tokens: number; cost: number | null }>();
  for (const r of rows ?? []) {
    const m = models.get(r.model) ?? { tokens: 0, cost: 0 };
    const c = costOf(r, prices);
    models.set(r.model, { tokens: m.tokens + tokensOf(r), cost: c === null || m.cost === null ? null : m.cost + c });
  }
  const unpriced = [...new Set(daysList.flatMap((d) => d.unpriced))];

  return (
    <div className="flow-diff stack">
      <div className="row">
        <h2 className="grow" style={{ margin: 0, fontSize: "1.05em" }}>
          {t("cost.title")}
        </h2>
        <div className="seg" role="group" aria-label={t("cost.period")}>
          {PERIODS.map((d) => (
            <button key={d} className={d === days ? "on" : ""} aria-pressed={d === days} onClick={() => setDays(d)}>
              {t(`cost.days${d}` as "cost.days1")}
            </button>
          ))}
        </div>
        <button className="icon-btn sm" title={t("common.close")} aria-label={t("common.close")} onClick={onClose}>
          <Icon name="x" size={16} />
        </button>
      </div>
      {agent !== "claude" ? (
        <p className="muted">{t("cost.onlyClaude")}</p>
      ) : rows === undefined ? (
        <p className="muted">{t("common.loading")}</p>
      ) : rows.length === 0 ? (
        <p className="muted">{t("cost.none")}</p>
      ) : (
        <>
          <div className="row wrap" style={{ gap: 24 }}>
            <div>
              <div className="muted small">{t("cost.total")}</div>
              <div className="cost-big tabular">{money(total)}</div>
            </div>
            <div>
              <div className="muted small">{t("cost.tokens")}</div>
              <div className="cost-big tabular">{compactTokens(tokens)}</div>
            </div>
            <div title={t("metrics.cachedHint")}>
              <div className="muted small">{t("cost.cached")}</div>
              <div className="cost-big tabular muted">{compactTokens(cached)}</div>
            </div>
          </div>
          <table className="cost-table">
            <thead>
              <tr>
                <th>{t("cost.day")}</th>
                <th className="num">{t("cost.tokens")}</th>
                <th className="num">{t("cost.money")}</th>
              </tr>
            </thead>
            <tbody>
              {daysList.map((d) => (
                <tr key={d.day}>
                  <td>{d.day}</td>
                  <td className="num tabular">{compactTokens(d.tokens)}</td>
                  <td className="num tabular">
                    {money(d.cost)}
                    {d.unpriced.length > 0 && " *"}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
          <table className="cost-table">
            <thead>
              <tr>
                <th>{t("cost.model")}</th>
                <th className="num">{t("cost.tokens")}</th>
                <th className="num">{t("cost.money")}</th>
              </tr>
            </thead>
            <tbody>
              {[...models].map(([m, v]) => (
                <tr key={m}>
                  <td>
                    <bdi dir="ltr">{m}</bdi>
                  </td>
                  <td className="num tabular">{compactTokens(v.tokens)}</td>
                  <td className="num tabular">{v.cost === null ? t("cost.noPrice") : money(v.cost)}</td>
                </tr>
              ))}
            </tbody>
          </table>
          {unpriced.length > 0 && (
            <p className="muted small">* {t("cost.unpriced", { models: unpriced.join(", ") })}</p>
          )}
        </>
      )}
      <p className="muted small" style={{ margin: 0 }}>
        {t("cost.note")}{" "}
        <button
          className="link-btn"
          onClick={() => {
            sessionStorage.setItem(SETTINGS_TAB_KEY, "flow");
            onPrices();
          }}
        >
          {t("cost.editPrices")}
        </button>
      </p>
    </div>
  );
}
