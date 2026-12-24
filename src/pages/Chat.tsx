// Day chat: entries go into the report; task timers; countdown and scheduling from the button next to the input field.
// Left processes panel: the selected process receives messages as steps.
import { Fragment, type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { recall, remember } from "../lib/snapshot";
import { api, fileUrl, type Attachment, type Message, type PlannerEvent, type Step, type Task } from "../api";
import { EmojiPicker } from "../components/EmojiPicker";
import { EventDialog } from "../components/EventDialog";
import { MarkDialog } from "../components/MarkDialog";
import { Icon, type IconName } from "../components/Icon";
import { Avatar, Confirm, Field, Modal, NumberInput, usePopover } from "../components/ui";
import { useLang, useT, type Key } from "../i18n";
import { TopBar } from "../layout/Shell";
import { formatDay, hhmm, today } from "../lib/dates";
import { clock, fileSize, taskTotalMs } from "../lib/format";
import { shrinkImage } from "../lib/images";
import {
  clampWidth,
  needsTimerStart,
  timersOpen,
  orderFeed,
  processTitle,
  SIDEBAR_DEFAULT,
  sidebarOrder,
  splitSidebar,
  stepRef,
  orphanTasks,
  stepChildren,
  hasChildren,
  stepPath,
  pickSelection,
  selectionUp,
  clickSelects,
  subtopicRows,
} from "../lib/chatFeed";
import { useArrivals } from "../lib/inkArrival";
import { attToUrl, renderText } from "../lib/markdown";
import { pastedTable } from "../lib/pasteTable";
import { applyFormat, formatForKey, type Format } from "../lib/textFormat";
import { isAndroid, useNarrow } from "../lib/platform";
import { useApp } from "../state/app";
import { Roll } from "../components/Roll";

/** Button tooltip with keys, without repeating them if the label already contains them (rows like "Bold (Ctrl+B)" shared with Report). */
export function withKeys(label: string, keys?: string): string {
  return keys && !label.includes(keys) ? `${label} (${keys})` : label;
}

export const MAX_LINES = 10;

/** Enter sends; Ctrl/Shift+Enter inserts a new line. */
/** Keys in the field for editing an entry or step work like the input field: Enter saves, Shift+Enter inserts a
 *  new line, Esc cancels without closing anything underneath. Afterwards the caret returns to the chat input field. */
export function editKeys(e: React.KeyboardEvent<HTMLTextAreaElement>, cancel: () => void) {
  const back = () =>
    requestAnimationFrame(() => document.querySelector<HTMLTextAreaElement>(".composer-text")?.focus());
  if (e.key === "Escape") {
    e.preventDefault();
    e.stopPropagation();
    cancel();
    back();
    return;
  }
  if (keyAction(e) === "send") {
    e.preventDefault();
    e.currentTarget.form?.requestSubmit();
    back();
  }
}

export function keyAction(e: {
  key: string;
  ctrlKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
  isComposing?: boolean;
}): "send" | "newline" | null {
  if (e.key !== "Enter" || e.isComposing) return null;
  return e.ctrlKey || e.shiftKey || e.metaKey ? "newline" : "send";
}

const FORMAT_BUTTONS: { f: Format; icon: IconName; label: Key; keys?: string }[] = [
  { f: "bold", icon: "bold", label: "rep.tb.bold", keys: "Ctrl+B" },
  { f: "italic", icon: "italic", label: "rep.tb.italic", keys: "Ctrl+I" },
  { f: "underline", icon: "underline", label: "rep.tb.underline", keys: "Ctrl+U" },
  { f: "strike", icon: "strike", label: "rep.tb.strike", keys: "Ctrl+Shift+X" },
  { f: "code", icon: "code", label: "rep.tb.code", keys: "Ctrl+E" },
  { f: "bullet", icon: "list", label: "rep.tb.bullet" },
  { f: "ordered", icon: "olist", label: "rep.tb.ordered" },
  { f: "quote", icon: "quote", label: "rep.tb.quote" },
];

function insertAtCursor(el: HTMLTextAreaElement, text: string, setValue: (v: string) => void) {
  const { selectionStart: s, selectionEnd: e, value } = el;
  const next = value.slice(0, s) + text + value.slice(e);
  setValue(next);
  requestAnimationFrame(() => {
    el.selectionStart = el.selectionEnd = s + text.length;
    el.focus();
  });
}

function useNow(active: boolean): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!active) return;
    const id = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(id);
  }, [active]);
  return now;
}

/** On-screen keyboard is open: Android (MainActivity) sets the `kb-open` class on <html>. */
function useKeyboardOpen(): boolean {
  const html = document.documentElement;
  const [open, setOpen] = useState(() => html.classList.contains("kb-open"));
  useEffect(() => {
    const obs = new MutationObserver(() => setOpen(html.classList.contains("kb-open")));
    obs.observe(html, { attributes: true, attributeFilter: ["class"] });
    return () => obs.disconnect();
  }, [html]);
  return open;
}

/** Timers strip above the feed. Collapsed, it is one line: the selected or first timer and "N more". The user's choice
 *  is stored in this device's settings; selecting an entry doesn't change it. Clicking a timer selects its process,
 *  like clicking an entry in the feed; the timer's buttons only perform their action. */
export function ActiveTasks({
  tasks,
  onChange,
  selected = null,
  canPick,
  onPick,
}: {
  tasks: Task[];
  onChange: () => void;
  selected?: number | null;
  canPick?: (messageId: number) => boolean;
  onPick?: (messageId: number) => void;
}) {
  const t = useT();
  const { fail, settings, setSetting } = useApp();
  const narrow = useNarrow();
  const typing = useKeyboardOpen() && narrow;
  const now = useNow(tasks.some((x) => x.state === "running"));
  if (!tasks.length) return null;
  const open = timersOpen(settings.chatTimersOpen, narrow, typing);
  const toggle = () => void setSetting("chatTimersOpen", !open).catch(fail);
  const act = (id: number, a: "pause" | "resume" | "finish") => api.taskAction(id, a).then(onChange).catch(fail);
  const toggleLabel = open ? t("tasks.hideAll") : t("tasks.showAll");
  const first =
    tasks.find((x) => x.messageId !== null && x.messageId === selected) ??
    tasks.find((x) => x.state === "running") ??
    tasks[0];
  const chip = (x: Task) => {
    const id = x.messageId;
    const pickable = id !== null && !!onPick && (canPick?.(id) ?? true);
    const isSel = id !== null && id === selected;
    const choose = () => {
      if (pickable) onPick!(id!);
    };
    // Timer buttons inside: clicking them doesn't select the process.
    const stop = (e: React.SyntheticEvent) => e.stopPropagation();
    return (
      <div
        key={x.id}
        className={`content-card row active-task${isSel ? " selected" : ""}${pickable ? " pickable" : ""}`}
        style={{ paddingBlock: 6, paddingInline: "12px 8px", gap: 6, maxWidth: 360 }}
        role={pickable ? "button" : undefined}
        tabIndex={pickable ? 0 : undefined}
        aria-pressed={pickable ? isSel : undefined}
        title={pickable ? (isSel ? t("chat.unpickTopic") : t("tasks.pick")) : undefined}
        onClick={choose}
        onKeyDown={(e) => {
          if (pickable && e.target === e.currentTarget && (e.key === "Enter" || e.key === " ")) {
            e.preventDefault();
            choose();
          }
        }}
      >
        <span
          className={`badge ${x.state === "running" ? "ok" : "warn"}`}
          title={x.state === "running" ? t("tasks.running") : t("tasks.paused")}
        >
          <span className="tabular">
            <Roll text={clock(taskTotalMs(x, now))} />
          </span>
        </span>
        {/* The name has its own direction (dir="auto"): a Ukrainian name in an Arabic UI is truncated at the end, not the start. */}
        <span className="grow active-task-title" dir="auto" title={x.title}>
          {x.title}
        </span>
        <span className="row" style={{ gap: 6, flex: "none" }} onClick={stop} onKeyDown={stop}>
          {x.state === "running" ? (
            <button
              className="icon-btn sm"
              onClick={() => act(x.id, "pause")}
              aria-label={t("tasks.pause")}
              title={t("tasks.pause")}
            >
              <Icon name="pause" size={15} />
            </button>
          ) : (
            <button
              className="icon-btn sm"
              onClick={() => act(x.id, "resume")}
              aria-label={t("tasks.resume")}
              title={t("tasks.resume")}
            >
              <Icon name="play" size={15} />
            </button>
          )}
          <button
            className="icon-btn sm"
            onClick={() => act(x.id, "finish")}
            aria-label={t("tasks.finish")}
            title={t("tasks.finish")}
          >
            <Icon name="check" size={15} />
          </button>
        </span>
      </div>
    );
  };
  return (
    <section className={`active-tasks${open ? " open" : ""}`} aria-label={t("tasks.active")}>
      {open ? (
        <div className="active-tasks-list row wrap">{tasks.map(chip)}</div>
      ) : (
        <div className="active-tasks-list row">
          {chip(first)}
          {tasks.length > 1 && !typing && (
            <button className="btn sm active-tasks-more" onClick={toggle}>
              {t("tasks.more", { n: tasks.length - 1 })}
            </button>
          )}
        </div>
      )}
      {/* While typing on a phone the strip collapses by itself, without buttons; the saved choice is not changed. */}
      {tasks.length > 1 && !typing && (
        <button
          className="icon-btn sm active-tasks-toggle"
          aria-expanded={open}
          aria-label={toggleLabel}
          title={toggleLabel}
          onClick={toggle}
        >
          <Icon name={open ? "chevronUp" : "chevronDown"} size={16} />
        </button>
      )}
    </section>
  );
}

