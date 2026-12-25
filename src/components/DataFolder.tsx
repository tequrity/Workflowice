// Settings → Storage: the app's data folder, export and import of all profiles.
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { useEffect, useState } from "react";
import { api, type DataInfo, type DirInfo, type ImportCandidate } from "../api";
import { useLang, useT } from "../i18n";
import { backupFileName, initialChoices } from "../lib/dataTransfer";
import { dayKey, formatDay, hhmm, today } from "../lib/dates";
import { useApp } from "../state/app";
import { Field, Modal } from "./ui";

function when(ms: number, lang: string): string {
  return `${formatDay(dayKey(new Date(ms)), lang, { day: "numeric", month: "short", year: "numeric" })}, ${hhmm(ms)}`;
}

function ImportDialog({ list, onClose, onDone }: { list: ImportCandidate[]; onClose: () => void; onDone: () => void }) {
  const t = useT();
  const lang = useLang();
  const { fail, toast, lock, reloadProfiles } = useApp();
  const [take, setTake] = useState(() => initialChoices(list));
  const [busy, setBusy] = useState(false);
  const chosen = Object.entries(take)
    .filter(([, v]) => v)
    .map(([id]) => id);
  const run = async () => {
    setBusy(true);
    try {
      const r = await api.dataImport(chosen);
      toast(
        t("data.imported", { added: r.added, replaced: r.replaced }) +
          (r.backup ? ` ${t("data.importBackup", { path: r.backup })}` : ""),
      );
      onDone();
      // The core closed the profile (it may have been replaced), so log in again.
      await lock();
      await reloadProfiles();
    } catch (e) {
      fail(e);
      setBusy(false);
    }
  };
  return (
    <Modal
      title={t("data.importTitle")}
      onClose={onClose}
      wide
      footer={
        <>
          <button className="btn" onClick={onClose} disabled={busy}>
            {t("common.cancel")}
          </button>
          <button className="btn primary" onClick={run} disabled={busy || chosen.length === 0}>
            {t("data.importRun", { n: chosen.length })}
          </button>
        </>
      }
    >
      <p className="muted small" style={{ margin: 0 }}>
        {t("data.importIntro")}
      </p>
      <div className="stack" style={{ gap: 10 }}>
        {list.map((c) => (
          <div key={c.id} className="content-card stack" style={{ padding: "10px 14px", gap: 6 }}>
            <div className="row" style={{ gap: 8 }}>
              <span style={{ width: 12, height: 12, borderRadius: 6, background: c.color, flex: "none" }} />
              <b>{c.name}</b>
              <span className="muted small">{c.login}</span>
              <span className="grow" />
              {c.localChange === null && <span className="badge ok">{t("data.new")}</span>}
            </div>
            {c.localChange === null ? (
              <label className="row small" style={{ gap: 8 }}>
                <input
                  type="checkbox"
                  checked={take[c.id]}
                  onChange={(e) => setTake({ ...take, [c.id]: e.target.checked })}
                />
                {t("data.addProfile")}{" "}
                <span className="muted">({t("data.changed", { when: when(c.importedChange, lang) })})</span>
              </label>
            ) : (
              <div className="stack small" style={{ gap: 4 }} role="radiogroup" aria-label={c.name}>
                <label className="row" style={{ gap: 8 }}>
                  <input
                    type="radio"
                    name={`imp-${c.id}`}
                    checked={!take[c.id]}
                    onChange={() => setTake({ ...take, [c.id]: false })}
                  />
                  {t("data.keepMine")}{" "}
                  <span className="muted">({t("data.changed", { when: when(c.localChange, lang) })})</span>
                  {c.localChange >= c.importedChange && <span className="badge">{t("data.newer")}</span>}
                </label>
                <label className="row" style={{ gap: 8 }}>
                  <input
                    type="radio"
                    name={`imp-${c.id}`}
                    checked={take[c.id]}
                    onChange={() => setTake({ ...take, [c.id]: true })}
                  />
                  {t("data.takeCopy")}{" "}
                  <span className="muted">({t("data.changed", { when: when(c.importedChange, lang) })})</span>
                  {c.importedChange > c.localChange && <span className="badge">{t("data.newer")}</span>}
                </label>
              </div>
            )}
          </div>
        ))}
      </div>
      <p className="muted small" style={{ margin: 0 }}>
        {t("data.importSafety")}
      </p>
      <p className="small" style={{ margin: 0 }}>
        {t("access.restoreReset")}
      </p>
    </Modal>
  );
}

