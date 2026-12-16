// Unfinished work: asks "really quit?" while a timer runs, and in the morning "yesterday's work wasn't
// finished - when did you actually stop?", so the night isn't counted as working hours.
import { isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";
import { api, type Overnight, type OvernightAction } from "../api";
import { localeOf, useT } from "../i18n";
import { dayChanged, fromLocalInput, localDay, toLocalInput } from "../lib/overnight";
import { useApp } from "../state/app";
import { DateInput, hasInvalidField, Modal, TimeInput } from "./ui";

type Running = { id: number; title: string };

function QuitGuard() {
  const t = useT();
  const { fail } = useApp();
  const [tasks, setTasks] = useState<Running[] | null>(null);

  useEffect(() => {
    if (!isTauri()) return;
    const off = listen<Running[]>("quit-requested", (e) => setTasks(e.payload));
    return () => {
      void off.then((f) => f());
    };
  }, []);

  if (!tasks) return null;
  const cancel = () => {
    setTasks(null);
    api.appQuitCancel().catch(fail);
  };
  const pauseAndQuit = async () => {
    // A timer that would not pause keeps counting after the app closes, so say so and stay open: the user can try
    // again or quit anyway.
    const left: Running[] = [];
    for (const x of tasks) {
      try {
        await api.taskAction(x.id, "pause");
      } catch (e) {
        left.push(x);
        fail(e);
      }
    }
    if (left.length) setTasks(left);
    else await api.appQuit().catch(fail);
  };
  return (
    <Modal
      title={t("quit.title")}
      onClose={cancel}
      footer={
        <>
          <button className="btn" onClick={cancel}>
            {t("common.cancel")}
          </button>
          <button className="btn" onClick={() => void pauseAndQuit()}>
            {t("quit.pauseAndQuit")}
          </button>
          <button className="btn primary" onClick={() => api.appQuit().catch(fail)}>
            {t("quit.quit")}
          </button>
        </>
      }
    >
      <p style={{ marginTop: 0 }}>{t("quit.body")}</p>
      <ul>
        {tasks.map((x) => (
          <li key={x.id}>{x.title}</li>
        ))}
      </ul>
      <p className="muted" style={{ marginBottom: 0 }}>
        {t("quit.hint")}
      </p>
    </Modal>
  );
}

function OvernightCheck() {
  const t = useT();
  const { fail, bump, lang } = useApp();
  const [list, setList] = useState<Overnight[]>([]);
  const [choice, setChoice] = useState<Record<number, OvernightAction>>({});
  const [end, setEnd] = useState("");
  const [busy, setBusy] = useState(false);
  const [askedAt, setAskedAt] = useState(0);
  const checked = useRef<string | null>(null);

  const check = useCallback(() => {
    const now = Date.now();
    if (!dayChanged(checked.current, now)) return;
    checked.current = localDay(now);
    api
      .tasksOvernight()
      .then((r) => {
        if (!r.tasks.length) return;
        setList(r.tasks);
        setAskedAt(now);
        setChoice(Object.fromEntries(r.tasks.map((x) => [x.id, "pause" as OvernightAction])));
        setEnd(toLocalInput(r.suggested));
      })
      .catch(() => {});
  }, []);

  // Right after entering a profile; for an app that ran in the tray all night, when the window regains focus on a new day.
  useEffect(() => {
    check();
    window.addEventListener("focus", check);
    return () => window.removeEventListener("focus", check);
  }, [check]);

  if (!list.length) return null;
  const needsTime = list.some((x) => choice[x.id] !== "keep");
  const since = Math.min(...list.map((x) => x.since));
  // End of work lies between the task's start and the minute we asked.
  const typed = fromLocalInput(end);
  const at = typed !== null && typed >= fromLocalInput(toLocalInput(since))! && typed <= askedAt ? typed : null;
  const when = (ms: number) =>
    new Date(ms).toLocaleString(localeOf(lang), {
      weekday: "short",
      day: "numeric",
      month: "short",
      hour: "2-digit",
      minute: "2-digit",
    });
  const save = async (all?: OvernightAction) => {
    if (all !== "keep" && needsTime && hasInvalidField(document.querySelector(".modal"))) return;
    setBusy(true);
    try {
      await api.tasksOvernightResolve(
        list.map((x) => [x.id, all ?? choice[x.id]]),
        at ?? askedAt,
      );
      setList([]);
      bump("tasks", "events");
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };
  const close = () => setList([]);
  return (
    <Modal
      title={t("overnight.title")}
      onClose={close}
      wide
      footer={
        <>
          <button className="btn" disabled={busy} onClick={() => void save("keep")}>
            {t("overnight.stillWorking")}
          </button>
          <button className="btn primary" disabled={busy || (needsTime && at === null)} onClick={() => void save()}>
            {t("common.save")}
          </button>
        </>
      }
    >
      <p style={{ marginTop: 0 }}>{t("overnight.body")}</p>
      <label className="field" style={{ marginBottom: 14 }}>
        <span>{t("overnight.endedAt")}</span>
        <span className="row">
          <DateInput
            value={end.slice(0, 10)}
            min={localDay(since)}
            max={localDay(askedAt)}
            label={t("ev.date")}
            disabled={!needsTime}
            onChange={(d) => setEnd(`${d}T${end.slice(11, 16) || "00:00"}`)}
          />
          <TimeInput
            value={end.slice(11, 16)}
            label={t("ev.time")}
            disabled={!needsTime}
            onChange={(h) => setEnd(`${end.slice(0, 10)}T${h}`)}
          />
        </span>
        <small>{t("overnight.endedHint")}</small>
      </label>
      <div className="stack" style={{ gap: 10 }}>
        {list.map((x) => (
          <div key={x.id} className="row wrap" style={{ justifyContent: "space-between", gap: 8 }}>
            <div>
              <strong>{x.title}</strong>
              <div className="muted" style={{ fontSize: "0.9em" }}>
                {t("overnight.since", { when: when(x.since) })}
              </div>
            </div>
            <div className="seg" role="group" aria-label={x.title}>
              {(["pause", "done", "keep"] as const).map((a) => (
                <button
                  key={a}
                  aria-pressed={choice[x.id] === a}
                  onClick={() => setChoice((c) => ({ ...c, [x.id]: a }))}
                >
                  {t(`overnight.${a}`)}
                </button>
              ))}
            </div>
          </div>
        ))}
      </div>
    </Modal>
  );
}

export function WorkGuard() {
  return (
    <>
      <QuitGuard />
      <OvernightCheck />
    </>
  );
}
