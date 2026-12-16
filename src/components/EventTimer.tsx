// Counter for a "Running" event: ticks every second while the timer runs; when paused, shows the accumulated time.
import { useEffect, useState } from "react";
import type { PlannerEvent } from "../api";
import { useT } from "../i18n";
import { clock, eventTimerMs } from "../lib/format";
import { Icon } from "./Icon";
import { Roll } from "./Roll";

export function EventTimer({ e }: { e: Pick<PlannerEvent, "timer"> }) {
  const t = useT();
  const [now, setNow] = useState(() => Date.now());
  const running = e.timer?.since != null;
  useEffect(() => {
    if (!running) return;
    const id = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(id);
  }, [running]);
  if (!e.timer) return null;
  const ms = eventTimerMs(e.timer, running ? Math.max(now, e.timer.since!) : now);
  if (!running && ms < 1000) return null;
  return (
    <span className={`ev-timer tabular${running ? " running" : ""}`} title={t("ev.timerHint")}>
      <Icon name="clock" size={13} /> <Roll text={clock(ms)} />
    </span>
  );
}
