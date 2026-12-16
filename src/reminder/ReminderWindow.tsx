// Separate small reminder window in the bottom-right corner.
import { useEffect, useState } from "react";
import { api, errorMessage, type LongTaskPayload, type ReminderPayload } from "../api";
import { Icon } from "../components/Icon";
import { asLang, dirOf, I18nProvider, translate } from "../i18n";
import { hhmm } from "../lib/dates";
import { duration } from "../lib/format";
import { playSound, type SoundRole } from "../lib/sounds";
import { applyAppearance, normalizeAppearance } from "../theme/tokens";

export function reminderWhen(p: ReminderPayload, now: number): "now" | "countdown" | number {
  if (p.reminder.kind === "countdown") return "countdown";
  const left = p.reminder.startAt - now;
  return left <= 60_000 ? "now" : left;
}

/** For the "theme sound": a countdown end is a notification, everything else a reminder (as in reminders.rs). */
export function reminderRole(p: ReminderPayload | LongTaskPayload): SoundRole {
  return !("long" in p) && p.reminder.kind === "countdown" ? "notify" : "reminder";
}

export function ReminderWindow({ label }: { label: string }) {
  const [p, setP] = useState<ReminderPayload | LongTaskPayload | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [now, setNow] = useState(0);

  useEffect(() => {
    api
      .reminderPayload(label)
      .then((raw) => {
        const x = { ...raw, lang: asLang(raw.lang) };
        setP(x);
        setNow(Date.now());
        const dark = window.matchMedia?.("(prefers-color-scheme: dark)").matches ?? false;
        const look = normalizeAppearance(x.appearance);
        applyAppearance(look, dark);
        document.documentElement.lang = x.lang;
        document.documentElement.dir = dirOf(x.lang);
        void playSound(x.sound, x.volume, reminderRole(x), look.style);
      })
      .catch((e) => setErr(errorMessage(e)));
  }, [label]);

  const close = () => api.reminderClose(label).catch(() => window.close());
  if (err)
    return (
      <div style={{ padding: 16 }} onClick={close}>
        {err}
      </div>
    );
  if (!p) return null;
  const t = (k: Parameters<typeof translate>[1], v?: Record<string, string | number>) => translate(p.lang, k, v);
  if ("long" in p) return <LongTask p={p} t={t} close={close} />;
  const w = reminderWhen(p, now);
  const sub =
    w === "countdown"
      ? t("rem.countdownDone")
      : w === "now"
        ? `${t("rem.now")} · ${hhmm(p.reminder.startAt)}`
        : `${t("rem.in", { t: duration(w, p.lang) })} · ${hhmm(p.reminder.startAt)}`;

  return (
    <I18nProvider lang={p.lang}>
      <div
        className="raised"
        style={{
          height: "100vh",
          padding: "12px 14px",
          display: "flex",
          flexDirection: "column",
          gap: 8,
          borderRadius: 0,
          boxSizing: "border-box",
        }}
      >
        <div className="row small" style={{ gap: 6 }}>
          <Icon name={p.reminder.kind === "countdown" ? "clock" : "bell"} size={16} />
          <b className="grow" style={{ color: "var(--accent)" }}>
            {t("rem.title")}
          </b>
          <button className="icon-btn sm" onClick={close} aria-label={t("common.close")}>
            <Icon name="x" size={14} />
          </button>
        </div>
        <div
          style={{
            fontWeight: 700,
            overflow: "hidden",
            display: "-webkit-box",
            WebkitLineClamp: 2,
            WebkitBoxOrient: "vertical",
          }}
          title={p.reminder.title}
        >
          {p.reminder.title}
        </div>
        <div className="muted small">{sub}</div>
        <div className="row" style={{ marginTop: "auto", gap: 6 }}>
          <button
            className="btn sm primary"
            onClick={() => api.reminderOpen(label, p.day, p.reminder.eventId).catch(close)}
          >
            {t("common.open")}
          </button>
          {p.reminder.noteId && (
            <button className="btn sm" onClick={() => api.reminderOpenNote(label, p.reminder.noteId!).catch(close)}>
              {t("rem.note")}
            </button>
          )}
          <button className="btn sm" onClick={() => api.snooze(p.reminder.eventId, 5).finally(close)}>
            {t("rem.snooze")}
          </button>
          <button className="btn sm" onClick={() => api.setEventStatus(p.reminder.eventId, "done").finally(close)}>
            {t("rem.done")}
          </button>
        </div>
      </div>
    </I18nProvider>
  );
}

type T = (k: Parameters<typeof translate>[1], v?: Record<string, string | number>) => string;

/** "Task has been running for N hours": take a break, finish, or keep working. */
function LongTask({ p, t, close }: { p: LongTaskPayload; t: T; close: () => void }) {
  const act = (a: "pause" | "finish") =>
    api
      .taskAction(p.long.id, a)
      .catch(() => undefined)
      .finally(close);
  return (
    <I18nProvider lang={p.lang}>
      <div
        className="raised"
        style={{
          height: "100vh",
          padding: "12px 14px",
          display: "flex",
          flexDirection: "column",
          gap: 8,
          borderRadius: 0,
          boxSizing: "border-box",
        }}
      >
        <div className="row small" style={{ gap: 6 }}>
          <Icon name="clock" size={16} />
          <b className="grow" style={{ color: "var(--accent)" }}>
            {t("rem.longTitle")}
          </b>
          <button className="icon-btn sm" onClick={close} aria-label={t("common.close")}>
            <Icon name="x" size={14} />
          </button>
        </div>
        <div
          style={{
            fontWeight: 700,
            overflow: "hidden",
            display: "-webkit-box",
            WebkitLineClamp: 2,
            WebkitBoxOrient: "vertical",
          }}
          title={p.long.title}
        >
          {p.long.title}
        </div>
        <div className="muted small">{t("rem.longText", { t: duration(p.long.totalMs, p.lang) })}</div>
        <div className="row" style={{ marginTop: "auto", gap: 6 }}>
          <button className="btn sm primary" onClick={() => act("pause")}>
            {t("rem.longPause")}
          </button>
          <button className="btn sm" onClick={() => act("finish")}>
            {t("rem.longFinish")}
          </button>
          <button className="btn sm" onClick={close}>
            {t("rem.longGoOn")}
          </button>
        </div>
      </div>
    </I18nProvider>
  );
}