function AttachmentView({ a }: { a: Attachment }) {
  const { fail } = useApp();
  const lang = useLang();
  if (a.kind === "image") {
    return (
      <button
        style={{ border: 0, padding: 0, background: "none", cursor: "zoom-in", display: "block" }}
        onClick={() => api.openAttachment(a.id).catch(fail)}
      >
        <img
          src={fileUrl(a.id)}
          alt={a.name}
          style={{ maxWidth: "min(360px, 100%)", maxHeight: 260, borderRadius: 10, display: "block" }}
        />
      </button>
    );
  }
  return (
    <button
      className="row"
      style={{
        border: "1px solid var(--line)",
        borderRadius: 10,
        padding: "6px 10px",
        background: "transparent",
        cursor: "pointer",
        gap: 8,
      }}
      onClick={() => api.openAttachment(a.id).catch(fail)}
    >
      <Icon name={a.kind === "link" ? "link" : "file"} />
      <span style={{ textAlign: "start" }}>
        <b>{a.name}</b>
        <br />
        <small className="muted">{a.kind === "link" ? a.url : fileSize(a.size, lang)}</small>
      </span>
    </button>
  );
}

function EventNote({ m, onOpen }: { m: Message; onOpen: (id: number) => void }) {
  const t = useT();
  const lang = useLang();
  const { rev } = useApp();
  const [ev, setEv] = useState<PlannerEvent | null>(null);
  useEffect(() => {
    if (m.eventId)
      api
        .event(m.eventId)
        .then(setEv)
        .catch(() => setEv(null));
  }, [m.eventId, rev.events]);
  if (!ev) return null;
  const when = `${formatDay(ev.day, lang, { day: "numeric", month: "long" })}, ${hhmm(ev.startAt)}`;
  return (
    <button
      className="inset row"
      onClick={() => onOpen(ev.id)}
      style={{
        alignSelf: "center",
        border: 0,
        cursor: "pointer",
        padding: "6px 14px",
        borderRadius: 20,
        gap: 8,
        fontSize: "0.88em",
        color: "var(--muted)",
      }}
    >
      <Icon name={ev.kind === "countdown" ? "clock" : "calendar"} size={15} />
      <b style={{ color: "var(--accent)" }}>
        {ev.kind === "countdown" ? t("chat.countdownNote") : t("chat.eventNote")}
      </b>
      <span>
        <bdi>{ev.title}</bdi> · <bdi>{when}</bdi>
      </span>
      {ev.status === "done" && <span className="badge ok">{t("ev.done")}</span>}
      {ev.status === "missed" && <span className="badge danger">{t("ev.missed")}</span>}
      {ev.status === "in_progress" && <span className="badge progress">{t("ev.inProgress")}</span>}
    </button>
  );
}

/**
 * Topic items as a tree: clicking an item selects it, so the next messages become its details and the item itself
 * becomes a sub-item in the report; clicking again deselects it.
 */
function StepTree({
  steps,
  parent,
  depth,
  sel,
  onPick,
  onChanged,
}: {
  steps: Step[];
  parent: number | null;
  depth: number;
  sel: number | null;
  onPick: (id: number) => void;
  onChanged: () => void;
}) {
  const t = useT();
  const kids = stepChildren(steps, parent);
  if (kids.length === 0) return null;
  return (
    <ol className={`steps-thread${depth > 0 ? " steps-nested" : ""}`} aria-label={t("chat.stepsN", { n: kids.length })}>
      {kids.map((s) => (
        <StepItem
          key={s.id}
          s={s}
          sub={hasChildren(steps, s.id)}
          selected={s.id === sel}
          onPick={onPick}
          onChanged={onChanged}
        >
          <StepTree steps={steps} parent={s.id} depth={depth + 1} sel={sel} onPick={onPick} onChanged={onChanged} />
        </StepItem>
      ))}
    </ol>
  );
}

