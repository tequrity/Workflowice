// Settings → About on the phone: downloads an update and installs it. Android replaces the app without asking where it
// can (12+), otherwise shows its own window. If the app may not install it, the file goes to "Downloads" instead.
//
// Android closes the app at the moment of installing, so that moment comes only while this page is open and after the
// state snapshot is saved: nothing else is being edited then. If the user has left meanwhile, the downloaded file waits.
import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";
import { api, errorMessage, saveUpdateOnPhone, type PhoneOpen } from "../api";
import { useT } from "../i18n";
import {
  askInstallAllowed,
  askNotifications,
  cancelInstall,
  commitInstall,
  installAllowed,
  onScreen,
  prepareInstall,
} from "../lib/selfUpdate";
import { OPEN_SECTION, recall, remember, SNAPSHOT_KEY, snapshot } from "../lib/snapshot";
import { useApp } from "../state/app";
import { Icon } from "./Icon";
import { Modal } from "./ui";

/** In the snapshot: the update the user was allowing when Android closed the app. */
const RESUME = "updateResume";
/** The notification question comes up once, before the first update; the reminders need the same permission. */
export const NOTIFY_ASKED = "wf.notifyAsked";
/** Long enough to find the switch and sign in again; later the user starts the update anew. */
const RESUME_MS = 10 * 60_000;
type Resume = { version: string; at: number };

/** Downloaded, but the user left the page before it was installed. The core deletes the file when the profile closes. */
let waiting: { version: string; file: PhoneOpen } | null = null;

/** On a phone Settings opens with the list of sections; the snapshot leads back to this one. */
const comeBackHere = () => ({ ...snapshot(), [OPEN_SECTION]: true });

type Phase =
  | { at: "idle" | "ask" | "stillDenied" | "downloading" | "preparing" | "installing" | "confirm" }
  | { at: "cancelled"; file: PhoneOpen }
  | { at: "saved"; name: string; why?: string }
  | { at: "shared" | "error" | "refused"; why?: string };

