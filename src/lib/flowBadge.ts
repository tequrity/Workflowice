// Badge on the "Flow" item in the left menu: how many agents are waiting for the user and whether a channel ended with
// an error the user has not seen yet. Updated by channel events; viewing the channel clears the failure.
import { isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useSyncExternalStore } from "react";
import { api, type FlowChannel, type FlowStatus } from "../api";
import { navBadge } from "./flow";
import { isAndroid } from "./platform";

let channels: FlowChannel[] = [];
const seenFailed = new Set<number>();
const listeners = new Set<() => void>();
let snapshot = { waiting: 0, failed: false };

function recompute() {
  snapshot = navBadge(channels, seenFailed);
  listeners.forEach((l) => l());
}

export async function refreshFlowBadge(): Promise<void> {
  try {
    channels = await api.flowChannels();
  } catch {
    return;
  }
  recompute();
}

/** The user viewed the channel: its failure is no longer flagged. */
export function markChannelSeen(id: number): void {
  seenFailed.add(id);
  channels = channels.map((c) => (c.id === id ? { ...c, unread: false, waiting: false } : c));
  recompute();
}

export function useFlowBadge(): { waiting: number; failed: boolean } {
  useEffect(() => {
    // A phone has no channels of its own.
    if (!isTauri() || isAndroid()) return;
    void refreshFlowBadge();
    const off = listen<FlowStatus>("flow-status", (e) => {
      if (e.payload.kind === "start") seenFailed.delete(e.payload.id);
      void refreshFlowBadge();
    });
    const offList = listen("channels-changed", () => void refreshFlowBadge());
    return () => {
      void off.then((f) => f());
      void offList.then((f) => f());
    };
  }, []);
  return useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => snapshot,
  );
}
