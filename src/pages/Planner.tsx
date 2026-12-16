// Planner: a month or week grid with events. The selected day is shared with the calendar on the right, so the
// day's event list with "done" checkboxes shows in the right panel. An event can be dragged to another day
// (in week view, also to another time); double-clicking a day or hour creates an event right there.
import { useEffect, useMemo, useRef, useState } from "react";
import { api, type PlannerEvent } from "../api";
import { EventDialog } from "../components/EventDialog";
import { Icon } from "../components/Icon";
import { Segmented } from "../components/ui";
import { useLang, useT, weekStart } from "../i18n";
import { TopBar } from "../layout/Shell";
import { addDays, formatDay, hhmm, monthGrid, monthTitle, pad, parseDay, today, weekdayShort } from "../lib/dates";
import { byDay, EVENT_MIN, layoutDay, movedStart, weekDays } from "../lib/planner";
import { useNarrow } from "../lib/platform";
import { Calendar } from "../components/Calendar";
import { DayPanel } from "../components/DayPanel";
import { useApp } from "../state/app";

type View = "month" | "week";
const PX_PER_MIN = 0.8;
const MAX_IN_CELL = 3;
const WEEK_FROM_MIN = 7 * 60;

/**
 * Where to scroll the week to: 07:00, or half an hour before the earliest event if there are earlier ones (otherwise
 * they would be hidden above the edge with no hint).
 */
function weekStartMin(events: PlannerEvent[]): number {
  const mins = events.map((e) => {
    const d = new Date(e.startAt);
    return d.getHours() * 60 + d.getMinutes();
  });
  const first = Math.min(WEEK_FROM_MIN, ...mins);
  return first < WEEK_FROM_MIN ? Math.max(0, Math.floor(first / 30) * 30 - 30) : WEEK_FROM_MIN;
}

/** Event reminder minutes (as in the event dialog), so moving an event does not lose them. */
const offsetsOf = (e: PlannerEvent) =>
  e.reminders
    .filter((r) => r.offsetMin >= 0)
    .map((r) => r.offsetMin)
    .filter((v, i, a) => a.indexOf(v) === i);

function Chip({ e, onOpen }: { e: PlannerEvent; onOpen: (id: number) => void }) {
  return (
    <button
      className={`plan-ev ${e.status}`}
      draggable
      title={`${hhmm(e.startAt)} ${e.title}`}
      onDragStart={(d) => {
        d.dataTransfer.setData("text/x-event", String(e.id));
        d.dataTransfer.effectAllowed = "move";
      }}
      onClick={(x) => {
        x.stopPropagation();
        onOpen(e.id);
      }}
      onDoubleClick={(x) => x.stopPropagation()}
    >
      {e.status === "in_progress" && <span aria-hidden>▶ </span>}
      <span className="tabular">{hhmm(e.startAt)}</span>{" "}
      {e.repeat && (
        <span className="plan-rep" aria-hidden>
          ↻
        </span>
      )}{" "}
      {e.title}
    </button>
  );
}