function StepItem({
  s,
  sub,
  selected,
  onPick,
  onChanged,
  children,
}: {
  s: Step;
  sub: boolean;
  selected: boolean;
  onPick: (id: number) => void;
  onChanged: () => void;
  children?: ReactNode;
}) {
  const t = useT();
  const { fail } = useApp();
  const [editing, setEditing] = useState<string | null>(null);
  const [confirm, setConfirm] = useState<number | null>(null);
  const save = (e: React.FormEvent) => {
    e.preventDefault();
    const [title, ...rest] = (editing ?? "").trim().split("\n");
    if (!title?.trim()) return;
    api
      .updateStep(s.id, title, rest.join("\n"))
      .then(() => {
        setEditing(null);
        onChanged();
      })
      .catch(fail);
  };
  return (
    <li className={`step-msg${selected ? " step-selected" : ""}${sub ? " step-sub" : ""}`} data-step={s.id}>
      <div
        className="content-card step-bubble"
        role="button"
        tabIndex={0}
        aria-pressed={selected}
        title={selected ? t("chat.unpickStep") : t("chat.pickStep")}
        onClick={(e) => {
          if (editing === null && clickSelects(e.target, window.getSelection()?.toString() ?? "")) onPick(s.id);
        }}
        onKeyDown={(e) => {
          if (editing === null && e.target === e.currentTarget && (e.key === "Enter" || e.key === " ")) {
            e.preventDefault();
            onPick(s.id);
          }
        }}
      >
        {sub && (
          <span className="step-sub-mark" title={t("chat.subtopic")} aria-label={t("chat.subtopic")}>
            <Icon name="steps" size={12} />
          </span>
        )}
        {editing !== null ? (
          <form className="stack" style={{ gap: 8, minWidth: 260 }} onSubmit={save}>
            <textarea
              className="textarea"
              value={editing}
              onChange={(e) => setEditing(e.target.value)}
              autoFocus
              onKeyDown={(e) => editKeys(e, () => setEditing(null))}
            />
            <div className="row" style={{ justifyContent: "flex-end" }}>
              <button type="button" className="btn sm" onClick={() => setEditing(null)}>
                {t("common.cancel")}
              </button>
              <button className="btn sm primary">{t("common.save")}</button>
            </div>
          </form>
        ) : (
          <div
            className="md msg-md"
            dangerouslySetInnerHTML={{
              __html: renderText(attToUrl(s.body ? `${s.title}\n\n${s.body}` : s.title, fileUrl)),
            }}
          />
        )}
      </div>
      <div className="row small muted" style={{ gap: 4, justifyContent: "flex-end" }}>
        <button
          className="icon-btn sm"
          title={t("chat.editStep")}
          aria-label={t("chat.editStep")}
          onClick={() => setEditing(s.body ? `${s.title}\n${s.body}` : s.title)}
        >
          <Icon name="edit" size={13} />
        </button>
        <button
          className="icon-btn sm"
          title={t("chat.deleteStep")}
          aria-label={t("chat.deleteStep")}
          onClick={() => api.stepDescendants(s.id).then(setConfirm).catch(fail)}
        >
          <Icon name="trash" size={13} />
        </button>
        <time className="tabular" dateTime={new Date(s.createdAt).toISOString()}>
          {hhmm(s.createdAt)}
        </time>
      </div>
      {children}
      {confirm !== null && (
        <Confirm
          danger
          text={confirm > 0 ? t("chat.deleteBranchConfirm", { n: confirm }) : t("chat.deleteStepConfirm")}
          onNo={() => setConfirm(null)}
          onYes={() =>
            api
              .deleteStep(s.id)
              .then(() => {
                setConfirm(null);
                onChanged();
              })
              .catch(fail)
          }
        />
      )}
    </li>
  );
}

export function MessageItem({
  m,
  selected,
  selStep,
  onSelect,
  onPick,
  onChanged,
  ink,
}: {
  m: Message;
  selected: boolean;
  selStep: number | null;
  onSelect: (id: number | null) => void;
  ink?: boolean;
  onPick: (topic: number, step: number | null) => void;
  onChanged: () => void;
}) {
  const t = useT();
  const { fail, setOpenEventId, toast, bump, me, settings } = useApp();
  const [editing, setEditing] = useState<string | null>(null);
  const [confirm, setConfirm] = useState(false);
  const [marking, setMarking] = useState(false);
  const now = useNow(m.task?.state === "running");
  if (m.kind === "event") return <EventNote m={m} onOpen={setOpenEventId} />;
  const task = m.task;
  // Each feed entry has the author's avatar next to the bubble. Profile entries always belong to its owner (from
  // desktop, phone or ▶ in the planner); sub-items under an entry have no avatar.
  return (
    <div className="msg-row" data-msg={m.id}>
      <div className={`msg-wrap${selected && selStep === null ? " msg-selected" : ""}${selected ? " msg-topic" : ""}`}>
        <div
          className={`content-card msg-card${m.cancelled ? " cancelled" : ""}`}
          title={selected && selStep === null ? t("chat.unpickTopic") : t("chat.pickTopic")}
          onClick={(e) => {
            if (editing === null && clickSelects(e.target, window.getSelection()?.toString() ?? "")) onPick(m.id, null);
          }}
        >
          {editing !== null ? (
            <form
              className="stack"
              style={{ gap: 8, minWidth: 280 }}
              onSubmit={(e) => {
                e.preventDefault();
                api
                  .editMessage(m.id, editing)
                  .then(() => {
                    setEditing(null);
                    onChanged();
                  })
                  .catch(fail);
              }}
            >
              <textarea
                className="textarea"
                value={editing}
                onChange={(e) => setEditing(e.target.value)}
                autoFocus
                onKeyDown={(e) => editKeys(e, () => setEditing(null))}
              />
              <div className="row" style={{ justifyContent: "flex-end" }}>
                <button type="button" className="btn sm" onClick={() => setEditing(null)}>
                  {t("common.cancel")}
                </button>
                <button className="btn sm primary">{t("common.save")}</button>
              </div>
            </form>
          ) : (
            <>
              {/* A freshly arrived entry (Grimoire) gets an "ink" wrapper: the text appears from left to right. */}
              {m.body &&
                (ink ? (
                  <div className="ink-wrap">
                    <div
                      className="md msg-md ink-in"
                      dangerouslySetInnerHTML={{ __html: renderText(attToUrl(m.body, fileUrl)) }}
                    />
                  </div>
                ) : (
                  <div
                    className="md msg-md"
                    dangerouslySetInnerHTML={{ __html: renderText(attToUrl(m.body, fileUrl)) }}
                  />
                ))}
              {m.attachments.length > 0 && (
                <div className="stack" style={{ gap: 6, marginTop: m.body ? 8 : 0 }}>
                  {m.attachments.map((a) => (
                    <AttachmentView key={a.id} a={a} />
                  ))}
                </div>
              )}
            </>
          )}
        </div>
        <div className="msg-meta row small muted">
          {m.mark && (
            <button
              className="mark-chip"
              title={t("mark.edit")}
              aria-label={t("mark.edit")}
              onClick={() => setMarking(true)}
            >
              {m.mark}
            </button>
          )}
          {/* Entry started from the planner: the icon opens the event itself. */}
          {task?.eventId != null && (
            <button
              className="icon-btn sm"
              title={t("chat.fromEvent")}
              aria-label={t("chat.fromEvent")}
              onClick={() => setOpenEventId(task.eventId!)}
            >
              <Icon name="calendar" size={14} />
            </button>
          )}
          {task && (
            <span className={`badge ${task.state === "running" ? "ok" : task.state === "paused" ? "warn" : ""}`}>
              <Icon name="clock" size={12} />
              <span className="tabular">
                <Roll text={clock(taskTotalMs(task, now))} />
              </span>{" "}
              · {t(m.cancelled ? "tasks.cancelled" : `tasks.${task.state}`)}
            </span>
          )}
          {!task && m.cancelled && <span className="badge">{t("tasks.cancelled")}</span>}
          <span className="msg-actions">
            {(!task || task.state !== "running") && (
              <button
                className="icon-btn sm"
                title={t("chat.startTimer")}
                aria-label={t("chat.startTimer")}
                onClick={() => api.startTask(m.id).then(onChanged).catch(fail)}
              >
                <Icon name="play" size={14} />
              </button>
            )}
            {task?.state === "running" && (
              <button
                className="icon-btn sm"
                title={t("tasks.pause")}
                aria-label={t("tasks.pause")}
                onClick={() => api.taskAction(task.id, "pause").then(onChanged).catch(fail)}
              >
                <Icon name="pause" size={14} />
              </button>
            )}
            {task && task.state !== "done" && (
              <button
                className="icon-btn sm"
                title={t("tasks.finish")}
                aria-label={t("tasks.finish")}
                onClick={() => api.taskAction(task.id, "finish").then(onChanged).catch(fail)}
              >
                <Icon name="check" size={14} />
              </button>
            )}
            <button
              className="icon-btn sm"
              title={t("chat.editMsg")}
              aria-label={t("chat.editMsg")}
              onClick={() => setEditing(m.body)}
            >
              <Icon name="edit" size={14} />
            </button>
            <button
              className="icon-btn sm"
              title={t("mark.edit")}
              aria-label={t("mark.edit")}
              onClick={() => setMarking(true)}
            >
              <Icon name="tag" size={14} />
            </button>
            <button
              className="icon-btn sm"
              title={t("chat.toNotes")}
              aria-label={t("chat.toNotes")}
              onClick={() => {
                const folder = t("notes.fromChat");
                api
                  .noteFromMessage(m.id, null, folder)
                  .then(() => {
                    toast(t("chat.toNotesDone", { folder }));
                    bump("notes");
                  })
                  .catch(fail);
              }}
            >
              <Icon name="notes" size={14} />
            </button>
            <button
              className="icon-btn sm"
              title={selected ? t("chat.toGeneral") : t("chat.writeHere")}
              aria-label={selected ? t("chat.toGeneral") : t("chat.writeHere")}
              aria-pressed={selected}
              onClick={() => onSelect(selected ? null : m.id)}
            >
              <Icon name="steps" size={14} />
            </button>
            <button
              className="icon-btn sm"
              title={t(m.cancelled ? "tasks.restore" : "tasks.cancel")}
              aria-label={t(m.cancelled ? "tasks.restore" : "tasks.cancel")}
              onClick={() => api.cancelProcess("message", m.id, !m.cancelled).then(onChanged).catch(fail)}
            >
              <Icon name={m.cancelled ? "restore" : "ban"} size={14} />
            </button>
            <button
              className="icon-btn sm"
              title={t("chat.deleteMsg")}
              aria-label={t("chat.deleteMsg")}
              onClick={() => setConfirm(true)}
            >
              <Icon name="trash" size={14} />
            </button>
            <time className="tabular" dateTime={new Date(m.createdAt).toISOString()}>
              {hhmm(m.createdAt)}
            </time>
          </span>
        </div>
        <StepTree
          steps={m.steps}
          parent={null}
          depth={0}
          sel={selected ? selStep : null}
          onPick={(id) => onPick(m.id, id)}
          onChanged={onChanged}
        />
        {marking && <MarkDialog id={m.id} mark={m.mark} onClose={() => setMarking(false)} onSaved={onChanged} />}
        {confirm && (
          <Confirm
            danger
            text={t("chat.deleteConfirm")}
            onNo={() => setConfirm(false)}
            onYes={() =>
              api
                .deleteMessage(m.id)
                .then(() => {
                  setConfirm(false);
                  onChanged();
                })
                .catch(fail)
            }
          />
        )}
      </div>
      {me && (
        <Avatar
          className="msg-avatar"
          name={me.name}
          color={me.color}
          avatarId={settings?.avatarId as string | undefined}
        />
      )}
    </div>
  );
}

