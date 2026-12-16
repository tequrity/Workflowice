// "Agent is waiting for you": works on any app page. If the user is already looking at that channel in a focused
// window, do not disturb; otherwise play a sound, show a system notification and flash the taskbar.
import { isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow, UserAttentionType } from "@tauri-apps/api/window";
import { isPermissionGranted, requestPermission, sendNotification } from "@tauri-apps/plugin-notification";
import { useEffect, useRef } from "react";
import { api, type FlowStatus } from "../api";
import { useT } from "../i18n";
import { shouldNotify } from "../lib/flow";
import { playSound, soundSetting } from "../lib/sounds";
import { useApp } from "../state/app";

export function FlowNotifier() {
  const t = useT();
  const { page, settings } = useApp();
  const ctx = useRef({ page, settings, t });
  useEffect(() => {
    ctx.current = { page, settings, t };
  }, [page, settings, t]);

  useEffect(() => {
    if (!isTauri()) return;
    const off = listen<FlowStatus>("flow-status", async (e) => {
      if (e.payload.kind !== "waiting") return;
      const { page, settings, t } = ctx.current;
      const watching = page === "flow" && settings.flowOpen === e.payload.id && document.hasFocus();
      if (!shouldNotify(watching)) return;
      const ch = (await api.flowChannels().catch(() => [])).find((c) => c.id === e.payload.id);
      const volume = typeof settings.volume === "number" ? settings.volume : 0.7;
      // The "theme sound" resolves according to the window's current style.
      void playSound(soundSetting(settings.agentSound), volume, "agent");
      void getCurrentWindow()
        .requestUserAttention(UserAttentionType.Informational)
        .catch(() => {});
      if (settings.flowNotify === false) return;
      try {
        if (!(await isPermissionGranted()) && (await requestPermission()) !== "granted") return;
        sendNotification({
          title: t("flow.waitingTitle", { name: ch?.name ?? "Flow" }),
          body: e.payload.message || t("flow.waitingBody"),
        });
      } catch {
        /* no notifications: the sound and badge remain */
      }
    });
    return () => {
      void off.then((f) => f());
    };
  }, []);
  return null;
}