export default function Planner() {
  const t = useT();
  const lang = useLang();
  const { day, setDay, rev, bump, fail, setOpenEventId, settings, setSetting } = useApp();
  const narrow = useNarrow();
  const view: View = settings.plannerView === "week" ? "week" : "month";
  const [loaded, setLoaded] = useState<{ range: string; list: PlannerEvent[] }>({ range: "", list: [] });
  const events = loaded.list;
  const [creating, setCreating] = useState<{ day: string; time?: string } | null>(null);
  const weekBody = useRef<HTMLDivElement>(null);
  const sel = parseDay(day);
  const grid = useMemo(
    () =>
      view === "month"
        ? monthGrid(sel.getFullYear(), sel.getMonth(), weekStart(lang))
        : weekDays(day, weekStart(lang)).map((d) => ({ day: d, inMonth: true })),
    // eslint-disable-next-line react-hooks/exhaustive-deps -- `sel` is derived from `day`
    [view, day, lang],
  );
  const from = grid[0].day;
  const to = grid[grid.length - 1].day;

  const range = `${from}/${to}`;
  useEffect(() => {
    api
      .events(from, to)
      .then((list) => setLoaded({ range, list }))
      .catch(() => setLoaded({ range, list: [] }));
  }, [from, to, range, rev.events]);

  // The week opens at morning rather than midnight (or near an early event), once per week after its events have
  // arrived, so event updates do not jerk a scroll position the user already changed.
  const scrolledFor = useRef("");
  useEffect(() => {
    if (view !== "week") {
      scrolledFor.current = "";
      return;
    }
    if (loaded.range !== range || scrolledFor.current === range) return;
    scrolledFor.current = range;
    weekBody.current?.scrollTo({ top: weekStartMin(loaded.list) * PX_PER_MIN });
  }, [view, range, loaded]);

  const days = byDay(events);
  const now = today();
  const shift = (n: number) => {
    if (view === "week") return setDay(addDays(day, 7 * n));
    const d = new Date(sel.getFullYear(), sel.getMonth() + n, 1);
    setDay(`${d.getFullYear()}-${pad(d.getMonth() + 1)}-01`);
  };
  const move = (id: number, toDay: string, minutes?: number) => {
    const e = events.find((x) => x.id === id);
    if (!e) return;
    const startAt = movedStart(e.startAt, toDay, minutes);
    if (startAt === e.startAt) return;
    // Dragging one event of a series moves only that occurrence.
    api
      .updateEvent(e.id, e.title, startAt, offsetsOf(e), { scope: "one", repeat: e.repeat, until: e.repeatUntil })
      .then(() => bump("events", "marks"))
      .catch(fail);
  };
  const dropId = (d: React.DragEvent) => Number(d.dataTransfer.getData("text/x-event")) || null;
  const title =
    view === "month"
      ? monthTitle(sel.getFullYear(), sel.getMonth(), lang)
      : `${formatDay(from, lang, { day: "numeric", month: "short" })} – ${formatDay(to, lang, { day: "numeric", month: "short", year: "numeric" })}`;

  // Phone: month cells are too narrow for events, so show the calendar and the selected day's events, like the desktop right column.
  if (narrow) {
    return (
      <>
        <TopBar title={t("nav.planner")}>
          <button className="btn primary sm" onClick={() => setCreating({ day })}>
            <Icon name="plus" size={16} />
            {t("ev.addEvent")}
          </button>
        </TopBar>
        <div className="page plan-phone">
          <Calendar />
          <DayPanel />
        </div>
        {creating && <EventDialog initialDay={creating.day} onClose={() => setCreating(null)} />}
      </>
    );
  }

  return (
    <>
      <TopBar
        title={
          <>
            {t("nav.planner")}{" "}
            <span className="muted small" style={{ fontWeight: 500 }}>
              {title}
            </span>
          </>
        }
      >
        <button className="icon-btn" onClick={() => shift(-1)} aria-label={t("plan.prev")} title={t("plan.prev")}>
          <Icon name="chevronLeft" />
        </button>
        <button className="btn sm" onClick={() => setDay(now)}>
          {t("common.today")}
        </button>
        <button className="icon-btn" onClick={() => shift(1)} aria-label={t("plan.next")} title={t("plan.next")}>
          <Icon name="chevronRight" />
        </button>
        <Segmented<View>
          value={view}
          label={t("plan.view")}
          onChange={(v) => void setSetting("plannerView", v)}
          options={[
            { value: "month", label: t("plan.month") },
            { value: "week", label: t("plan.week") },
          ]}
        />
        <button className="btn primary sm" onClick={() => setCreating({ day })}>
          <Icon name="plus" size={16} />
          {t("ev.addEvent")}
        </button>
      </TopBar>

      {view === "month" ? (
        <div className="page plan-page">
          <div className="plan-month" role="grid" aria-label={title}>
            {weekdayShort(lang, weekStart(lang)).map((w) => (
              <div key={w} className="plan-wd">
                {w}
              </div>
            ))}
            {grid.map(({ day: d, inMonth }) => {
              const list = days.get(d) ?? [];
              return (
                <div
                  key={d}
                  role="gridcell"
                  aria-selected={d === day}
                  tabIndex={0}
                  className={["plan-cell", inMonth ? "" : "out", d === now ? "today" : "", d === day ? "sel" : ""].join(
                    " ",
                  )}
                  onClick={() => setDay(d)}
                  onDoubleClick={() => setCreating({ day: d })}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") setCreating({ day: d });
                  }}
                  onDragOver={(e) => {
                    e.preventDefault();
                    e.currentTarget.classList.add("drop");
                  }}
                  onDragLeave={(e) => e.currentTarget.classList.remove("drop")}
                  onDrop={(e) => {
                    e.preventDefault();
                    e.currentTarget.classList.remove("drop");
                    const id = dropId(e);
                    if (id) move(id, d);
                  }}
                >
                  <div className="plan-num">{parseDay(d).getDate()}</div>
                  {list.slice(0, MAX_IN_CELL).map((e) => (
                    <Chip key={e.id} e={e} onOpen={setOpenEventId} />
                  ))}
                  {list.length > MAX_IN_CELL && (
                    <div className="plan-more small muted">{t("plan.more", { n: list.length - MAX_IN_CELL })}</div>
                  )}
                </div>
              );
            })}
          </div>
        </div>
      ) : (
        <div className="plan-week">
          <div className="plan-week-head">
            <div />
            {grid.map(({ day: d }) => (
              <button
                key={d}
                className={["plan-week-day", d === now ? "today" : "", d === day ? "sel" : ""].join(" ")}
                onClick={() => setDay(d)}
              >
                {formatDay(d, lang, { weekday: "short", day: "numeric" })}
              </button>
            ))}
          </div>
          <div ref={weekBody} className="plan-week-body">
            <div className="plan-hours">
              {Array.from({ length: 24 }, (_, h) => (
                <div key={h} style={{ height: 60 * PX_PER_MIN }}>
                  {pad(h)}:00
                </div>
              ))}
            </div>
            {grid.map(({ day: d }) => {
              const minuteAt = (e: React.MouseEvent | React.DragEvent) =>
                (e.clientY - e.currentTarget.getBoundingClientRect().top) / PX_PER_MIN;
              return (
                <div
                  key={d}
                  className={`plan-col${d === now ? " today" : ""}`}
                  style={{ height: 24 * 60 * PX_PER_MIN }}
                  onDoubleClick={(e) => {
                    const m = Math.floor(minuteAt(e) / 30) * 30;
                    setCreating({ day: d, time: `${pad(Math.floor(m / 60))}:${pad(m % 60)}` });
                  }}
                  onDragOver={(e) => e.preventDefault()}
                  onDrop={(e) => {
                    e.preventDefault();
                    const id = dropId(e);
                    if (id) move(id, d, minuteAt(e));
                  }}
                >
                  {layoutDay(days.get(d) ?? []).map((b) => (
                    <div
                      key={b.event.id}
                      className="plan-block"
                      style={{
                        top: b.top * PX_PER_MIN,
                        height: EVENT_MIN * PX_PER_MIN - 2,
                        left: `${(b.col / b.cols) * 100}%`,
                        width: `calc(${100 / b.cols}% - 4px)`,
                      }}
                    >
                      <Chip e={b.event} onOpen={setOpenEventId} />
                    </div>
                  ))}
                </div>
              );
            })}
          </div>
        </div>
      )}

      {creating && (
        <EventDialog initialDay={creating.day} initialTime={creating.time} onClose={() => setCreating(null)} />
      )}
    </>
  );
}
