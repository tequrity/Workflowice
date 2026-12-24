// The Android side of updating the app by itself (SelfUpdate.kt): the "Install unknown apps" switch, copying the APK
// into an installer session, and handing it to Android. What the user sees is in components/PhoneUpdate.

/** Mirrors the answers of SelfUpdate.kt. */
type Answer = {
  state:
    | "allowed"
    | "denied"
    | "asked"
    | "preparing"
    | "prepared"
    | "refused"
    | "gone"
    | "confirm"
    | "done"
    | "cancelled"
    | "failed";
  done?: number;
  total?: number;
  reason?: string;
};
/** How it ended, if Android didn't replace the app (then the page is gone). */
export type InstallResult = { end: "done" | "cancelled" | "failed"; reason: string };

declare global {
  interface Window {
    /** Android only. */
    WfUpdate?: {
      allowed(): boolean;
      askAllowed(): void;
      askNotifications(): void;
      prepare(path: string): void;
      commit(title: string, text: string, group: string): void;
      cancel(): void;
    };
    __wfUpdate?: (answer: Answer) => void;
  }
}

/** One step: `start` asks Android, `take` returns a value once an answer ends the step. A new step replaces the old. */
function step<T>(start: () => void, take: (a: Answer) => T | undefined): Promise<T> {
  return new Promise((resolve, reject) => {
    window.__wfUpdate = (a) => {
      const v = take(a);
      if (v === undefined) return;
      delete window.__wfUpdate;
      resolve(v);
    };
    try {
      start();
    } catch (e) {
      delete window.__wfUpdate;
      reject(e);
    }
  });
}

export const installAllowed = () => window.WfUpdate?.allowed() ?? false;

/** Opens Android's switch. Android may close the app when it is turned on, and then this never resolves. */
export const askInstallAllowed = () =>
  step(
    () => window.WfUpdate!.askAllowed(),
    (a) => (a.state === "allowed" ? true : a.state === "denied" ? false : undefined),
  );

/** The notification after an update is the way back into the app; from Android 13 on it needs a permission. */
export const askNotifications = () =>
  step(
    () => window.WfUpdate!.askNotifications(),
    (a) => (a.state === "asked" ? true : undefined),
  );

/** Checks the APK (same app, same key, not older) and copies it to the installer; `gone`: there is no such file. */
export const prepareInstall = (path: string, progress: (done: number, total: number) => void) =>
  step<"prepared" | "refused" | "gone" | { failed: string }>(
    () => window.WfUpdate!.prepare(path),
    (a) => {
      if (a.state === "preparing") progress(a.done ?? 0, a.total ?? 0);
      if (a.state === "prepared" || a.state === "refused" || a.state === "gone") return a.state;
      if (a.state === "failed") return { failed: a.reason ?? "" };
      return undefined;
    },
  );

/** Android replaces the app, at once or after `onConfirm` (its own window with a question). */
export const commitInstall = (notice: { title: string; text: string; group: string }, onConfirm: () => void) =>
  step<InstallResult>(
    () => window.WfUpdate!.commit(notice.title, notice.text, notice.group),
    (a) => {
      if (a.state === "confirm") onConfirm();
      if (a.state === "done" || a.state === "cancelled" || a.state === "failed")
        return { end: a.state, reason: a.reason ?? "" };
      return undefined;
    },
  );

export const cancelInstall = () => window.WfUpdate?.cancel();

/** Resolves when the app is on screen: Android doesn't let an app in the background open the confirmation window. */
export function onScreen(): Promise<void> {
  if (document.visibilityState !== "hidden") return Promise.resolve();
  return new Promise((resolve) => {
    const seen = () => {
      if (document.visibilityState === "hidden") return;
      document.removeEventListener("visibilitychange", seen);
      resolve();
    };
    document.addEventListener("visibilitychange", seen);
  });
}
