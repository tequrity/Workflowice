// Buttons that control a process: start, pause, resume, finish, cancel and take the cancellation back. The same set for
// a report entry, a task and a planner event ("Processes").
import { api, type ProcessItem } from "../api";
import { useT } from "../i18n";
import { useApp } from "../state/app";
import { Icon, type IconName } from "./Icon";

type Action = {
  key: "start" | "resume" | "pause" | "finish" | "cancel" | "restore";
  icon: IconName;
  label: string;
  run: () => Promise<unknown>;
};

/** What can be done with a process in its current state; the most expected action goes first. */
export function processActions(i: ProcessItem, t: ReturnType<typeof useT>): Action[] {
  if (i.refType === "event") {
    const to = (s: "planned" | "in_progress" | "done" | "missed") => () => api.setEventStatus(i.refId, s);
    const start: Action = { key: "start", icon: "play", label: t("ev.startWork"), run: to("in_progress") };
    if (i.state === "done" || i.state === "missed")
      return [start, { key: "restore", icon: "restore", label: t("tasks.restore"), run: to("planned") }];
    return [
      i.state === "in_progress" ? { key: "pause", icon: "pause", label: t("tasks.pause"), run: to("planned") } : start,
      { key: "finish", icon: "check", label: t("ev.done"), run: to("done") },
      { key: "cancel", icon: "ban", label: t("ev.missed"), run: to("missed") },
    ];
  }
  if (i.cancelled)
    return [
      {
        key: "restore",
        icon: "restore",
        label: t("tasks.restore"),
        run: () => api.cancelProcess(i.refType, i.refId, false),
      },
    ];
  const cancel: Action = {
    key: "cancel",
    icon: "ban",
    label: t("tasks.cancel"),
    run: () => api.cancelProcess(i.refType, i.refId, true),
  };
  if (i.refType === "message")
    return [{ key: "start", icon: "play", label: t("chat.startTimer"), run: () => api.startTask(i.refId) }, cancel];
  const act = (a: "pause" | "resume" | "finish") => () => api.taskAction(i.refId, a);
  const resume: Action = { key: "resume", icon: "play", label: t("tasks.resume"), run: act("resume") };
  if (i.state === "done") return [resume, cancel];
  return [
    i.state === "running" ? { key: "pause", icon: "pause", label: t("tasks.pause"), run: act("pause") } : resume,
    { key: "finish", icon: "check", label: t("tasks.finish"), run: act("finish") },
    cancel,
  ];
}

/** `compact`: small icons on a list card (a click on them doesn't select the card); otherwise buttons with labels. */
export function ProcessActions({
  item,
  compact = false,
  onDone,
}: {
  item: ProcessItem;
  compact?: boolean;
  /** `started`: a report entry got its timer, so from now on it is a task with another number. */
  onDone: (started?: number) => void;
}) {
  const t = useT();
  const { fail } = useApp();
  return (
    <span className={`proc-actions${compact ? " compact" : ""}`}>
      {processActions(item, t).map((a) => (
        <button
          key={a.key}
          type="button"
          className={compact ? "icon-btn sm" : "btn sm"}
          title={a.label}
          aria-label={a.label}
          onKeyDown={(e) => e.stopPropagation()}
          onClick={(e) => {
            e.stopPropagation();
            a.run()
              .then((r) =>
                onDone(item.refType === "message" && a.key === "start" ? (r as { id: number }).id : undefined),
              )
              .catch(fail);
          }}
        >
          <Icon name={a.icon} size={15} />
          {!compact && a.label}
        </button>
      ))}
    </span>
  );
}