/** Collapse/expand a tree branch in the panel. */
function TreeToggle({ open, onToggle }: { open: boolean; onToggle: () => void }) {
  const t = useT();
  const label = open ? t("chat.collapse") : t("chat.expand");
  return (
    <button
      className="icon-btn sm side-toggle"
      aria-expanded={open}
      aria-label={label}
      title={label}
      onClick={(e) => {
        e.stopPropagation();
        onToggle();
      }}
      onKeyDown={(e) => e.stopPropagation()}
    >
      <Icon name={open ? "chevronDown" : "chevronRight"} size={14} />
    </button>
  );
}

/** Topic subtopics in the processes panel: select one to write there, click again to go back to the topic. */
function SubtopicList({
  m,
  selStep,
  onPick,
  collapsed,
  onToggle,
}: {
  m: Message;
  selStep: number | null;
  onPick: (topic: number, step: number) => void;
  collapsed: ReadonlySet<number>;
  onToggle: (step: number) => void;
}) {
  const t = useT();
  const rows = subtopicRows(m.steps, selStep, collapsed);
  if (!rows.length) return null;
  return (
    <ul className="side-subs" aria-label={t("chat.subtopics")}>
      {rows.map((r) => {
        const active = r.step.id === selStep;
        const title = processTitle(r.step.title) || "…";
        return (
          <li key={r.step.id}>
            <div
              className={`side-sub${active ? " active" : ""}`}
              role="button"
              tabIndex={0}
              aria-pressed={active}
              title={title}
              style={{ paddingInlineStart: 6 + Math.min(r.depth, 5) * 14 }}
              onClick={() => onPick(m.id, r.step.id)}
              onKeyDown={(e) => {
                if (e.target !== e.currentTarget) return;
                if (e.key === "Enter" || e.key === " ") {
                  e.preventDefault();
                  onPick(m.id, r.step.id);
                }
              }}
            >
              {r.hasSubs ? (
                <TreeToggle open={r.open} onToggle={() => onToggle(r.step.id)} />
              ) : (
                <span className="side-toggle-gap" aria-hidden />
              )}
              <span className="side-sub-title">{title}</span>
            </div>
          </li>
        );
      })}
    </ul>
  );
}

function ProcessRow({
  m,
  day,
  active,
  onSelect,
  onChanged,
  now,
  tree,
}: {
  m: Message;
  day: string;
  active: boolean;
  onSelect: () => void;
  onChanged: () => void;
  now: number;
  tree?: { open: boolean; onToggle: () => void };
}) {
  const t = useT();
  const lang = useLang();
  const { fail } = useApp();
  const task = m.task;
  const [marking, setMarking] = useState(false);
  const act = (e: React.MouseEvent, p: Promise<unknown>) => {
    e.stopPropagation();
    p.then(onChanged).catch(fail);
  };
  const title = processTitle(m.body) || m.attachments[0]?.name || "…";
  return (
    <div
      className={`side-item${active ? " active" : ""}`}
      role="button"
      tabIndex={0}
      aria-pressed={active}
      title={title}
      onClick={onSelect}
      onContextMenu={(e) => {
        e.preventDefault();
        setMarking(true);
      }}
      onKeyDown={(e) => {
        if (e.target !== e.currentTarget) return;
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          onSelect();
        }
      }}
    >
      {tree && <TreeToggle open={tree.open} onToggle={tree.onToggle} />}
      <div className="grow" style={{ minWidth: 0 }}>
        <div className={`side-title${m.cancelled ? " cancelled" : ""}`}>
          {m.mark && (
            <span className="side-mark" aria-hidden>
              {m.mark}{" "}
            </span>
          )}
          {title}
        </div>
        <div className="row small muted" style={{ gap: 6, marginTop: 2, flexWrap: "wrap" }}>
          {m.day !== day && (
            <span>{t("chat.fromDay", { day: formatDay(m.day, lang, { day: "numeric", month: "short" }) })}</span>
          )}
          {m.steps.length > 0 && <span>{t("chat.stepsN", { n: m.steps.length })}</span>}
          {task && (
            <span
              className={`badge ${task.state === "running" ? "ok" : task.state === "paused" ? "warn" : ""}`}
              title={t(m.cancelled ? "tasks.cancelled" : `tasks.${task.state}`)}
            >
              <span className="tabular">
                <Roll text={clock(taskTotalMs(task, now))} />
              </span>
            </span>
          )}
        </div>
      </div>
      <div className="row" style={{ gap: 0, flex: "none" }}>
        {task?.state === "running" ? (
          <button
            className="icon-btn sm"
            title={t("tasks.pause")}
            aria-label={t("tasks.pause")}
            onClick={(e) => act(e, api.taskAction(task.id, "pause"))}
          >
            <Icon name="pause" size={14} />
          </button>
        ) : (
          <button
            className="icon-btn sm"
            title={t("chat.startTimer")}
            aria-label={t("chat.startTimer")}
            onClick={(e) => act(e, api.startTask(m.id))}
          >
            <Icon name="play" size={14} />
          </button>
        )}
        {task && task.state !== "done" && (
          <button
            className="icon-btn sm"
            title={t("tasks.finish")}
            aria-label={t("tasks.finish")}
            onClick={(e) => act(e, api.taskAction(task.id, "finish"))}
          >
            <Icon name="check" size={14} />
          </button>
        )}
        <button
          className="icon-btn sm side-mark-btn"
          title={t("mark.edit")}
          aria-label={t("mark.edit")}
          onClick={(e) => {
            e.stopPropagation();
            setMarking(true);
          }}
        >
          <Icon name="tag" size={14} />
        </button>
      </div>
      {marking && (
        <span
          onClick={(e) => e.stopPropagation()}
          onKeyDown={(e) => e.stopPropagation()}
          onContextMenu={(e) => e.stopPropagation()}
        >
          <MarkDialog id={m.id} mark={m.mark} onClose={() => setMarking(false)} onSaved={onChanged} />
        </span>
      )}
    </div>
  );
}

