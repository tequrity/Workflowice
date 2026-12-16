// Shows the recovery key once after the profile is created.
import { save } from "@tauri-apps/plugin-dialog";
import { useState } from "react";
import { api } from "../api";
import { useT } from "../i18n";
import { useApp } from "../state/app";

export function RecoveryKey({
  recoveryKey,
  name,
  login,
  onDone,
}: {
  recoveryKey: string;
  name: string;
  login: string;
  onDone: () => void;
}) {
  const t = useT();
  const { toast, fail } = useApp();
  const [confirmed, setConfirmed] = useState(false);

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(recoveryKey);
      toast(t("common.copied"));
    } catch (e) {
      fail(e);
    }
  };
  const saveFile = async () => {
    try {
      const path = await save({
        defaultPath: `Workflowice-${login}-recovery-key.txt`,
        filters: [{ name: "Text", extensions: ["txt"] }],
      });
      if (!path) return;
      await api.writeTextFile(path, t("rk.fileText", { name, login, key: recoveryKey }));
      toast(t("rep.exported", { path }));
    } catch (e) {
      fail(e);
    }
  };

  return (
    <div className="auth">
      <div className="auth-card raised">
        <h1>{t("rk.title")}</h1>
        <p style={{ margin: 0 }}>{t("rk.text")}</p>
        {/* Groups don't break in the middle: each group is unbreakable, the line wraps after "-". */}
        <div className="recovery-key inset" data-testid="recovery-key">
          {recoveryKey.split("-").map((g, i, all) => (
            <span key={i}>
              {g}
              {i < all.length - 1 ? "-" : ""}
              <wbr />
            </span>
          ))}
        </div>
        <p className="muted" style={{ margin: 0 }}>
          {t("rk.tip")}
        </p>
        <div className="row wrap">
          <button className="btn" onClick={copy}>
            {t("common.copy")}
          </button>
          <button className="btn" onClick={saveFile}>
            {t("rk.saveFile")}
          </button>
        </div>
        <label className="check">
          <input type="checkbox" checked={confirmed} onChange={(e) => setConfirmed(e.target.checked)} />
          {t("rk.saved")}
        </label>
        <button className="btn primary" disabled={!confirmed} onClick={onDone}>
          {t("rk.continue")}
        </button>
      </div>
    </div>
  );
}
