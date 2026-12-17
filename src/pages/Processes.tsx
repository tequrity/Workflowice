// Processes: execution steps of a task or event; they end up in the report details.
import { type CSSProperties, useCallback, useEffect, useRef, useState } from "react";
import { api, fileUrl, type ProcessItem, type Step } from "../api";
import { flattenTree } from "../lib/chatFeed";
import { statusBadge } from "../components/DayPanel";
import { MarkDialog } from "../components/MarkDialog";
import { Icon } from "../components/Icon";
import { ProcessActions } from "../components/ProcessActions";
import { Confirm, Field, Segmented } from "../components/ui";
import { useLang, useT } from "../i18n";
import { TopBar } from "../layout/Shell";
import { addDays, formatDay } from "../lib/dates";
import { attToUrl, renderText } from "../lib/markdown";
import { useNarrow } from "../lib/platform";
import { useApp } from "../state/app";

type Range = "day" | "week" | "month";

/** New process name: a chat entry (and through it the task and report), a task without an entry, or a planner event. */
async function renameItem(i: ProcessItem, title: string): Promise<unknown> {
  if (i.messageId !== null) return api.renameMessage(i.messageId, title);
  if (i.refType === "task") return api.renameTask(i.refId, title);
  const ev = await api.event(i.refId);
  return api.updateEvent(
    ev.id,
    title,
    ev.startAt,
    ev.reminders.map((r) => r.offsetMin),
  );
}

function TitleEditor({ item, onSaved }: { item: ProcessItem; onSaved: () => void }) {
  const t = useT();
  const { fail } = useApp();
  const [value, setValue] = useState<string | null>(null);
  const [marking, setMarking] = useState(false);
  if (value === null) {
    return (
      <div className="row" style={{ alignItems: "flex-start" }}>
        {marking && item.messageId !== null && (
          <MarkDialog id={item.messageId} mark={item.mark ?? ""} onClose={() => setMarking(false)} onSaved={onSaved} />
        )}
        <h2 className={`grow${item.cancelled ? " cancelled" : ""}`} style={{ margin: 0, overflowWrap: "anywhere" }}>
          {item.mark && <span className="side-mark">{item.mark} </span>}
          <bdi>{item.title}</bdi>
        </h2>
        <button
          className="icon-btn"
          onClick={() => setValue(item.editTitle || item.title)}
          aria-label={t("proc.rename")}
          title={t("proc.rename")}
        >
          <Icon name="edit" />
        </button>
        {item.messageId !== null && (
          <button
            className="icon-btn"
            onClick={() => setMarking(true)}
            aria-label={t("mark.edit")}
            title={t("mark.edit")}
          >
            <Icon name="tag" />
          </button>
        )}
      </div>
    );
  }
  const save = (e: React.FormEvent) => {
    e.preventDefault();
    const v = value.trim();
    if (!v || v === (item.editTitle || item.title)) return setValue(null);
    renameItem(item, v)
      .then(() => {
        setValue(null);
        onSaved();
      })
      .catch(fail);
  };
  return (
    <form className="stack" style={{ gap: 6 }} onSubmit={save}>
      <div className="row">
        <input
          className="input grow"
          value={value}
          onChange={(e) => setValue(e.target.value)}
          maxLength={300}
          autoFocus
          aria-label={t("proc.rename")}
          onKeyDown={(e) => {
            if (e.key === "Escape") {
              e.preventDefault();
              setValue(null);
            }
          }}
        />
        <button type="button" className="btn sm" onClick={() => setValue(null)}>
          {t("common.cancel")}
        </button>
        <button className="btn sm primary" disabled={!value.trim()}>
          {t("common.save")}
        </button>
      </div>
      {item.messageId !== null && (
        <p className="muted small" style={{ margin: 0 }}>
          {t("proc.renameHint")}
        </p>
      )}
    </form>
  );
}

