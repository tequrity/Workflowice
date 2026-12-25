// Planner event: title, date and time, multiple reminders (weeks/days/hours/minutes), "done" /
// "not done" state and comments in any state.
import { useEffect, useState } from "react";
import { api, type EventStatus, type PlannerEvent, type Repeat, type SeriesScope } from "../api";
import { useT } from "../i18n";
import { atTime, dayKey, defaultEventStart, hhmm } from "../lib/dates";
import { splitOffset, UNIT_MIN, type OffsetUnit } from "../lib/format";
import { useApp } from "../state/app";
import { EventTimer } from "./EventTimer";
import { Icon } from "./Icon";
import { Confirm, DateInput, Field, hasInvalidField, Modal, NumberInput, Segmented, TimeInput } from "./ui";

export const DEFAULT_OFFSETS = [15, 0];

export function ReminderEditor({ offsets, onChange }: { offsets: number[]; onChange: (v: number[]) => void }) {
  const t = useT();
  const [n, setN] = useState(15);
  const [unit, setUnit] = useState<OffsetUnit>("min");
  const label = (o: number) => {
    if (o === 0) return t("ev.atStart");
    const s = splitOffset(o);
    return t("ev.before", { n: s.n, unit: t(`ev.unit.${s.unit}`) });
  };
  const sorted = [...offsets].sort((a, b) => b - a);
  return (
    <div className="stack" style={{ gap: 8 }}>
      <div className="row wrap">
        {sorted.map((o) => (
          <span key={o} className="badge chip">
            <Icon name="bell" size={13} />
            {label(o)}
            <button
              type="button"
              className="chip-x"
              aria-label={t("common.delete")}
              onClick={() => onChange(offsets.filter((x) => x !== o))}
            >
              <Icon name="x" size={12} />
            </button>
          </span>
        ))}
      </div>
      <div className="row wrap">
        <NumberInput value={n} onChange={setN} min={0} max={999} width={90} label={t("ev.reminders")} />
        <select
          className="select"
          value={unit}
          style={{ width: 120 }}
          onChange={(e) => setUnit(e.target.value as OffsetUnit)}
        >
          {(["min", "hour", "day", "week"] as OffsetUnit[]).map((u) => (
            <option key={u} value={u}>
              {t(`ev.unit.${u}`)}
            </option>
          ))}
        </select>
        <button
          type="button"
          className="btn sm"
          onClick={() => {
            const v = Math.min(8 * 10080, n * UNIT_MIN[unit]);
            if (!offsets.includes(v)) onChange([...offsets, v]);
          }}
        >
          <Icon name="plus" size={15} />
          {t("ev.addReminder")}
        </button>
      </div>
    </div>
  );
}

const REPEATS: Repeat[] = ["daily", "weekdays", "weekly", "monthly"];

/** Prompt for a recurring event: change (delete) only this one, or this one and the following ones. */
export function ScopeDialog({
  deleting,
  onPick,
  onClose,
}: {
  deleting?: boolean;
  onPick: (s: SeriesScope) => void;
  onClose: () => void;
}) {
  const t = useT();
  return (
    <Modal
      title={deleting ? t("ev.scopeDeleteTitle") : t("ev.scopeTitle")}
      onClose={onClose}
      footer={
        <>
          <button className="btn" onClick={onClose}>
            {t("common.cancel")}
          </button>
          <span className="grow" />
          <button className={`btn${deleting ? " danger" : ""}`} onClick={() => onPick("one")}>
            {t("ev.scopeOne")}
          </button>
          <button className={`btn${deleting ? " danger" : " primary"}`} onClick={() => onPick("following")}>
            {t("ev.scopeFollowing")}
          </button>
        </>
      }
    >
      <p style={{ margin: 0 }}>{t(deleting ? "ev.scopeDeleteHint" : "ev.scopeHint")}</p>
    </Modal>
  );
}

type Props = {
  eventId?: number;
  initialTitle?: string;
  initialDay: string;
  initialTime?: string;
  noteDay?: string;
  noteId?: string;
  onClose: () => void;
  onSaved?: (e: PlannerEvent) => void;
};

