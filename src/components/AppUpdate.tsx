// App updates via your sync server, a desktop that serves sync or, if allowed, GitHub: an APK on the phone, a signed
// package of the matching kind on desktop.
import { listen } from "@tauri-apps/api/event";
import { SNAPSHOT_KEY, snapshot } from "../lib/snapshot";
import { useCallback, useEffect, useState } from "react";
import { api, errorMessage } from "../api";
import { useT } from "../i18n";
import { isAndroid } from "../lib/platform";
import { useApp } from "../state/app";
import { Icon } from "./Icon";
import { Field, Toggle } from "./ui";

const EVERY = 6 * 3600_000;
const TOLD = "wf.update.told";

/** What was found: version, size (APK only) and whether it can be installed with a button (not for the portable desktop version). */
type Found = { version: string; size?: number; installable: boolean; tried?: boolean };

function check(): Promise<Found | null> {
  return isAndroid()
    ? api.appUpdateCheck().then((r) => (r ? { version: r.version, size: r.size, installable: true } : null))
    : api.desktopUpdateCheck();
}

/**
 * Before installing, a state snapshot goes into the profile, so that after the restart the user is where they were,
 * with the same drafts. Taken in advance, because the app is closed by the installer on Windows and by the system on
 * Android.
 */
const install = async () => {
  // If the snapshot wasn't written, don't start the update: drafts would silently vanish after the restart. The error
  // is shown.
  await api.setSetting(SNAPSHOT_KEY, snapshot());
  return isAndroid() ? api.appUpdateInstall() : api.desktopUpdateInstall();
};

/** Checks on open and then every 6 hours; a newer version gets one reminder. */
export function UpdateWatcher() {
  const t = useT();
  const { toast } = useApp();
  useEffect(() => {
    const run = () =>
      check()
        .then((r) => {
          if (!r || localStorage.getItem(TOLD) === r.version) return;
          localStorage.setItem(TOLD, r.version);
          toast(t("upd.toast", { v: r.version }));
        })
        .catch(() => {});
    void run();
    const id = window.setInterval(run, EVERY);
    return () => window.clearInterval(id);
  }, [t, toast]);
  return null;
}

/** Settings → About. */
export function AppUpdate({ current }: { current: string | undefined }) {
  const t = useT();
  const { fail, settings, setSetting } = useApp();
  const github = settings.updateGithub === true;
  const proxy = typeof settings.updateProxy === "string" ? settings.updateProxy : "";
  // null: nothing newer; "nosync": nowhere to get updates from; "error": the check failed.
  const [rel, setRel] = useState<Found | null | "nosync" | "error" | undefined>(undefined);
  const [busy, setBusy] = useState(false);
  // Stays on the page until the next try: a toast is gone before the reason can be read.
  const [why, setWhy] = useState<string | null>(null);
  // Phone: the update is in "Downloads"; stays on the page, because the user leaves it to install and may come back.
  const [saved, setSaved] = useState(false);
  const [got, setGot] = useState<{ done: number; total: number | null } | null>(null);
  const load = useCallback(() => {
    api
      .syncStatus()
      .then((s): Promise<Found | null | "nosync"> =>
        !github && (!s.connected || s.source === "hub") ? Promise.resolve("nosync") : check(),
      )
      .then(setRel)
      .catch(() => setRel("error"));
  }, [github]);
  useEffect(load, [load]);
  const recheck = () => {
    setRel(undefined);
    load();
  };
  const save = (key: string, value: unknown) => {
    setSetting(key, value).then(recheck).catch(fail);
  };
  useEffect(() => {
    if (isAndroid()) return;
    const off = listen<{ done: number; total: number | null }>("desktop-update-progress", (e) => setGot(e.payload));
    return () => {
      void off.then((f) => f());
    };
  }, []);
  const mb = (n: number) => (n / 1048576).toFixed(1);
  return (
    <div className="stack small" style={{ gap: 8, marginTop: 14 }}>
      <b>{t("upd.title")}</b>
      {rel === undefined && <span className="muted">{t("upd.checking")}</span>}
      {rel === null && <span className="muted">{t("upd.none", { v: current ?? "—" })}</span>}
      {rel === "nosync" && <span className="muted">{t("upd.noSync", { v: current ?? "—" })}</span>}
      {rel === "error" && (
        <div className="row wrap" style={{ gap: 8 }}>
          <span className="muted">{t("upd.failed")}</span>
          <button className="btn sm" onClick={recheck}>
            {t("upd.retry")}
          </button>
        </div>
      )}
      {rel && typeof rel === "object" && (
        <>
          <span>
            {rel.size !== undefined
              ? t("upd.available", { v: rel.version, mb: mb(rel.size) })
              : t("upd.availableDesktop", { v: rel.version })}
          </span>
          <span className="muted">
            {isAndroid() ? t("upd.hint") : rel.installable ? t("upd.hintDesktop") : t("upd.portable")}
          </span>
          {rel.installable && (
            <div>
              <button
                className="btn primary"
                disabled={busy}
                onClick={() => {
                  setBusy(true);
                  setWhy(null);
                  setSaved(false);
                  install()
                    .then(() => setSaved(isAndroid()))
                    .catch((e) => setWhy(errorMessage(e)))
                    .finally(() => {
                      setBusy(false);
                      setGot(null);
                    });
                }}
              >
                <Icon name="download" size={16} />
                {busy ? t("upd.downloading") : t("upd.install")}
              </button>
            </div>
          )}
          {saved && <span role="status">{t("upd.saved")}</span>}
          {rel.tried && !why && !busy && (
            <span role="alert" className="error-text">
              {t("upd.tried", { v: rel.version })}
            </span>
          )}
          {why && (
            <span role="alert" className="error-text" style={{ userSelect: "text" }}>
              {why}
            </span>
          )}
          {busy && got && (
            <span className="muted tabular">
              {got.total
                ? t("upd.progress", { done: mb(got.done), total: mb(got.total) })
                : t("upd.progressNoTotal", { done: mb(got.done) })}
            </span>
          )}
        </>
      )}
      <Toggle
        checked={github}
        label={t("upd.github")}
        hint={t("upd.githubHint")}
        onChange={(v) => save("updateGithub", v)}
      />
      {github && (
        <Field label={t("upd.proxy")} hint={t("upd.proxyHint")}>
          <input
            className="input mono"
            style={{ maxWidth: 320 }}
            dir="ltr"
            spellCheck={false}
            autoCapitalize="off"
            placeholder="socks5://127.0.0.1:9050"
            defaultValue={proxy}
            onBlur={(e) => e.target.value.trim() !== proxy && save("updateProxy", e.target.value.trim())}
            onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
          />
        </Field>
      )}
    </div>
  );
}
