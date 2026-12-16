// The data folder is unavailable: the drive is not mounted, the folder is open on another computer, or a newer version
// has already used it. The app never creates an empty new folder by itself; the user chooses what to do.
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { useState } from "react";
import { api, type DataProblem as Problem } from "../api";
import { Icon } from "../components/Icon";
import { useLang, useT } from "../i18n";
import { dayKey, formatDay, hhmm } from "../lib/dates";
import { useApp } from "../state/app";

export function DataProblem({ problem }: { problem: Problem }) {
  const t = useT();
  const lang = useLang();
  const { fail, reloadProfiles } = useApp();
  const [error, setError] = useState<string | null>(null);

  const choose = async () => {
    const dir = await openDialog({ directory: true, multiple: false });
    if (typeof dir !== "string") return;
    try {
      const info = await api.dataInspectDir(dir);
      if (!info.hasData) return setError(t("data.noDataThere"));
      await api.dataSetDir(info.target, true);
    } catch (e) {
      fail(e);
    }
  };

  const title = { missing: t("data.missingTitle"), busy: t("data.busyTitle"), older: t("data.olderTitle") }[
    problem.kind
  ];
  const text =
    problem.kind === "missing"
      ? t("data.missingText")
      : problem.kind === "busy"
        ? t("data.busyText", {
            host: problem.host,
            when: `${formatDay(dayKey(new Date(problem.since)), lang, { day: "numeric", month: "long" })}, ${hhmm(problem.since)}`,
          })
        : t("data.olderText", { newest: problem.newest, host: problem.host, ours: problem.ours });
  const hint =
    problem.kind === "missing"
      ? t("data.missingHint")
      : problem.kind === "busy"
        ? t("data.busyHint")
        : t("data.olderHint", { newest: problem.newest });

  return (
    <div className="auth">
      <div className="auth-card raised stack" style={{ maxWidth: 520 }}>
        <div className="row" style={{ gap: 10 }}>
          <Icon name="folder" />
          <h2 style={{ margin: 0 }}>{title}</h2>
        </div>
        <code className="inset" style={{ padding: "8px 12px", overflowWrap: "anywhere" }}>
          {problem.path}
        </code>
        <p style={{ margin: 0 }}>{text}</p>
        {error && (
          <p className="small" style={{ margin: 0, color: "var(--danger)" }}>
            {error}
          </p>
        )}
        <div className="stack" style={{ gap: 8 }}>
          {problem.kind === "missing" && (
            <>
              <button className="btn primary" onClick={() => api.dataRestart().catch(fail)}>
                {t("data.retry")}
              </button>
              <button className="btn" onClick={choose}>
                {t("data.chooseOther")}
              </button>
              <button className="btn ghost" onClick={() => api.dataUseDefault().catch(fail)}>
                {t("data.useDefault")}
              </button>
            </>
          )}
          {problem.kind === "busy" && (
            <>
              <button className="btn primary" onClick={() => api.dataRestart().catch(fail)}>
                {t("data.retry")}
              </button>
              <button className="btn danger" onClick={() => api.dataTakeOver().then(reloadProfiles).catch(fail)}>
                {t("data.takeOver")}
              </button>
            </>
          )}
          {problem.kind === "older" && (
            <>
              <button className="btn primary" onClick={() => api.appQuit().catch(fail)}>
                {t("data.quit")}
              </button>
              <button className="btn danger" onClick={() => api.dataAcceptOlder().then(reloadProfiles).catch(fail)}>
                {t("data.takeOver")}
              </button>
            </>
          )}
        </div>
        <p className="muted small" style={{ margin: 0 }}>
          {hint}
        </p>
      </div>
    </div>
  );
}
