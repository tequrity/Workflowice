// Below the calendar: the selected day's events (marked done / not done) and the day's attachments.
import { save } from "@tauri-apps/plugin-dialog";
import { useEffect, useState } from "react";
import { api, type Attachment, type PlannerEvent } from "../api";
import { useLang, useT } from "../i18n";
import { formatDay, hhmm } from "../lib/dates";
import { fileSize } from "../lib/format";
import { useApp } from "../state/app";
import { EventDialog } from "./EventDialog";
import { EventTimer } from "./EventTimer";
import { Icon } from "./Icon";
import { Confirm } from "./ui";

const KIND_COLOR: Record<string, string> = { image: "#5b8def", file: "#d9534f", link: "#6b7280" };

export function statusBadge(status: string, t: ReturnType<typeof useT>) {
  if (status === "done") return <span className="badge ok">{t("ev.done")}</span>;
  if (status === "missed") return <span className="badge danger">{t("ev.missed")}</span>;
  if (status === "in_progress") return <span className="badge progress">{t("ev.inProgress")}</span>;
  return <span className="badge">{t("ev.planned")}</span>;
}

export function DayPanel() {
  const t = useT();
  const lang = useLang();
  const { day, rev, bump, fail, openEventId, setOpenEventId, setPage, setOpenNote } = useApp();
  const [events, setEvents] = useState<PlannerEvent[]>([]);
  const [atts, setAtts] = useState<Attachment[]>([]);
  const [creating, setCreating] = useState(false);
  const [deleting, setDeleting] = useState<Attachment | null>(null);

  useEffect(() => {
    api
      .events(day, day)
      .then(setEvents)
      .catch(() => setEvents([]));
  }, [day, rev.events]);
  useEffect(() => {
    api
      .attachmentsDay(day)
      .then(setAtts)
      .catch(() => setAtts([]));
  }, [day, rev.attachments, rev.messages]);

  const toggleDone = (e: PlannerEvent) =>
    api
      .setEventStatus(e.id, e.status === "done" ? "planned" : "done")
      .then(() => bump("events", "marks", "tasks"))
      .catch(fail);

  const saveAs = async (a: Attachment) => {
    const path = await save({ defaultPath: a.name });
    if (path) api.saveAttachmentAs(a.id, path).catch(fail);
  };

  return (
    <>
      <section className="stack" style={{ gap: 8 }}>
        <div className="row">
          <h3 className="grow">{t("ev.dayList")}</h3>
          <button
            className="icon-btn sm"
            aria-label={t("ev.addEvent")}
            title={t("ev.addEvent")}
            onClick={() => setCreating(true)}
          >
            <Icon name="plus" size={16} />
          </button>
        </div>
        {events.length === 0 && (
          <p className="muted small" style={{ margin: 0 }}>
            {t("ev.noEvents")}
          </p>
        )}
        {events.map((e) => (
          <div key={e.id} className="content-card row" style={{ padding: "8px 10px", alignItems: "flex-start" }}>
            <label className="check" title={t("ev.done")}>
              <input
                type="checkbox"
                checked={e.status === "done"}
                onChange={() => toggleDone(e)}
                aria-label={t("ev.done")}
              />
            </label>
            <button
              className="grow"
              style={{ border: 0, background: "none", textAlign: "start", cursor: "pointer", padding: 0, minWidth: 0 }}
              onClick={() => setOpenEventId(e.id)}
            >
              <div style={{ textDecoration: e.status === "done" ? "line-through" : undefined }}>{e.title}</div>
              <div className="row wrap small muted" style={{ gap: 6 }}>
                <span className="tabular">{hhmm(e.startAt)}</span>
                {e.kind === "countdown" && <span>· {t("ev.countdownKind")}</span>}
                {statusBadge(e.status, t)}
                <EventTimer e={e} />
                {e.comments.length > 0 && <span>· 💬 {e.comments.length}</span>}
              </div>
            </button>
            {e.status !== "done" && (
              <button
                className="icon-btn sm"
                title={e.status === "in_progress" ? t("ev.pauseWork") : t("ev.startWork")}
                aria-label={`${e.status === "in_progress" ? t("ev.pauseWork") : t("ev.startWork")}: ${e.title}`}
                onClick={() =>
                  api
                    .setEventStatus(e.id, e.status === "in_progress" ? "planned" : "in_progress")
                    .then(() => bump("events", "marks", "tasks"))
                    .catch(fail)
                }
              >
                <Icon name={e.status === "in_progress" ? "pause" : "play"} size={15} />
              </button>
            )}
            {e.noteId && (
              <button
                className="icon-btn sm"
                title={t("ev.openNote")}
                aria-label={t("ev.openNote")}
                onClick={() => {
                  setPage("notes");
                  setOpenNote(e.noteId!);
                }}
              >
                <Icon name="notes" size={15} />
              </button>
            )}
          </div>
        ))}
      </section>

      <section className="stack" style={{ gap: 8 }}>
        <h3>
          {t("att.title")}{" "}
          <span className="muted small">· {formatDay(day, lang, { day: "numeric", month: "long" })}</span>
        </h3>
        {atts.length === 0 && (
          <p className="muted small" style={{ margin: 0 }}>
            {t("att.none")}
          </p>
        )}
        {atts.map((a) => (
          <div key={a.id} className="content-card row" style={{ padding: "8px 10px" }}>
            <span
              className="avatar"
              style={{
                width: 30,
                height: 30,
                borderRadius: 8,
                background: KIND_COLOR[a.kind] ?? "#6b7280",
                fontSize: "0.65em",
              }}
            >
              {a.kind === "link" ? "URL" : (a.name.split(".").pop() ?? "").slice(0, 4).toUpperCase() || "FILE"}
            </span>
            <button
              className="grow"
              style={{ border: 0, background: "none", textAlign: "start", cursor: "pointer", padding: 0, minWidth: 0 }}
              onClick={() => api.openAttachment(a.id).catch(fail)}
              title={t("common.open")}
            >
              <div style={{ overflowWrap: "anywhere" }}>
                <b>{a.name}</b>
              </div>
              <div className="muted small" style={{ overflowWrap: "anywhere" }}>
                {a.kind === "link" ? a.url : fileSize(a.size, lang)}
              </div>
            </button>
            {a.kind !== "link" && (
              <button
                className="icon-btn sm"
                aria-label={t("common.saveAs")}
                title={t("common.saveAs")}
                onClick={() => saveAs(a)}
              >
                <Icon name="download" size={15} />
              </button>
            )}
            <button className="icon-btn sm" aria-label={t("common.delete")} onClick={() => setDeleting(a)}>
              <Icon name="trash" size={15} />
            </button>
          </div>
        ))}
      </section>

      {creating && <EventDialog initialDay={day} onClose={() => setCreating(false)} />}
      {openEventId !== null && (
        <EventDialog eventId={openEventId} initialDay={day} onClose={() => setOpenEventId(null)} />
      )}
      {deleting && (
        <Confirm
          danger
          text={t("att.deleteConfirm")}
          onNo={() => setDeleting(null)}
          onYes={() =>
            api
              .deleteAttachment(deleting.id)
              .then(() => {
                setDeleting(null);
                bump("attachments", "messages");
              })
              .catch(fail)
          }
        />
      )}
    </>
  );
}
