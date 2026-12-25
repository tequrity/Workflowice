// Lives as long as the profile is open: "the agent waits for you" from other computers, on any page. Everything known
// about the computers is dropped when the profile is locked.
import { getCurrentWindow, UserAttentionType } from "@tauri-apps/api/window";
import { isPermissionGranted, requestPermission, sendNotification } from "@tauri-apps/plugin-notification";
import { useEffect, useRef } from "react";
import { useT } from "../../i18n";
import { shouldNotify } from "../../lib/flow";
import { isAndroid } from "../../lib/platform";
import { isWatched } from "../../lib/remotePick";
import { onRemote, resetRemote, stationOf } from "../../lib/remoteStore";
import { playSound, soundSetting } from "../../lib/sounds";
import { useApp } from "../../state/app";

export function RemoteNotifier() {
  const t = useT();
  const { settings } = useApp();
  const ctx = useRef({ settings, t });
  useEffect(() => {
    ctx.current = { settings, t };
  }, [settings, t]);
  useEffect(() => {
    const off = onRemote(async (computer, e) => {
      if (e.kind !== "channel" || e.what !== "waiting") return;
      const { settings, t } = ctx.current;
      if (!shouldNotify(isWatched(computer, e.channel) && document.hasFocus())) return;
      const s = stationOf(computer);
      const name = s?.channels?.find((c) => c.uid === e.channel)?.name ?? "Flow";
      const volume = typeof settings.volume === "number" ? settings.volume : 0.7;
      void playSound(soundSetting(settings.agentSound), volume, "agent");
      if (!isAndroid())
        void getCurrentWindow()
          .requestUserAttention(UserAttentionType.Informational)
          .catch(() => {});
      if (settings.flowNotify === false) return;
      try {
        if (!(await isPermissionGranted()) && (await requestPermission()) !== "granted") return;
        // Without the agent's words: a phone may show notifications on its lock screen.
        sendNotification({
          title: t("flow.waitingTitle", { name }),
          body: t("remote.onComputer", { name: s?.computer.name ?? "" }),
        });
      } catch {
        /* no notifications: the sound and badge remain */
      }
    });
    return () => {
      off();
      resetRemote();
    };
  }, []);
  return null;
}