function ProcessSidebar({
  list,
  day,
  selected,
  selStep,
  onSelect,
  onPick,
  onChanged,
  width,
  onWidth,
}: {
  list: Message[];
  day: string;
  selected: number | null;
  selStep: number | null;
  onSelect: (id: number | null) => void;
  onPick: (topic: number, step: number) => void;
  onChanged: () => void;
  width: number;
  onWidth: (w: number, commit: boolean) => void;
}) {
  const t = useT();
  // Tree: the topic you are writing to expands by itself; the rest stay as the user left them.
  const [topicOpen, setTopicOpen] = useState<Record<number, boolean>>({});
  const [collapsed, setCollapsed] = useState<ReadonlySet<number>>(new Set());
  const toggleStep = (id: number) =>
    setCollapsed((c) => {
      const n = new Set(c);
      if (n.has(id)) n.delete(id);
      else n.add(id);
      return n;
    });
  const withTree = (m: Message, isActive: boolean) => {
    const has = subtopicRows(m.steps, isActive ? selStep : null, new Set()).length > 0;
    const open = topicOpen[m.id] ?? isActive;
    const tree = has ? { open, onToggle: () => setTopicOpen((o) => ({ ...o, [m.id]: !open })) } : undefined;
    const subs =
      has && open ? (
        <SubtopicList
          m={m}
          selStep={isActive ? selStep : null}
          onPick={onPick}
          collapsed={collapsed}
          onToggle={toggleStep}
        />
      ) : null;
    return { tree, subs };
  };
  const now = useNow(list.some((m) => m.task?.state === "running"));
  const drag = useRef<{ x: number; w: number } | null>(null);
  // The selected process is at the top, below General, and doesn't scroll with the list.
  const { pinned, rest } = splitSidebar(list, day, selected);
  return (
    <aside className="chat-side" style={{ width, maxWidth: "40%" }} aria-label={t("chat.processes")}>
      <button
        className={`side-item general${selected === null ? " active" : ""}`}
        aria-pressed={selected === null}
        onClick={() => onSelect(null)}
      >
        <Icon name="chat" />
        <span className="grow" style={{ minWidth: 0 }}>
          <b>{t("chat.general")}</b>
          <br />
          <small className="muted">{t("chat.generalHint")}</small>
        </span>
      </button>
      {pinned &&
        (() => {
          const { tree, subs } = withTree(pinned, true);
          return (
            <div className="side-pinned" aria-label={t("chat.current")}>
              <ProcessRow
                m={pinned}
                day={day}
                now={now}
                active
                tree={tree}
                onChanged={onChanged}
                onSelect={() => onSelect(null)}
              />
              {subs}
            </div>
          );
        })()}
      <div className="side-list">
        {list.length === 0 && (
          <p className="muted small" style={{ margin: "4px 6px" }}>
            {t("chat.noProcesses")}
          </p>
        )}
        {rest.map((m) => {
          const { tree, subs } = withTree(m, false);
          return (
            <Fragment key={m.id}>
              <ProcessRow
                m={m}
                day={day}
                now={now}
                active={false}
                tree={tree}
                onChanged={onChanged}
                onSelect={() => onSelect(m.id)}
              />
              {subs}
            </Fragment>
          );
        })}
      </div>
      <div
        className="side-resize"
        role="separator"
        aria-orientation="vertical"
        tabIndex={0}
        aria-label={t("chat.resizeSidebar")}
        title={t("chat.resizeSidebar")}
        aria-valuenow={width}
        aria-valuemin={200}
        aria-valuemax={520}
        onPointerDown={(e) => {
          e.currentTarget.setPointerCapture(e.pointerId);
          drag.current = { x: e.clientX, w: width };
        }}
        onPointerMove={(e) => {
          if (drag.current) onWidth(clampWidth(drag.current.w + e.clientX - drag.current.x), false);
        }}
        onPointerUp={(e) => {
          if (drag.current) {
            onWidth(clampWidth(drag.current.w + e.clientX - drag.current.x), true);
            drag.current = null;
          }
          e.currentTarget.blur();
        }}
        onDoubleClick={() => onWidth(SIDEBAR_DEFAULT, true)}
        onKeyDown={(e) => {
          if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
            e.preventDefault();
            onWidth(clampWidth(width + (e.key === "ArrowLeft" ? -16 : 16)), true);
          }
        }}
      />
    </aside>
  );
}

function CountdownDialog({
  title,
  onClose,
  onStart,
}: {
  title: string;
  onClose: () => void;
  onStart: (minutes: number) => void;
}) {
  const t = useT();
  const [h, setH] = useState(0);
  const [m, setM] = useState(30);
  const presets = [15, 30, 60, 120, 240];
  return (
    <Modal
      title={t("cd.title")}
      onClose={onClose}
      footer={
        <>
          <button className="btn" onClick={onClose}>
            {t("common.cancel")}
          </button>
          <button className="btn primary" disabled={h * 60 + m < 1} onClick={() => onStart(h * 60 + m)}>
            {t("cd.start")}
          </button>
        </>
      }
    >
      <p style={{ margin: 0 }}>
        <b>{title}</b>
      </p>
      <p className="muted" style={{ margin: 0 }}>
        {t("cd.text")}
      </p>
      <div className="row wrap">
        {presets.map((p) => (
          <button
            key={p}
            className="btn sm"
            aria-pressed={h * 60 + m === p}
            onClick={() => {
              setH(Math.floor(p / 60));
              setM(p % 60);
            }}
          >
            {p >= 60 ? `${p / 60} ${t("cd.hours")}` : `${p} ${t("cd.minutes")}`}
          </button>
        ))}
      </div>
      <div className="row">
        <Field label={t("cd.hours")}>
          <NumberInput value={h} onChange={setH} min={0} max={168} width={100} label={t("cd.hours")} />
        </Field>
        <Field label={t("cd.minutes")}>
          <NumberInput value={m} onChange={setM} min={0} max={59} width={100} label={t("cd.minutes")} />
        </Field>
      </div>
    </Modal>
  );
}