export function StepEditor({
  step,
  onSave,
  onCancel,
}: {
  step?: Step;
  onSave: (title: string, body: string) => void;
  onCancel?: () => void;
}) {
  const t = useT();
  const [title, setTitle] = useState(step?.title ?? "");
  const [body, setBody] = useState(step?.body ?? "");
  const titleRef = useRef<HTMLInputElement>(null);
  // Esc cancels editing; after "Add step" the caret stays in the name so the next step can be typed right away;
  // the subitem form opens with the caret in the name.
  return (
    <form
      className="stack"
      style={{ gap: 8 }}
      onKeyDown={(e) => {
        if (e.key === "Escape" && onCancel) {
          e.preventDefault();
          e.stopPropagation();
          onCancel();
        }
      }}
      onSubmit={(e) => {
        e.preventDefault();
        if (!title.trim()) return;
        onSave(title, body);
        if (!step) {
          setTitle("");
          setBody("");
          titleRef.current?.focus();
        }
      }}
    >
      <Field label={t("proc.stepTitle")}>
        <input
          ref={titleRef}
          className="input"
          value={title}
          onChange={(e) => setTitle(e.target.value)}
          required
          maxLength={300}
          autoFocus={!!step || !!onCancel}
        />
      </Field>
      <Field label={t("proc.stepBody")}>
        <textarea className="textarea" value={body} onChange={(e) => setBody(e.target.value)} rows={3} />
      </Field>
      <div className="row" style={{ justifyContent: "flex-end" }}>
        {onCancel && (
          <button type="button" className="btn sm" onClick={onCancel}>
            {t("common.cancel")}
          </button>
        )}
        <button className="btn sm primary" disabled={!title.trim()}>
          {step ? (
            t("common.save")
          ) : (
            <>
              <Icon name="plus" size={15} />
              {t("proc.addStep")}
            </>
          )}
        </button>
      </div>
    </form>
  );
}

const SEL_KEY = "wf.processSel";
type Sel = { refType: string; refId: number };
const rememberSel = (v: Sel | null) => {
  if (v) sessionStorage.setItem(SEL_KEY, JSON.stringify(v));
  else sessionStorage.removeItem(SEL_KEY);
};
const recallSel = (): Sel | null => {
  try {
    return JSON.parse(sessionStorage.getItem(SEL_KEY) ?? "null") as Sel | null;
  } catch {
    return null;
  }
};