export function EventDialog({
  eventId,
  initialTitle = "",
  initialDay,
  initialTime,
  noteDay,
  noteId,
  onClose,
  onSaved,
}: Props) {
  const t = useT();
  const { bump, fail } = useApp();
  const [ev, setEv] = useState<PlannerEvent | null>(null);
  const [title, setTitle] = useState(initialTitle);
  const [start] = useState(() =>
    initialTime ? { date: initialDay, time: initialTime } : defaultEventStart(initialDay, new Date()),
  );
  const [date, setDate] = useState(start.date);
  const [time, setTime] = useState(start.time);
  const [offsets, setOffsets] = useState<number[]>(DEFAULT_OFFSETS);
  const [repeat, setRepeat] = useState<Repeat | "">("");
  const [until, setUntil] = useState("");
  const [asking, setAsking] = useState<"save" | "delete" | null>(null);
  const [comment, setComment] = useState("");
  const [editing, setEditing] = useState<{ id: number; body: string } | null>(null);
  const [confirmDelete, setConfirmDelete] = useState(false);
  // An empty title is reported as text under the field, only after an attempt to save: the native `required` tooltip is
  // not visible in WebKitGTK, so saving would silently do nothing.
  const [titleTried, setTitleTried] = useState(false);
  const titleError = titleTried && !title.trim() ? t("ev.titleRequired") : null;
  // "Until" date earlier than the event: explained in text, not just a red border (the field accepts the date, we validate here).
  const untilError = repeat && until && until < date ? t("ev.untilBeforeStart") : null;
  // An existing event is still loading: saving now would create a copy, and the loaded data would then overwrite what was typed.
  const loading = !!eventId && !ev;

  useEffect(() => {
    if (!eventId) return;
    api
      .event(eventId)
      .then((e) => {
        setEv(e);
        setTitle(e.title);
        setDate(dayKey(new Date(e.startAt)));
        setTime(hhmm(e.startAt));
        setOffsets(
          e.reminders
            .filter((r) => r.offsetMin >= 0)
            .map((r) => r.offsetMin)
            .filter((v, i, a) => a.indexOf(v) === i),
        );
        setRepeat(e.repeat ?? "");
        setUntil(e.repeatUntil ?? "");
      })
      .catch(fail);
  }, [eventId, fail]);

  const changed = (e: PlannerEvent) => {
    setEv(e);
    bump("events", "marks", "messages");
    onSaved?.(e);
  };

  const persist = async (scope: SeriesScope) => {
    setAsking(null);
    try {
      const startAt = atTime(date, time);
      const r = ev
        ? await api.updateEvent(ev.id, title, startAt, offsets, { scope, repeat: repeat || null, until: until || null })
        : await api.createEvent(title, startAt, offsets, noteDay, repeat || null, until || null, noteId);
      changed(r);
      onClose();
    } catch (err) {
      fail(err);
    }
  };
  const save = (e: React.FormEvent<HTMLFormElement>) => {
    e.preventDefault();
    if (loading) return;
    if (!title.trim()) {
      setTitleTried(true);
      e.currentTarget.querySelector<HTMLInputElement>("input")?.focus();
      return;
    }
    if (untilError || hasInvalidField(e.currentTarget)) return;
    if (!ev?.seriesId) return void persist("one");
    // The recurrence itself changed: that affects the following events; otherwise we ask.
    if ((repeat || null) !== ev.repeat || (until || null) !== ev.repeatUntil) return void persist("following");
    setAsking("save");
  };
  const remove = (scope: SeriesScope) => {
    if (!ev) return;
    setAsking(null);
    api
      .deleteEvent(ev.id, scope)
      .then(() => {
        bump("events", "marks", "messages");
        onClose();
      })
      .catch(fail);
  };

  const act = (p: Promise<PlannerEvent>) => p.then(changed).catch(fail);

  return (
    <Modal title={ev ? t("ev.edit") : t("ev.new")} onClose={onClose} wide={!!ev}>
      <form id="event-form" className="stack" onSubmit={save} noValidate>
        <Field label={t("ev.title")} error={titleError}>
          <input
            className="input"
            value={title}
            onChange={(e) => setTitle(e.target.value)}
            required
            maxLength={500}
            autoFocus={!ev}
            readOnly={loading}
            aria-invalid={titleError ? true : undefined}
          />
        </Field>
        <div className="row wrap">
          <Field label={t("ev.date")}>
            <DateInput value={date} onChange={setDate} label={t("ev.date")} />
          </Field>
          <Field label={t("ev.time")}>
            <TimeInput value={time} onChange={setTime} label={t("ev.time")} />
          </Field>
        </div>
        <Field label={t("ev.reminders")}>
          <ReminderEditor offsets={offsets} onChange={setOffsets} />
        </Field>
        {ev?.kind !== "countdown" && (
          <div className="row wrap" style={{ alignItems: "flex-start" }}>
            <Field label={t("ev.repeat")}>
              <select className="select" value={repeat} onChange={(e) => setRepeat(e.target.value as Repeat | "")}>
                <option value="">{t("ev.repeat.none")}</option>
                {REPEATS.map((r) => (
                  <option key={r} value={r}>
                    {t(`ev.repeat.${r}`)}
                  </option>
                ))}
              </select>
            </Field>
            {repeat && (
              <Field
                label={t("ev.repeatUntil")}
                hint={untilError ? undefined : t("ev.repeatUntilHint")}
                error={untilError}
              >
                <DateInput optional value={until} onChange={setUntil} label={t("ev.repeatUntil")} />
              </Field>
            )}
          </div>
        )}
      </form>

      {ev && (
        <>
          <Field label={t("ev.status")}>
            <Segmented<EventStatus>
              value={ev.status}
              label={t("ev.status")}
              onChange={(s) => s !== ev.status && act(api.setEventStatus(ev.id, s))}
              options={[
                { value: "planned", label: t("ev.planned") },
                { value: "in_progress", label: t("ev.inProgress") },
                { value: "done", label: t("ev.done") },
                { value: "missed", label: t("ev.missed") },
              ]}
            />
            <EventTimer e={ev} />
          </Field>
          <section className="stack" style={{ gap: 8 }}>
            <h3>{t("ev.comments")}</h3>
            {ev.comments.length === 0 && (
              <p className="muted small" style={{ margin: 0 }}>
                {t("ev.noComments")}
              </p>
            )}
            {ev.comments.map((c) => (
              <div key={c.id} className="content-card" style={{ padding: "10px 12px" }}>
                {editing?.id === c.id ? (
                  <form
                    className="stack"
                    style={{ gap: 8 }}
                    onSubmit={(e) => {
                      e.preventDefault();
                      act(api.editComment(c.id, editing.body)).then(() => setEditing(null));
                    }}
                  >
                    <textarea
                      className="textarea"
                      value={editing.body}
                      onChange={(e) => setEditing({ id: c.id, body: e.target.value })}
                      autoFocus
                    />
                    <div className="row" style={{ justifyContent: "flex-end" }}>
                      <button type="button" className="btn sm" onClick={() => setEditing(null)}>
                        {t("common.cancel")}
                      </button>
                      <button className="btn sm primary">{t("common.save")}</button>
                    </div>
                  </form>
                ) : (
                  <div className="row" style={{ alignItems: "flex-start" }}>
                    <div className="grow" style={{ whiteSpace: "pre-wrap" }}>
                      {c.body}
                      <div className="muted small">
                        {new Date(c.createdAt).toLocaleString()}
                        {c.updatedAt !== c.createdAt ? ` · ${t("ev.edited")}` : ""}
                      </div>
                    </div>
                    <button
                      className="icon-btn sm"
                      aria-label={t("common.edit")}
                      onClick={() => setEditing({ id: c.id, body: c.body })}
                    >
                      <Icon name="edit" size={15} />
                    </button>
                    <button
                      className="icon-btn sm"
                      aria-label={t("common.delete")}
                      onClick={() => act(api.deleteComment(c.id))}
                    >
                      <Icon name="trash" size={15} />
                    </button>
                  </div>
                )}
              </div>
            ))}
            <form
              className="row"
              onSubmit={(e) => {
                e.preventDefault();
                if (comment.trim()) act(api.addComment(ev.id, comment)).then(() => setComment(""));
              }}
            >
              <input
                className="input grow"
                value={comment}
                onChange={(e) => setComment(e.target.value)}
                placeholder={t("ev.commentPh")}
              />
              <button className="btn" disabled={!comment.trim()}>
                {t("common.add")}
              </button>
            </form>
          </section>
        </>
      )}
      {asking && (
        <ScopeDialog
          deleting={asking === "delete"}
          onClose={() => setAsking(null)}
          onPick={(s) => (asking === "delete" ? remove(s) : void persist(s))}
        />
      )}
      {confirmDelete && ev && (
        <Confirm
          danger
          text={t("ev.deleteConfirm")}
          onNo={() => setConfirmDelete(false)}
          onYes={() =>
            api
              .deleteEvent(ev.id)
              .then(() => {
                bump("events", "marks", "messages");
                onClose();
              })
              .catch(fail)
          }
        />
      )}
      {/* Actions at the bottom of the dialog, below state and comments (those are saved immediately, separately from the form) */}
      <div className="modal-foot">
        {ev && (
          <button
            type="button"
            className="btn danger"
            onClick={() => (ev.seriesId ? setAsking("delete") : setConfirmDelete(true))}
          >
            <Icon name="trash" size={16} />
            {t("common.delete")}
          </button>
        )}
        <span className="grow" />
        <button type="button" className="btn" onClick={onClose}>
          {t("common.cancel")}
        </button>
        <button className="btn primary" form="event-form" disabled={loading}>
          {ev ? t("common.save") : t("ev.create")}
        </button>
      </div>
    </Modal>
  );
}
