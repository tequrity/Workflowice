// Notes settings: where notes are stored. Switching copies everything to the new location; the old one stays as it was.
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { useEffect, useState } from "react";
import { api, type NotesStorage as Storage } from "../api";
import { useT } from "../i18n";
import { useApp } from "../state/app";
import { Icon } from "./Icon";
import { Confirm, Field } from "./ui";

export function NotesStorage() {
  const t = useT();
  const { fail, toast, bump } = useApp();
  const [current, setCurrent] = useState<Storage | null>(null);
  const [mode, setMode] = useState<"db" | "folder">("db");
  const [path, setPath] = useState("");
  const [confirm, setConfirm] = useState(false);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    api
      .notes()
      .then((v) => {
        setCurrent(v.storage);
        setMode(v.storage.mode);
        if (v.storage.mode === "folder") setPath(v.storage.path);
      })
      .catch(() => setCurrent({ mode: "db" }));
  }, []);

  const target: Storage | null = mode === "db" ? { mode: "db" } : path ? { mode: "folder", path } : null;
  const changed = !!target && !!current && JSON.stringify(target) !== JSON.stringify(current);
  const choose = async () => {
    const dir = await openDialog({ directory: true, multiple: false });
    if (typeof dir === "string") setPath(dir);
  };
  const apply = async () => {
    if (!target) return;
    setConfirm(false);
    setBusy(true);
    try {
      const n = await api.setNotesStorage(target, t("set.notesMoved", { date: new Date().toLocaleDateString() }));
      setCurrent(target);
      toast(t("set.notesSwitched", { n }));
      bump("notes");
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="stack" style={{ gap: 14 }}>
      <Field label={t("set.notesWhere")}>
        <div className="stack" style={{ gap: 10 }}>
          <label className="row" style={{ alignItems: "flex-start", gap: 10, cursor: "pointer" }}>
            <input type="radio" name="notes-storage" checked={mode === "db"} onChange={() => setMode("db")} />
            <span>
              <b>{t("set.notesDb")}</b>
              <br />
              <span className="muted small">{t("set.notesDbHint")}</span>
            </span>
          </label>
          <label className="row" style={{ alignItems: "flex-start", gap: 10, cursor: "pointer" }}>
            <input type="radio" name="notes-storage" checked={mode === "folder"} onChange={() => setMode("folder")} />
            <span>
              <b>{t("set.notesFolder")}</b>
              <br />
              <span className="muted small">{t("set.notesFolderHint")}</span>
            </span>
          </label>
        </div>
      </Field>
      {mode === "folder" && (
        <>
          <div className="row wrap">
            <code className="inset" style={{ padding: "8px 12px", overflowWrap: "anywhere", flex: 1, minHeight: 20 }}>
              {path}
            </code>
            <button className="btn" onClick={() => void choose()}>
              <Icon name="folder" size={16} />
              {t("set.notesChoose")}
            </button>
          </div>
          <p className="error-text small" role="note">
            {t("set.notesWarn")}
          </p>
        </>
      )}
      {changed && (
        <div>
          <button className="btn primary" disabled={busy} onClick={() => setConfirm(true)}>
            {t("set.notesSwitch")}
          </button>
        </div>
      )}
      {confirm && <Confirm text={t("set.notesConfirm")} onNo={() => setConfirm(false)} onYes={() => void apply()} />}
    </div>
  );
}