export default function Processes() {
  const t = useT();
  const lang = useLang();
  const { day, fail, bump, rev, openProcess, setOpenProcess } = useApp();
  const [range, setRange] = useState<Range>(openProcess ? "day" : "week");
  const [items, setItems] = useState<ProcessItem[]>([]);
  // The selected entry is remembered while the app is open, also after navigating to another page.
  const [sel, setSelState] = useState<{ refType: string; refId: number } | null>(openProcess ?? recallSel);
  const setSel = (v: { refType: string; refId: number } | null) => {
    rememberSel(v);
    setSelState(v);
  };
  // Arrived via the chat's "Process" button: the entry is already selected, the request is no longer needed.
  useEffect(() => {
    if (openProcess) {
      rememberSel(openProcess);
      setOpenProcess(null);
    }
  }, [openProcess, setOpenProcess]);
  // Steps are tied to the entry they were loaded for: if another is selected, the previous one's steps are not shown.
  const selKey = sel ? `${sel.refType}:${sel.refId}` : "";
  const [stepsOf, setStepsOf] = useState<{ key: string; list: Step[] }>({ key: "", list: [] });
  const steps = stepsOf.key === selKey ? stepsOf.list : [];
  const setSteps = (list: Step[]) => setStepsOf({ key: selKey, list });
  const [editing, setEditing] = useState<number | null>(null);
  const [deleting, setDeleting] = useState<{ step: Step; nested: number } | null>(null);
  // Which item has the "Add subitem" field open.
  const [addUnder, setAddUnder] = useState<number | null>(null);

  const from = range === "day" ? day : addDays(day, range === "week" ? -6 : -29);
  const loadItems = useCallback(() => api.processItems(from, day).then(setItems).catch(fail), [from, day, fail]);
  useEffect(() => {
    void loadItems();
  }, [loadItems, rev.messages, rev.events, rev.tasks]);
  // A late response for a previous entry does not replace the selected entry's steps.
  useEffect(() => {
    if (!sel) return;
    let live = true;
    const key = `${sel.refType}:${sel.refId}`;
    api
      .steps(sel.refType, sel.refId)
      .then((list) => {
        if (live) setStepsOf({ key, list });
      })
      .catch((e) => {
        if (live) fail(e);
      });
    return () => {
      live = false;
    };
  }, [sel, fail]);

  const current = items.find((i) => sel && i.refType === sel.refType && i.refId === sel.refId);
  // Phone: either the list or the selected entry with a Back button.
  const narrow = useNarrow();
  // ↑/↓ moves the row in the DOM, so the browser drops focus from the button and the keyboard cannot continue.
  // Restore focus to the same step button, or to its neighbour if it is now disabled (the step became first/last).
  const move = (id: number, dir: -1 | 1) =>
    api
      .moveStep(id, dir)
      .then((list) => {
        apply(Promise.resolve(list));
        requestAnimationFrame(() => {
          const row = document.querySelector(`[data-step="${id}"]`);
          const want = row?.querySelector<HTMLButtonElement>(`[data-move="${dir}"]`);
          (want && !want.disabled ? want : row?.querySelector<HTMLButtonElement>(`[data-move="${-dir}"]`))?.focus();
        });
      })
      .catch(fail);
  const apply = (p: Promise<Step[]>) =>
    p
      .then((s) => {
        setSteps(s);
        setEditing(null);
        setAddUnder(null);
        void loadItems();
        bump("report", "messages");
      })
      .catch(fail);

  // After an action: the timer of a report entry turns it into a task, which stays selected.
  const changed = (i: ProcessItem) => (started?: number) => {
    if (started !== undefined && sel?.refType === i.refType && sel.refId === i.refId)
      setSel({ refType: "task", refId: started });
    void loadItems();
    bump("messages", "tasks", "report", "events");
  };

  const stateBadge = (i: ProcessItem) =>
    i.cancelled ? (
      <span className="badge">{t("tasks.cancelled")}</span>
    ) : i.refType === "message" ? null : i.refType === "event" ? (
      statusBadge(i.state, t)
    ) : (
      <span className={`badge ${i.state === "done" ? "ok" : i.state === "running" ? "" : "warn"}`}>
        {t(`tasks.${i.state as "running" | "paused" | "done"}`)}
      </span>
    );

  return (
    <>
      <TopBar title={t("proc.title")}>
        <Segmented<Range>
          value={range}
          onChange={setRange}
          label={t("proc.range")}
          options={[
            { value: "day", label: t("proc.range.day") },
            { value: "week", label: t("proc.range.week") },
            { value: "month", label: t("proc.range.month") },
          ]}
        />
      </TopBar>
      <div
        className="page"
        style={{
          display: "grid",
          gridTemplateColumns: narrow ? "minmax(0, 1fr)" : "minmax(220px, 320px) minmax(0, 1fr)",
          gap: 18,
          alignItems: "start",
        }}
      >
        <section className="stack" style={{ gap: 8 }} hidden={narrow && !!current}>
          <p className="muted small" style={{ margin: 0 }}>
            {t("proc.intro")}
          </p>
          {items.length === 0 && <p className="muted">{t("proc.none")}</p>}
          {items.map((i) => {
            const active = sel?.refType === i.refType && sel.refId === i.refId;
            return (
              <div
                key={`${i.refType}-${i.refId}`}
                className="content-card proc-card"
                role="button"
                tabIndex={0}
                aria-pressed={active}
                onClick={() => setSel({ refType: i.refType, refId: i.refId })}
                onKeyDown={(e) => {
                  if (e.target === e.currentTarget && (e.key === "Enter" || e.key === " ")) {
                    e.preventDefault();
                    setSel({ refType: i.refType, refId: i.refId });
                  }
                }}
                style={{
                  padding: "10px 12px",
                  textAlign: "start",
                  cursor: "pointer",
                  font: "inherit",
                  color: "inherit",
                  width: "100%",
                  border: `2px solid ${active ? "var(--accent)" : "transparent"}`,
                }}
              >
                <div className="row small muted" style={{ gap: 6 }}>
                  <Icon
                    name={i.refType === "task" ? "clock" : i.refType === "message" ? "report" : "calendar"}
                    size={14}
                  />
                  <span>
                    {i.refType === "task"
                      ? t("proc.task")
                      : i.refType === "message"
                        ? t("proc.entry")
                        : t("proc.event")}{" "}
                    · {formatDay(i.day, lang, { day: "numeric", month: "short" })}
                  </span>
                  <span className="grow" />
                  {stateBadge(i)}
                </div>
                <div className="row proc-card-main">
                  <div className="grow" style={{ minWidth: 0, overflowWrap: "anywhere" }}>
                    <div className={i.cancelled ? "cancelled" : undefined} style={{ fontWeight: 600 }}>
                      {i.mark && <span className="side-mark">{i.mark} </span>}
                      <bdi>{i.title}</bdi>
                    </div>
                    {i.steps > 0 && <div className="muted small">{t("proc.stepsCount", { n: i.steps })}</div>}
                  </div>
                  <ProcessActions item={i} compact onDone={changed(i)} />
                </div>
              </div>
            );
          })}
        </section>
        <section className="stack" hidden={narrow && !current}>
          {!current ? (
            <p className="empty">{t("proc.choose")}</p>
          ) : (
            <>
              {narrow && (
                <button className="btn sm" data-back style={{ alignSelf: "flex-start" }} onClick={() => setSel(null)}>
                  <Icon name="chevronLeft" size={16} />
                  {t("common.back")}
                </button>
              )}
              <TitleEditor
                key={`${current.refType}-${current.refId}`}
                item={current}
                onSaved={() => {
                  void loadItems();
                  bump("messages", "tasks", "report", "events");
                }}
              />
              <div className="row wrap proc-head">
                <h3 className="grow">{t("proc.steps")}</h3>
                <ProcessActions item={current} onDone={changed(current)} />
              </div>
              {steps.length === 0 && <p className="muted">{t("proc.noSteps")}</p>}
              <ol className="stack" style={{ listStyle: "none", padding: 0, margin: 0, gap: 8 }}>
                {flattenTree(steps).map(({ step: s, depth, num, first, last }) => (
                  <li
                    key={s.id}
                    data-step={s.id}
                    className="content-card step-card"
                    style={{ "--depth": Math.min(depth, 5) } as CSSProperties}
                  >
                    {editing === s.id ? (
                      <StepEditor
                        step={s}
                        onCancel={() => setEditing(null)}
                        onSave={(title, body) => apply(api.updateStep(s.id, title, body))}
                      />
                    ) : (
                      <div className="row step-row" style={{ alignItems: "flex-start" }}>
                        <span className="badge tabular">{num}</span>
                        <div className="grow">
                          <div
                            className="md msg-md"
                            style={{ fontWeight: 600 }}
                            dangerouslySetInnerHTML={{ __html: renderText(attToUrl(s.title, fileUrl)) }}
                          />
                          {s.body && (
                            <div
                              className="md msg-md muted"
                              style={{ marginTop: 4 }}
                              dangerouslySetInnerHTML={{ __html: renderText(attToUrl(s.body, fileUrl)) }}
                            />
                          )}
                        </div>
                        <span className="step-actions">
                          <button
                            className="icon-btn sm"
                            data-move="-1"
                            disabled={first}
                            onClick={() => move(s.id, -1)}
                            aria-label={t("proc.up")}
                            title={t("proc.up")}
                          >
                            <Icon name="up" size={15} />
                          </button>
                          <button
                            className="icon-btn sm"
                            data-move="1"
                            disabled={last}
                            onClick={() => move(s.id, 1)}
                            aria-label={t("proc.down")}
                            title={t("proc.down")}
                          >
                            <Icon name="down" size={15} />
                          </button>
                          <button
                            className="icon-btn sm"
                            onClick={() => setAddUnder(addUnder === s.id ? null : s.id)}
                            aria-label={t("proc.addSub")}
                            title={t("proc.addSub")}
                            aria-pressed={addUnder === s.id}
                          >
                            <Icon name="plus" size={15} />
                          </button>
                          <button
                            className="icon-btn sm"
                            onClick={() => setEditing(s.id)}
                            aria-label={t("common.edit")}
                          >
                            <Icon name="edit" size={15} />
                          </button>
                          <button
                            className="icon-btn sm"
                            onClick={() =>
                              api
                                .stepDescendants(s.id)
                                .then((nested) => setDeleting({ step: s, nested }))
                                .catch(fail)
                            }
                            aria-label={t("common.delete")}
                          >
                            <Icon name="trash" size={15} />
                          </button>
                        </span>
                      </div>
                    )}
                    {addUnder === s.id && sel && (
                      <div style={{ marginTop: 10 }}>
                        <StepEditor
                          key={`sub-${s.id}-${steps.length}`}
                          onCancel={() => setAddUnder(null)}
                          onSave={(title, body) => apply(api.addStep(sel.refType, sel.refId, title, body, s.id))}
                        />
                      </div>
                    )}
                  </li>
                ))}
              </ol>
              <div className="raised" style={{ padding: 16 }}>
                <StepEditor
                  key={`${sel?.refType}-${sel?.refId}-${steps.length}`}
                  onSave={(title, body) => sel && apply(api.addStep(sel.refType, sel.refId, title, body))}
                />
              </div>
            </>
          )}
        </section>
      </div>
      {deleting && (
        <Confirm
          danger
          text={
            deleting.nested > 0
              ? t("proc.deleteBranch", { title: deleting.step.title, n: deleting.nested })
              : `${t("common.delete")}: «${deleting.step.title}»?`
          }
          onNo={() => setDeleting(null)}
          onYes={() => {
            apply(api.deleteStep(deleting.step.id));
            setDeleting(null);
          }}
        />
      )}
    </>
  );
}
