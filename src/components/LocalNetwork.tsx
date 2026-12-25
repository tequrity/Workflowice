// Local network access on Android 17+: the explanation before Android's question, and what to say after a refusal.
// Elsewhere access is always granted and none of this shows up.
import { useCallback, useEffect, useRef, useState } from "react";
import { api, type SyncView } from "../api";
import { useT, type Key } from "../i18n";
import { askLocalNetwork, localNetworkGranted, needsLocalNetwork, openLocalNetworkSettings } from "../lib/localNetwork";
import { Modal } from "./ui";

/** Asked once on this device without the user starting anything; after that only when they press a button. */
export const LOCAL_NETWORK_ASKED = "wf.localNetworkAsked";

/**
 * `ensure(addresses)` before contacting them: `true` right away if no permission is needed, otherwise explains, asks
 * Android and tells whether it was granted. Render `dialog` somewhere on the page. `why`: what the network is needed for.
 */
export function useLocalNetwork(why: Key = "net.why") {
  const t = useT();
  const [answer, setAnswer] = useState<((go: boolean) => void) | null>(null);
  const ensure = useCallback(async (addresses: readonly string[]): Promise<boolean> => {
    if (!needsLocalNetwork(addresses)) return true;
    const go = await new Promise<boolean>((resolve) => setAnswer(() => resolve));
    setAnswer(null);
    localStorage.setItem(LOCAL_NETWORK_ASKED, "1");
    return go && (await askLocalNetwork()).granted;
  }, []);
  const dialog = answer && (
    <Modal
      title={t("net.title")}
      onClose={() => answer(false)}
      footer={
        <>
          <button className="btn" onClick={() => answer(false)}>
            {t("net.later")}
          </button>
          <button className="btn primary" onClick={() => answer(true)}>
            {t("common.next")}
          </button>
        </>
      }
    >
      <p style={{ margin: 0 }}>{t(why)}</p>
    </Modal>
  );
  return { ensure, dialog };
}

/** After a refusal: what doesn't work and how to allow it. */
export function LocalNetworkNotice({ onGranted, text = "net.denied" }: { onGranted: () => void; text?: Key }) {
  const t = useT();
  const [blocked, setBlocked] = useState(false);
  const [gone, setGone] = useState(false);
  const granted = useRef(onGranted);
  useEffect(() => {
    granted.current = onGranted;
  });
  // The user may have allowed it in Android settings and come back.
  useEffect(() => {
    const seen = () => {
      if (document.visibilityState === "hidden" || !localNetworkGranted()) return;
      setGone(true);
      granted.current();
    };
    document.addEventListener("visibilitychange", seen);
    return () => document.removeEventListener("visibilitychange", seen);
  }, []);
  const allow = async () => {
    const r = await askLocalNetwork();
    setGone(r.granted);
    setBlocked(r.blocked);
    if (r.granted) onGranted();
  };
  if (gone) return null;
  return (
    <div className="stack" style={{ gap: 8 }} role="status" data-testid="local-network-off">
      <span className="small error-text">{t(text)}</span>
      {blocked && <span className="small">{t("net.path")}</span>}
      <div>
        <button className="btn sm" onClick={() => (blocked ? openLocalNetworkSettings() : void allow())}>
          {t(blocked ? "net.settings" : "net.allow")}
        </button>
      </div>
    </div>
  );
}

/** Every address this device's sync may contact. */
export const syncAddresses = (v: SyncView): string[] => [
  ...v.addresses,
  ...(v.direct && v.direct.state !== "off" ? (v.direct.addresses ?? []) : []),
];

/** A phone that already syncs with a private address (it was updated to Android 17 or got a new app version). */
export function LocalNetworkGate() {
  const { ensure, dialog } = useLocalNetwork();
  useEffect(() => {
    if (localNetworkGranted() || localStorage.getItem(LOCAL_NETWORK_ASKED)) return;
    let live = true;
    api
      .syncStatus()
      .then(async (v) => {
        if (!live || !v.connected || !needsLocalNetwork(syncAddresses(v))) return;
        if (await ensure(syncAddresses(v))) await api.syncNow();
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [ensure]);
  return dialog;
}