export function PhoneUpdate({ version }: { version: string }) {
  const t = useT();
  const { toast } = useApp();
  const [phase, setPhase] = useState<Phase>({ at: "idle" });
  const [got, setGot] = useState<{ done: number; total: number | null } | null>(null);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  useEffect(() => {
    const off = listen<{ done: number; total: number | null }>("app-update-progress", (e) => setGot(e.payload));
    return () => {
      void off.then((f) => f());
    };
  }, []);

  const download = useCallback(async () => {
    if (waiting?.version === version) return waiting.file;
    setPhase({ at: "downloading" });
    try {
      const file = await api.appUpdateDownload();
      waiting = { version, file };
      return file;
    } finally {
      setGot(null);
    }
  }, [version]);

  /** `why`: Android's own words if it refused to install. */
  const save = useCallback((file: PhoneOpen, why?: string) => {
    waiting = null;
    setPhase({ ...saveUpdateOnPhone(file), why });
  }, []);

  /** Whether the user is still on this page; if not, tells them where the update waits. */
  const here = useCallback(async () => {
    await onScreen();
    if (mounted.current) return true;
    toast(t("upd.waiting"));
    return false;
  }, [t, toast]);

  const install = useCallback(async () => {
    try {
      let file = await download();
      if (!(await here())) return;
      if (!localStorage.getItem(NOTIFY_ASKED)) {
        localStorage.setItem(NOTIFY_ASKED, "1");
        await askNotifications();
      }
      const prepare = () => {
        setPhase({ at: "preparing" });
        return prepareInstall(file.path, (done, total) => setGot({ done, total }));
      };
      let ready = await prepare();
      if (ready === "gone") {
        // The profile was closed since the download, and the file with it.
        waiting = null;
        file = await download();
        ready = await prepare();
        if (ready === "gone") throw new Error(t("upd.notInstalled"));
      }
      setGot(null);
      if (ready === "refused") {
        waiting = null;
        setPhase({ at: "refused" });
        return;
      }
      if (ready !== "prepared") return save(file, ready.failed);
      if (!(await here())) return cancelInstall();
      // From here on a dialog covers the app, so nothing can be typed after the snapshot.
      setPhase({ at: "installing" });
      await api.setSetting(SNAPSHOT_KEY, comeBackHere());
      const notice = { title: t("upd.done", { v: version }), text: t("upd.doneText"), group: t("upd.title") };
      const { end, reason } = await commitInstall(notice, () => setPhase({ at: "confirm" }));
      // Still here, so the snapshot has no use; later it would bring back an old draft.
      if (end !== "done") await api.setSetting(SNAPSHOT_KEY, null);
      if (end === "cancelled") setPhase({ at: "cancelled", file });
      else if (end === "failed") save(file, reason);
      else setPhase({ at: "idle" });
    } catch (e) {
      waiting = null;
      setGot(null);
      cancelInstall();
      setPhase({ at: "error", why: errorMessage(e) });
    }
  }, [download, here, save, t, version]);

  const start = useCallback(() => {
    if (installAllowed()) void install();
    else setPhase({ at: "ask" });
  }, [install]);

  // Back after Android closed the app while the user was allowing it to install: go on with what they had started.
  const resumed = useRef(false);
  useEffect(() => {
    const r = recall<Resume>(RESUME);
    if (resumed.current || !r) return;
    resumed.current = true;
    remember(RESUME, null);
    // eslint-disable-next-line react-hooks/set-state-in-effect -- continues the user's action once, after a restart
    if (r.version === version && Date.now() - r.at < RESUME_MS) start();
  }, [start, version]);

  const allow = async () => {
    try {
      // Android may close the app when the switch is turned on, so the way back is saved first.
      remember(RESUME, { version, at: Date.now() } satisfies Resume);
      await api.setSetting(SNAPSHOT_KEY, comeBackHere());
      const ok = await askInstallAllowed();
      remember(RESUME, null);
      await api.setSetting(SNAPSHOT_KEY, null);
      if (ok) void install();
      else setPhase({ at: "stillDenied" });
    } catch (e) {
      remember(RESUME, null);
      setPhase({ at: "error", why: errorMessage(e) });
    }
  };
  const saveInstead = async () => {
    try {
      save(await download());
    } catch (e) {
      setPhase({ at: "error", why: errorMessage(e) });
    }
  };

  const mb = (n: number) => (n / 1048576).toFixed(1);
  const busy = phase.at === "downloading" || phase.at === "preparing" || phase.at === "installing";
  const asking = phase.at === "ask" || phase.at === "stillDenied";
  return (
    <>
      {asking ? (
        <div className="inset stack" style={{ padding: "12px 14px", gap: 8 }}>
          {phase.at === "stillDenied" && (
            <span role="alert" className="error-text">
              {t("upd.stillDenied")}
            </span>
          )}
          <span>{t("upd.allowText")}</span>
          <div className="row wrap" style={{ gap: 8 }}>
            <button className="btn primary" onClick={() => void allow()}>
              {t("upd.allow")}
            </button>
            <button className="btn" onClick={() => void saveInstead()}>
              {t("upd.saveFile")}
            </button>
          </div>
        </div>
      ) : (
        <div>
          <button className="btn primary" disabled={busy} onClick={start}>
            <Icon name="download" size={16} />
            {t(phase.at === "downloading" ? "upd.downloading" : busy ? "upd.installing" : "upd.install")}
          </button>
        </div>
      )}
      {busy && got && (
        <span className="muted tabular">
          {phase.at === "preparing"
            ? t("upd.preparing", { done: mb(got.done), total: mb(got.total ?? 0) })
            : got.total
              ? t("upd.progress", { done: mb(got.done), total: mb(got.total) })
              : t("upd.progressNoTotal", { done: mb(got.done) })}
        </span>
      )}
      {phase.at === "confirm" && <span role="status">{t("upd.confirm")}</span>}
      {phase.at === "cancelled" && (
        <div className="stack" style={{ gap: 8 }}>
          <span role="status">{t("upd.cancelled")}</span>
          <div>
            <button className="btn sm" onClick={() => void saveInstead()}>
              {t("upd.saveFile")}
            </button>
          </div>
        </div>
      )}
      {(phase.at === "saved" || phase.at === "shared") && (
        <>
          {phase.why !== undefined && (
            <span role="alert" className="error-text" style={{ userSelect: "text" }}>
              {t("upd.notInstalled")} {phase.why}
            </span>
          )}
          <span role="status">{phase.at === "saved" ? t("upd.saved", { file: phase.name }) : t("upd.shared")}</span>
        </>
      )}
      {(phase.at === "refused" || phase.at === "error") && (
        <span role="alert" className="error-text" style={{ userSelect: "text" }}>
          {phase.at === "refused" ? t("upd.refused") : phase.why}
        </span>
      )}
      {phase.at === "installing" && (
        <Modal title={t("upd.installing")} onClose={() => {}}>
          <p style={{ margin: 0 }}>{t("upd.installingText")}</p>
        </Modal>
      )}
    </>
  );
}
