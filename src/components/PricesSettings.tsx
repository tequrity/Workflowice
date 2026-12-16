// "Settings → Flow → Model prices": $ per 1M tokens for estimating agent costs.
import { useState } from "react";
import { useT } from "../i18n";
import { DEFAULT_PRICES, pricesFrom, type Price } from "../lib/costs";
import { useApp } from "../state/app";
import { Icon } from "./Icon";
import { Confirm } from "./ui";

const COLS = ["input", "output", "write5m", "write1h", "read"] as const;

/** A price is a non-negative finite number; an empty field is not a price. */
export const priceOk = (v: string) => v.trim() !== "" && Number.isFinite(Number(v)) && Number(v) >= 0;

export function PricesSettings() {
  const t = useT();
  const { settings, setSetting, fail } = useApp();
  const [draft, setDraft] = useState<Price[]>(pricesFrom(settings.flowPrices));
  // What the user types in a price cell while it is not yet a number (empty, "-", "1."): the field does not jump
  // to 0, and a negative or non-number value is highlighted and not saved.
  const [raw, setRaw] = useState<Record<string, string>>({});
  const [ask, setAsk] = useState<null | { text: string; yes: string; run: () => void }>(null);
  const save = (list: Price[]) => {
    setDraft(list);
    setSetting(
      "flowPrices",
      list.filter((p) => p.model.trim()),
    ).catch(fail);
  };
  const replace = (list: Price[]) => {
    setRaw({});
    save(list);
  };
  const patch = (i: number, p: Partial<Price>) => save(draft.map((x, j) => (j === i ? { ...x, ...p } : x)));
  return (
    <div className="stack">
      <p className="muted small" style={{ margin: 0 }}>
        {t("price.intro")}
      </p>
      <div className="price-table-wrap">
        <table className="cost-table price-table">
          <thead>
            <tr>
              <th>{t("price.model")}</th>
              {COLS.map((c) => (
                <th key={c} className="num">
                  {t(`price.${c}` as "price.input")}
                </th>
              ))}
              <th />
            </tr>
          </thead>
          <tbody>
            {draft.map((p, i) => (
              <tr key={i}>
                <td>
                  <input
                    className="input"
                    value={p.model}
                    maxLength={80}
                    aria-label={t("price.model")}
                    onChange={(e) => patch(i, { model: e.target.value })}
                  />
                </td>
                {COLS.map((c) => (
                  <td key={c}>
                    {(() => {
                      const k = `${i}:${c}`;
                      const bad = raw[k] !== undefined && !priceOk(raw[k]);
                      return (
                        <input
                          className="input num"
                          type="number"
                          min={0}
                          step="0.01"
                          value={raw[k] ?? p[c]}
                          aria-label={`${p.model}: ${t(`price.${c}` as "price.input")}`}
                          aria-invalid={bad || undefined}
                          title={bad ? t("price.bad") : undefined}
                          onChange={(e) => {
                            const v = e.target.value;
                            setRaw((r) => ({ ...r, [k]: v }));
                            if (priceOk(v)) patch(i, { [c]: Number(v) });
                          }}
                          onBlur={() =>
                            setRaw((r) => {
                              const rest = { ...r };
                              delete rest[k];
                              return rest;
                            })
                          }
                        />
                      );
                    })()}
                  </td>
                ))}
                <td>
                  <button
                    className="icon-btn sm"
                    title={t("common.delete")}
                    aria-label={`${t("common.delete")}: ${p.model}`}
                    onClick={() => {
                      const run = () => replace(draft.filter((_, j) => j !== i));
                      if (p.model.trim())
                        setAsk({ yes: t("common.delete"), text: t("price.deleteConfirm", { model: p.model }), run });
                      else run();
                    }}
                  >
                    <Icon name="trash" size={15} />
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <div className="row wrap">
        <button
          className="btn sm"
          onClick={() => setDraft([...draft, { model: "", input: 0, output: 0, write5m: 0, write1h: 0, read: 0 }])}
        >
          <Icon name="plus" size={15} />
          {t("price.add")}
        </button>
        <button
          className="btn sm"
          onClick={() =>
            setAsk({ yes: t("common.restore"), text: t("price.resetConfirm"), run: () => replace(DEFAULT_PRICES) })
          }
        >
          <Icon name="restore" size={15} />
          {t("price.reset")}
        </button>
      </div>
      {ask && (
        <Confirm
          danger
          text={ask.text}
          yesLabel={ask.yes}
          onNo={() => setAsk(null)}
          onYes={() => {
            const a = ask;
            setAsk(null);
            a.run();
          }}
        />
      )}
    </div>
  );
}