export function DataFolder() {
  const t = useT();
  const { fail, toast } = useApp();
  const [info, setInfo] = useState<DataInfo | null>(null);
  const [pending, setPending] = useState<DirInfo | null>(null);
  const [candidates, setCandidates] = useState<ImportCandidate[] | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    api
      .dataInfo()
      .then(setInfo)
      .catch(() => setInfo(null));
  }, []);

  const change = async () => {
    const dir = await openDialog({ directory: true, multiple: false });
    if (typeof dir !== "string") return;
    api.dataInspectDir(dir).then(setPending).catch(fail);
  };

  const exportAll = async () => {
    const path = await saveDialog({
      defaultPath: backupFileName(today()),
      filters: [{ name: "Workflowice", extensions: ["wfbackup"] }],
    });
    if (!path) return;
    setBusy(true);
    try {
      const n = await api.dataExport(path);
      toast(t("data.exported", { n, path }));
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };

  const importFrom = async (folder: boolean) => {
    const path = folder
      ? await openDialog({ directory: true, multiple: false })
      : await openDialog({ multiple: false, filters: [{ name: "Workflowice", extensions: ["wfbackup", "ttbackup"] }] });
    if (typeof path !== "string") return;
    setBusy(true);
    api
      .dataImportInspect(path)
      .then(setCandidates)
      .catch(fail)
      .finally(() => setBusy(false));
  };

  if (!info) return null;
  return (
    <>
      <Field
        label={t("data.dir")}
        hint={info.portable ? t("data.portableHint") : info.changeable ? t("data.dirHint") : t("data.devHint")}
      >
        <div className="row wrap">
          <code className="inset" style={{ padding: "8px 12px", overflowWrap: "anywhere", flex: 1 }}>
            {info.dir}
          </code>
          <button className="btn" onClick={change} disabled={!info.changeable}>
            {t("data.change")}
          </button>
          <button className="btn ghost" onClick={() => api.dataOpenDir().catch(fail)}>
            {t("data.open")}
          </button>
        </div>
      </Field>
      <Field label={t("data.backup")} hint={t("data.backupHint")}>
        <div className="row wrap">
          <button className="btn" onClick={exportAll} disabled={busy}>
            {t("data.export")}
          </button>
          <button className="btn" onClick={() => importFrom(false)} disabled={busy}>
            {t("data.importFile")}
          </button>
          <button className="btn" onClick={() => importFrom(true)} disabled={busy}>
            {t("data.importFolder")}
          </button>
          {busy && <span className="muted small">{t("data.working")}</span>}
        </div>
      </Field>

      {pending && (
        <Modal
          title={t("data.change")}
          onClose={() => setPending(null)}
          footer={
            <>
              <button className="btn" onClick={() => setPending(null)}>
                {t("common.cancel")}
              </button>
              <button
                className="btn primary"
                onClick={() =>
                  api.dataSetDir(pending.target, pending.hasData).catch((e) => {
                    setPending(null);
                    fail(e);
                  })
                }
              >
                {pending.hasData ? t("data.connect") : t("data.move")}
              </button>
            </>
          }
        >
          <code className="inset" style={{ padding: "8px 12px", overflowWrap: "anywhere" }}>
            {pending.target}
          </code>
          <p style={{ margin: 0 }}>
            {pending.hasData ? t("data.connectText", { profiles: pending.profiles.join(", ") }) : t("data.moveText")}
          </p>
          <p className="muted small" style={{ margin: 0 }}>
            {t("data.restartNote")}
          </p>
        </Modal>
      )}
      {candidates && (
        <ImportDialog list={candidates} onClose={() => setCandidates(null)} onDone={() => setCandidates(null)} />
      )}
    </>
  );
}