/** Chat input field (exported for the focus test). */
export function Composer({
  onSent,
  target,
  targetStep,
  onGeneral,
  onUp,
}: {
  onSent: () => void;
  target: Message | null;
  targetStep: number | null;
  onGeneral: () => void;
  onUp: () => void;
}) {
  const t = useT();
  const { day, fail, bump, setOpenProcess, setPage } = useApp();
  // An unfinished draft survives navigating to another page and a restart after an update.
  const [text, setText] = useState(() => recall<string>("chatDraft") ?? "");
  // Only what was typed here: on a slow phone the first effect runs after the snapshot is restored, and writing the
  // still empty field then would erase the restored draft.
  const shown = useRef(text);
  useEffect(() => {
    if (shown.current === text) return;
    shown.current = text;
    remember("chatDraft", text);
  }, [text]);
  const [pending, setPending] = useState<Attachment[]>([]);
  const [busy, setBusy] = useState(false);
  const [mode, setMode] = useState<null | "countdown" | "schedule" | "link">(null);
  const [link, setLink] = useState({ url: "", name: "" });
  const [drag, setDrag] = useState(false);
  const ta = useRef<HTMLTextAreaElement>(null);
  const { open: menuOpen, setOpen: setMenuOpen, ref: menuRef } = usePopover();
  const { open: emojiOpen, setOpen: setEmojiOpen, ref: emojiRef } = usePopover();
  const topicTitle = target ? processTitle(target.body) || target.attachments[0]?.name || "…" : "";
  // Path to the selected sub-item: "Topic › item › subitem".
  const path = target ? stepPath(target.steps, targetStep).map((s) => processTitle(s.title) || "…") : [];
  const targetTitle = [topicTitle, ...path].join(" › ");

  // A process or step (sub-item) was selected: the caret goes straight to the input field, otherwise focus would stay
  // on the step. Not when the chat opens on a phone: focus opens the keyboard, which covers half the screen and the
  // section bar, so there it appears only on touching the field or when the user has chosen where to write.
  const opened = useRef(false);
  useEffect(() => {
    if (opened.current || !isAndroid()) ta.current?.focus();
    opened.current = true;
  }, [target?.id, targetStep]);

  // The field grows with the text, but no more than 10 lines; after that it scrolls. Also recalculated when the field
  // width changes (window, processes panel), because the text may wrap into more lines.
  const fit = useCallback(() => {
    const el = ta.current;
    if (!el) return;
    const text = el.value;
    el.style.height = "auto";
    const lh = parseFloat(getComputedStyle(el).lineHeight) || 22;
    // An empty field is one line, even if a long placeholder wraps in a narrow window.
    if (!text) {
      el.style.height = `${lh + 14}px`;
      el.style.overflowY = "hidden";
      return;
    }
    el.style.height = `${Math.min(el.scrollHeight, lh * MAX_LINES + 16)}px`;
    el.style.overflowY = el.scrollHeight > lh * MAX_LINES + 16 ? "auto" : "hidden";
  }, []);
  useEffect(fit, [text, fit]);
  useEffect(() => {
    const el = ta.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    let w = el.clientWidth;
    const ro = new ResizeObserver(() => {
      if (el.clientWidth !== w) {
        w = el.clientWidth;
        fit();
      }
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, [fit]);

  const upload = useCallback(
    async (files: File[], asPhoto: boolean) => {
      setBusy(true);
      try {
        for (const f of files) {
          const isImage = f.type.startsWith("image/");
          if (asPhoto && isImage) {
            const { bytes, mime } = await shrinkImage(f);
            const name =
              f.name && f.name !== "image.png" ? f.name : `photo-${Date.now()}.${mime === "image/png" ? "png" : "jpg"}`;
            const a = await api.putFile(bytes, { name, mime, kind: "image", day });
            setPending((p) => [...p, a]);
          } else {
            const bytes = new Uint8Array(await f.arrayBuffer());
            const a = await api.putFile(bytes, {
              name: f.name || "file",
              mime: f.type,
              kind: isImage ? "image" : "file",
              day,
            });
            setPending((p) => [...p, a]);
          }
        }
      } catch (e) {
        fail(e);
      } finally {
        setBusy(false);
      }
    },
    [day, fail],
  );

  const pick = async (asPhoto: boolean) => {
    const input = document.createElement("input");
    input.type = "file";
    input.multiple = true;
    if (asPhoto) input.accept = "image/*";
    input.onchange = () => input.files && upload([...input.files], asPhoto);
    input.click();
  };

  const reset = () => {
    setText("");
    setPending([]);
    bump("messages", "marks", "attachments", "report");
    onSent();
  };

  const send = async () => {
    if (busy || (!text.trim() && pending.length === 0)) return;
    setBusy(true);
    try {
      if (target) {
        const r = stepRef(target);
        await api.chatStep(
          r.refType,
          r.refId,
          targetStep,
          text,
          pending.map((a) => a.id),
        );
      } else {
        await api.send(
          day,
          text,
          pending.map((a) => a.id),
        );
      }
      reset();
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
      ta.current?.focus();
    }
  };

  const needTitle = (m: "countdown" | "schedule") => {
    setMenuOpen(false);
    if (!text.trim()) {
      ta.current?.focus();
      return fail({ message: t("chat.needTitle") });
    }
    setMode(m);
  };

  const format = (f: Format) => {
    const el = ta.current;
    if (!el) return;
    const r = applyFormat(el.value, el.selectionStart, el.selectionEnd, f);
    setText(r.value);
    requestAnimationFrame(() => {
      el.focus();
      el.setSelectionRange(r.start, r.end);
    });
  };

  const onKeyDown = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === "Escape" && target) {
      e.preventDefault();
      onUp();
      return;
    }
    const f = formatForKey(e.nativeEvent);
    if (f) {
      e.preventDefault();
      format(f);
      return;
    }
    const a = keyAction(e.nativeEvent);
    if (a === "send") {
      e.preventDefault();
      void send();
    } else if (a === "newline" && e.ctrlKey && ta.current) {
      e.preventDefault();
      insertAtCursor(ta.current, "\n", setText);
    }
  };

  const onPaste = (e: React.ClipboardEvent) => {
    const files = [...e.clipboardData.files];
    if (files.length) {
      e.preventDefault();
      void upload(files, true);
      return;
    }
    // A table (from a spreadsheet, web page, agent output) becomes a markdown table right away.
    const table = pastedTable(e.clipboardData.getData("text/plain"), e.clipboardData.getData("text/html"));
    if (table && ta.current) {
      e.preventDefault();
      const { selectionStart: s, value } = ta.current;
      const before = value.slice(0, s);
      const lead = !before || before.endsWith("\n\n") ? "" : before.endsWith("\n") ? "\n" : "\n\n";
      insertAtCursor(ta.current, `${lead}${table}\n`, setText);
    }
  };

  return (
    <div
      style={{ padding: "0 22px 18px" }}
      onDragOver={(e) => {
        e.preventDefault();
        setDrag(true);
      }}
      onDragLeave={() => setDrag(false)}
      onDrop={(e) => {
        e.preventDefault();
        setDrag(false);
        void upload([...e.dataTransfer.files], true);
      }}
    >
      {pending.length > 0 && (
        <div className="row wrap" style={{ marginBottom: 8 }}>
          {pending.map((a) => (
            <span key={a.id} className="badge" style={{ padding: "4px 6px 4px 10px" }}>
              <Icon name={a.kind === "image" ? "image" : a.kind === "link" ? "link" : "file"} size={14} />
              <span
                style={{ maxWidth: "24ch", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}
                title={a.name}
              >
                {a.name}
              </span>
              <button
                className="icon-btn sm"
                style={{ width: 20, height: 20 }}
                aria-label={t("common.delete")}
                onClick={() => {
                  setPending((p) => p.filter((x) => x.id !== a.id));
                  api.deleteAttachment(a.id).catch(() => {});
                }}
              >
                <Icon name="x" size={12} />
              </button>
            </span>
          ))}
        </div>
      )}
      {target && (
        <div className="target-chip" role="status">
          <Icon name="steps" size={15} />
          <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
            {t("chat.writingTo")}: <b>{targetTitle}</b>
          </span>
          <button
            className="icon-btn sm"
            onClick={() => {
              setOpenProcess(stepRef(target));
              setPage("processes");
            }}
            aria-label={t("chat.openProcess")}
            title={t("chat.openProcess")}
          >
            <Icon name="list" size={13} />
          </button>
          <button
            className="icon-btn sm"
            onClick={onGeneral}
            aria-label={t("chat.toGeneral")}
            title={t("chat.toGeneral")}
          >
            <Icon name="x" size={13} />
          </button>
        </div>
      )}
      <div
        className="row composer-format"
        role="toolbar"
        aria-label={t("chat.formatting")}
        style={{ gap: 2, marginBottom: 6 }}
      >
        {FORMAT_BUTTONS.map((b) => (
          <button
            key={b.f}
            type="button"
            className="icon-btn sm"
            title={withKeys(t(b.label), b.keys)}
            aria-label={t(b.label)}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => format(b.f)}
          >
            <Icon name={b.icon} size={15} />
          </button>
        ))}
      </div>
      <div
        className="inset"
        style={{
          display: "flex",
          alignItems: "flex-end",
          gap: 6,
          padding: "8px 8px 8px 10px",
          position: "relative",
          outline: drag ? "2px dashed var(--accent)" : undefined,
        }}
      >
        <div ref={emojiRef} className="composer-emoji" style={{ position: "relative" }}>
          <button
            className="icon-btn"
            aria-label={t("chat.emoji")}
            title={t("chat.emoji")}
            onClick={() => setEmojiOpen(!emojiOpen)}
          >
            <Icon name="smile" />
          </button>
          {emojiOpen && (
            <div className="popover raised" style={{ bottom: "calc(100% + 10px)", insetInlineStart: 0, width: 360 }}>
              <EmojiPicker
                autoFocus
                onPick={(em) => {
                  if (ta.current) insertAtCursor(ta.current, em, setText);
                }}
              />
            </div>
          )}
        </div>
        <button
          className="icon-btn composer-photo"
          aria-label={t("chat.attachPhoto")}
          title={t("chat.attachPhoto")}
          onClick={() => pick(true)}
        >
          <Icon name="image" />
        </button>
        <button
          className="icon-btn composer-file"
          aria-label={t("chat.attachFile")}
          title={t("chat.attachFile")}
          onClick={() => pick(false)}
        >
          <Icon name="clip" />
        </button>
        <button
          className="icon-btn composer-link"
          aria-label={t("chat.addLink")}
          title={t("chat.addLink")}
          onClick={() => setMode("link")}
        >
          <Icon name="link" />
        </button>
        <textarea
          ref={ta}
          className="grow composer-text"
          rows={1}
          value={text}
          placeholder={
            drag
              ? t("chat.dropHere")
              : targetStep !== null
                ? t("chat.subPlaceholder")
                : target
                  ? t("chat.stepPlaceholder", { title: targetTitle })
                  : t("chat.placeholder")
          }
          onChange={(e) => setText(e.target.value)}
          onKeyDown={onKeyDown}
          onPaste={onPaste}
          aria-label={t("chat.placeholder")}
          style={{
            border: 0,
            background: "transparent",
            resize: "none",
            outline: "none",
            padding: "7px 4px",
            lineHeight: "22px",
            maxHeight: 22 * MAX_LINES + 16,
          }}
        />
        <div
          ref={menuRef}
          className="composer-sendbox"
          style={{
            position: "relative",
            display: "flex",
            borderRadius: 12,
            overflow: "visible",
            boxShadow: "var(--sh-out-sm)",
          }}
        >
          <button
            className="btn primary composer-send"
            style={{
              borderStartStartRadius: 12,
              borderEndStartRadius: 12,
              borderStartEndRadius: 0,
              borderEndEndRadius: 0,
              boxShadow: "none",
              padding: "8px 12px",
            }}
            onClick={send}
            disabled={busy}
            aria-label={t("chat.send")}
            title={`${t("chat.send")} (Enter)`}
          >
            <Icon name="send" />
          </button>
          <button
            className="btn primary composer-more"
            style={{
              borderStartStartRadius: 0,
              borderEndStartRadius: 0,
              borderStartEndRadius: 12,
              borderEndEndRadius: 12,
              boxShadow: "none",
              padding: "8px 6px",
              borderInlineStart: "1px solid color-mix(in srgb, var(--accent-ink) 30%, transparent)",
            }}
            onClick={() => setMenuOpen(!menuOpen)}
            aria-label={t("chat.moreSend")}
            title={t("chat.moreSend")}
            aria-haspopup="menu"
            aria-expanded={menuOpen}
          >
            <Icon name="chevronUp" size={16} />
          </button>
          {menuOpen && (
            <div className="popover raised" role="menu" style={{ bottom: "calc(100% + 10px)", insetInlineEnd: 0 }}>
              <button
                className="menu-item"
                role="menuitem"
                onClick={() => {
                  setMenuOpen(false);
                  void send();
                }}
              >
                <span className="row">
                  <Icon name="send" />
                  {t("chat.sendNow")}
                </span>
                <kbd>Enter</kbd>
              </button>
              <button className="menu-item" role="menuitem" onClick={() => needTitle("countdown")}>
                <span className="row">
                  <Icon name="clock" />
                  {t("chat.countdown")}
                </span>
              </button>
              <button className="menu-item" role="menuitem" onClick={() => needTitle("schedule")}>
                <span className="row">
                  <Icon name="calendar" />
                  {t("chat.schedule")}
                </span>
              </button>
              {/* In a narrow field the photo and link buttons are hidden (styles.css); they are here instead. */}
              <button
                className="menu-item composer-narrow-only"
                role="menuitem"
                onClick={() => {
                  setMenuOpen(false);
                  pick(true);
                }}
              >
                <span className="row">
                  <Icon name="image" />
                  {t("chat.attachPhoto")}
                </span>
              </button>
              <button
                className="menu-item composer-narrower-only"
                role="menuitem"
                onClick={() => {
                  setMenuOpen(false);
                  pick(false);
                }}
              >
                <span className="row">
                  <Icon name="clip" />
                  {t("chat.attachFile")}
                </span>
              </button>
              <button
                className="menu-item composer-narrow-only"
                role="menuitem"
                onClick={() => {
                  setMenuOpen(false);
                  setMode("link");
                }}
              >
                <span className="row">
                  <Icon name="link" />
                  {t("chat.addLink")}
                </span>
              </button>
            </div>
          )}
        </div>
      </div>
      {busy && (
        <p className="muted small" style={{ margin: "6px 4px 0" }}>
          {t("chat.uploading")}
        </p>
      )}

      {mode === "countdown" && (
        <CountdownDialog
          title={text.trim()}
          onClose={() => setMode(null)}
          onStart={(minutes) => {
            api
              .countdown(text, minutes, day)
              .then(() => {
                setMode(null);
                reset();
                bump("events");
              })
              .catch(fail);
          }}
        />
      )}
      {mode === "schedule" && (
        <EventDialog
          initialTitle={text.trim()}
          initialDay={day}
          noteDay={day}
          onClose={() => setMode(null)}
          onSaved={() => {
            setMode(null);
            reset();
          }}
        />
      )}
      {mode === "link" && (
        <Modal
          title={t("chat.addLink")}
          onClose={() => setMode(null)}
          footer={
            <>
              <button className="btn" onClick={() => setMode(null)}>
                {t("common.cancel")}
              </button>
              <button
                className="btn primary"
                disabled={!link.url.trim()}
                onClick={() => {
                  api
                    .addLink(day, link.url, link.name)
                    .then((a) => {
                      setPending((p) => [...p, a]);
                      setLink({ url: "", name: "" });
                      setMode(null);
                    })
                    .catch(fail);
                }}
              >
                {t("common.add")}
              </button>
            </>
          }
        >
          <Field label={t("chat.linkPrompt")}>
            <input
              className="input"
              type="url"
              value={link.url}
              onChange={(e) => setLink({ ...link, url: e.target.value })}
              placeholder="https://"
              autoFocus
            />
          </Field>
          <Field label={t("chat.linkName")}>
            <input className="input" value={link.name} onChange={(e) => setLink({ ...link, name: e.target.value })} />
          </Field>
        </Modal>
      )}
    </div>
  );
}

export default function Chat() {
  const t = useT();
  const lang = useLang();
  const { day, setDay, rev, bump, settings, setSetting, chatProcess, setChatProcess, chatStep, setChatStep, fail } =
    useApp();
  const [messages, setMessages] = useState<Message[]>([]);
  // The day the feed was loaded for: the reference point for "new" entries (inkArrival).
  const [feedDay, setFeedDay] = useState<string | null>(null);
  const [procs, setProcs] = useState<Message[]>([]);
  const [tasks, setTasks] = useState<Task[]>([]);
  const feed = useRef<HTMLDivElement>(null);
  // On a phone the topics panel is a drawer over the feed: opened by a button and closed by a selection.
  const narrow = useNarrow();
  const [sheet, setSheet] = useState(false);
  const showSide = narrow ? sheet : settings.chatSidebar !== false;
  const savedWidth = clampWidth(Number(settings.chatSidebarWidth ?? SIDEBAR_DEFAULT));
  const [dragWidth, setDragWidth] = useState<number | null>(null);
  const width = dragWidth ?? savedWidth;

  // Everything is shown at once: three answers one after another would draw the whole feed three times.
  const request = useRef(0);
  const load = useCallback(() => {
    const n = ++request.current;
    void Promise.all([
      api.messages(day).catch(() => null),
      api.activeTasks().catch(() => []),
      api.chatProcesses(day).catch(() => null),
    ]).then(([feedList, active, topics]) => {
      if (n !== request.current) return;
      setMessages(feedList ?? []);
      if (feedList) setFeedDay(day);
      setTasks(active);
      setProcs(topics ?? []);
      // The selected process is no longer available (deleted, finished on another day): back to General.
      if (topics && chatProcess !== null && !topics.some((m) => m.id === chatProcess)) setChatProcess(null);
    });
  }, [day, chatProcess, setChatProcess]);

  useEffect(load, [load, rev.messages, rev.tasks]);

  const selected = procs.find((m) => m.id === chatProcess) ?? null;
  // The selected sub-item no longer exists (deleted): write to the topic itself.
  const selStep = selected && chatStep !== null && selected.steps.some((s) => s.id === chatStep) ? chatStep : null;
  const ordered = useMemo(() => orderFeed(messages, selected), [messages, selected]);
  const arrived = useArrivals(
    useMemo(() => messages.map((m) => m.id), [messages]),
    feedDay,
  );
  const sideList = useMemo(() => sidebarOrder(procs, day), [procs, day]);
  const orphans = useMemo(() => orphanTasks(tasks, sideList), [tasks, sideList]);
  const stepsTotal = messages.reduce((n, m) => n + m.steps.length, 0) + (selected?.steps.length ?? 0);

  // The feed sticks to the bottom: a new message, new step or another selected process shows the latest.
  useEffect(() => {
    const el = feed.current;
    if (!el) return;
    // Messages outside the screen have an estimated height until they are shown (styles.css), so the bottom moves while
    // the last ones are being measured.
    let frames = 4;
    let id = 0;
    const down = () => {
      el.scrollTo({ top: el.scrollHeight });
      if (--frames > 0) id = requestAnimationFrame(down);
    };
    down();
    return () => cancelAnimationFrame(id);
  }, [messages.length, stepsTotal, selected?.id, day]);

  const changed = () => bump("messages", "tasks", "report");
  const isToday = day === today();
  // Selecting a process starts its timer automatically; other processes' timers keep running.
  const selectProcess = (id: number | null) => {
    setChatProcess(id);
    setSheet(false);
    const m = id === null ? undefined : (procs.find((x) => x.id === id) ?? messages.find((x) => x.id === id));
    if (id !== null && needsTimerStart(m)) api.startTask(id).then(changed).catch(fail);
  };
  // Clicking a topic or item: selects it; clicking again deselects.
  const pick = (topic: number, step: number | null) => {
    const next = pickSelection({ topic: selected?.id ?? null, step: selStep }, topic, step);
    if (next.topic !== (selected?.id ?? null)) selectProcess(next.topic);
    setChatStep(next.step);
    setSheet(false);
  };
  const up = () => {
    const next = selectionUp({ topic: selected?.id ?? null, step: selStep }, selected?.steps ?? []);
    if (next.topic === null) setChatProcess(null);
    else setChatStep(next.step);
  };
  const onWidth = (w: number, commit: boolean) => {
    setDragWidth(commit ? null : w);
    if (commit) void setSetting("chatSidebarWidth", w);
  };

  return (
    <>
      <TopBar
        title={
          <>
            {t("nav.chat")}{" "}
            <span className="muted small" style={{ fontWeight: 500 }}>
              {formatDay(day, lang)}
            </span>
          </>
        }
      >
        {/* An open topics drawer on a phone also closes with the system Back (data-back, lib/back.ts). */}
        <button
          className="icon-btn"
          aria-pressed={showSide}
          data-back={narrow && sheet ? "" : undefined}
          onClick={() => (narrow ? setSheet(!sheet) : void setSetting("chatSidebar", !showSide))}
          aria-label={t("chat.toggleSidebar")}
          title={t("chat.toggleSidebar")}
        >
          <Icon name="steps" />
        </button>
      </TopBar>
      <div className="chat-body">
        {showSide && (
          <ProcessSidebar
            list={sideList}
            day={day}
            selected={selected?.id ?? null}
            selStep={selStep}
            onSelect={selectProcess}
            onPick={pick}
            onChanged={changed}
            width={width}
            onWidth={onWidth}
          />
        )}
        <div className="chat-main">
          {/* Clicking a timer selects its process, like clicking an entry. Orphans (entry deleted) can't be selected. */}
          <ActiveTasks
            tasks={showSide ? orphans : tasks}
            onChange={changed}
            selected={selected?.id ?? null}
            canPick={(id) => procs.some((m) => m.id === id)}
            onPick={(id) => pick(id, null)}
          />
          {!isToday && (
            <div className="row small" style={{ padding: "8px 22px", background: "var(--accent-soft)", gap: 12 }}>
              <span className="grow">
                {t("chat.otherDay", { day: formatDay(day, lang, { day: "numeric", month: "long" }) })}
              </span>
              <button className="btn sm" onClick={() => setDay(today())}>
                {t("chat.backToday")}
              </button>
            </div>
          )}
          <div ref={feed} className="page" style={{ display: "flex", flexDirection: "column", gap: 12 }}>
            {ordered.length === 0 && <p className="empty">{t("chat.empty")}</p>}
            {ordered.map((m) => (
              <MessageItem
                key={m.id}
                m={m}
                selected={m.id === selected?.id}
                selStep={selStep}
                onSelect={selectProcess}
                onPick={pick}
                onChanged={changed}
                ink={arrived.has(m.id)}
              />
            ))}
          </div>
          <Composer
            onSent={load}
            target={selected}
            targetStep={selStep}
            onGeneral={() => setChatProcess(null)}
            onUp={up}
          />
        </div>
      </div>
    </>
  );
}
