// Calendar in the right sidebar: markers for days with a report (a dot under the number) and with events. While a custom
// period is selected in statistics, it is highlighted; a click starts a new period, Shift+click ends it.
import { useEffect, useState } from "react";
import { api } from "../api";
import { useLang, useT, weekStart } from "../i18n";
import { monthGrid, monthRange, monthTitle, parseDay, today, weekdayShort } from "../lib/dates";
import { normalizeRange } from "../lib/statsRange";
import { useApp } from "../state/app";
import { Icon } from "./Icon";

export function Calendar() {
  const t = useT();
  const lang = useLang();
  const { day, setDay, rev, range, setRange } = useApp();
  const pick = (d: string, shiftKey: boolean) => {
    if (range) setRange(shiftKey ? normalizeRange(range.from, d) : { from: d, to: d });
    setDay(d);
  };
  const sel = parseDay(day);
  const [ym, setYm] = useState({ y: sel.getFullYear(), m: sel.getMonth() });
  const [marks, setMarks] = useState<{ reportDays: Set<string>; eventDays: Set<string> }>({
    reportDays: new Set(),
    eventDays: new Set(),
  });

  // A day in another month was selected (e.g. from a reminder) — the calendar switches to it.
  const [shownDay, setShownDay] = useState(day);
  if (shownDay !== day) {
    setShownDay(day);
    if (ym.y !== sel.getFullYear() || ym.m !== sel.getMonth()) setYm({ y: sel.getFullYear(), m: sel.getMonth() });
  }
  // A custom period was entered in the "from … to …" fields — the calendar shows the month of its end so the period is visible.
  const [shownEnd, setShownEnd] = useState(range?.to);
  if (shownEnd !== range?.to) {
    setShownEnd(range?.to);
    if (range) {
      const e = parseDay(range.to);
      if (ym.y !== e.getFullYear() || ym.m !== e.getMonth()) setYm({ y: e.getFullYear(), m: e.getMonth() });
    }
  }

  useEffect(() => {
    const [from, to] = monthRange(ym.y, ym.m);
    const g = monthGrid(ym.y, ym.m, weekStart(lang));
    api
      .marks(g[0].day < from ? g[0].day : from, g[41].day > to ? g[41].day : to)
      .then((m) => setMarks({ reportDays: new Set(m.reportDays), eventDays: new Set(m.eventDays) }))
      .catch(() => {});
  }, [ym, lang, rev.marks, rev.events, rev.messages, rev.report]);

  const shift = (n: number) =>
    setYm(({ y, m }) => {
      const d = new Date(y, m + n, 1);
      return { y: d.getFullYear(), m: d.getMonth() };
    });
  const now = today();

  return (
    <section className="cal raised" aria-label={monthTitle(ym.y, ym.m, lang)}>
      <div className="cal-head">
        <button
          className="icon-btn sm"
          onClick={() => shift(-1)}
          aria-label={t("cal.prevMonth")}
          title={t("cal.prevMonth")}
        >
          <Icon name="chevronLeft" />
        </button>
        <span>{monthTitle(ym.y, ym.m, lang)}</span>
        <button
          className="icon-btn sm"
          onClick={() => shift(1)}
          aria-label={t("cal.nextMonth")}
          title={t("cal.nextMonth")}
        >
          <Icon name="chevronRight" />
        </button>
      </div>
      <div className="cal-grid" role="grid">
        {weekdayShort(lang, weekStart(lang)).map((w) => (
          <div key={w} className="cal-wd">
            {w}
          </div>
        ))}
        {monthGrid(ym.y, ym.m, weekStart(lang)).map(({ day: d, inMonth }) => (
          <button
            key={d}
            role="gridcell"
            aria-selected={d === day}
            className={[
              "cal-day",
              inMonth ? "" : "out",
              d === now ? "today" : "",
              marks.reportDays.has(d) ? "has-report" : "",
              marks.eventDays.has(d) ? "has-event" : "",
              range && d >= range.from && d <= range.to ? "in-range" : "",
              range && (d === range.from || d === range.to) ? "range-edge" : "",
            ].join(" ")}
            onClick={(e) => pick(d, e.shiftKey)}
          >
            {parseDay(d).getDate()}
          </button>
        ))}
      </div>
      {day !== now && (
        <div className="row" style={{ justifyContent: "center", marginTop: 8 }}>
          <button className="btn sm" onClick={() => setDay(now)}>
            {t("common.today")}
          </button>
        </div>
      )}
    </section>
  );
}
