// Other devices' access to Flow on this computer, one copy for the whole window: the chip in the top card and Settings
// read it from here, so the core is asked once per change (event REMOTE_HOST_CHANGED), not by every component.
import { isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useSyncExternalStore } from "react";
import { REMOTE_HOST_CHANGED, remoteHost, type RemoteHostState, type RemoteRequest } from "../api/remote";
import { SETTINGS_TAB_KEY } from "./flow";
import { isAndroid } from "./platform";

/** `answered`: the request the person has already allowed; the core keeps it in `state` until the device is let in. */
export type RemoteAccess = { state: RemoteHostState | null; answered: string | null };

const EMPTY: RemoteAccess = { state: null, answered: null };
let now = EMPTY;
const listeners = new Set<() => void>();
let stop: (() => void) | null = null;
let asked = 0;
let last: Promise<void> = Promise.resolve();

function set(next: RemoteAccess) {
  now = next;
  listeners.forEach((l) => l());
}

async function read(mine: number): Promise<void> {
  // An error means there is no open profile: nothing to show.
  const state = await remoteHost.state().catch(() => null);
  if (mine !== asked) return last;
  if (stop) set({ ...now, state });
}

/** Read the state again. Of several answers on the way only the latest question's counts; all wait for that one. */
export function refreshRemoteAccess(): Promise<void> {
  last = read(++asked);
  return last;
}

function start() {
  const off = listen(REMOTE_HOST_CHANGED, () => void refreshRemoteAccess());
  stop = () => void off.then((f) => f()).catch(() => {});
  // Again once the listener is in place: a change in between would be missed.
  void off.then(refreshRemoteAccess).catch(() => {});
  void refreshRemoteAccess();
}

function subscribe(l: () => void) {
  listeners.add(l);
  // Only computers let others in: a phone has nothing to ask about.
  if (!stop && isTauri() && !isAndroid()) start();
  return () => {
    listeners.delete(l);
    // Switching pages replaces the top card, and the next one subscribes at once. When nobody does, the profile is
    // locked, and the next profile must not see this one's devices.
    setTimeout(() => {
      if (listeners.size || !stop) return;
      stop();
      stop = null;
      asked++;
      now = EMPTY;
    });
  };
}

export const useRemoteAccess = (): RemoteAccess => useSyncExternalStore(subscribe, () => now);

/** The request the person still has to answer. */
export function waitingRequest({ state, answered }: RemoteAccess): RemoteRequest | null {
  const r = state?.pairing?.request ?? null;
  return r && r.id !== answered ? r : null;
}

export const connectedDevices = (state: RemoteHostState | null) =>
  (state?.devices ?? []).filter((d) => d.connections > 0);

/** Allow the request with this very id. The core refuses an id it doesn't hold, so another request can't be meant. */
export async function allowRequest(id: string, level: "view" | "control"): Promise<void> {
  set({ ...now, answered: id });
  try {
    await remoteHost.approve(id, level);
  } catch (e) {
    set({ ...now, answered: null });
    void refreshRemoteAccess();
    throw e;
  }
}

const OPEN_TAB = "wf-settings-tab";

/** Open "Settings → Access to Flow" from anywhere, also when Settings is open on another section. */
export function openAccessSettings(setPage: (p: "settings") => void) {
  sessionStorage.setItem(SETTINGS_TAB_KEY, "access");
  setPage("settings");
  window.dispatchEvent(new Event(OPEN_TAB));
}

/** For an open Settings page: `f` runs when somebody asks for another section. */
export function onSettingsTab(f: () => void): () => void {
  window.addEventListener(OPEN_TAB, f);
  return () => window.removeEventListener(OPEN_TAB, f);
}

/** "9:41" until `until`; "0:00" when it is over. */
export function timeLeft(until: number, at: number): string {
  const s = Math.max(0, Math.ceil((until - at) / 1000));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}
