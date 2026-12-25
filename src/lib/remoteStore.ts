// The person's other computers and the Flow channels on them: one shared state for the channel list, the phone's Flow,
// the badge and the notifications. A computer is watched from the moment Flow is opened until the profile is locked, so
// "the agent waits for you" is seen on other pages too. Nothing is watched before that.
import { isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useSyncExternalStore } from "react";
import { errorMessage } from "../api";
import {
  remote,
  REMOTE_EVENT,
  type RemoteChannel,
  type RemoteComputer,
  type RemoteHappened,
  type RemoteLevel,
  type RemoteNews,
} from "../api/remote";
import { isAndroid } from "./platform";
import { codeOf } from "./remoteFlow";

export type Contact =
  /** Not known yet: the first connection. */
  | "connecting"
  | "online"
  /** Was online; the connection is being restored. */
  | "waiting"
  /** Doesn't answer. */
  | "offline"
  /** The person has to confirm their presence. */
  | "confirm"
  /** The computer doesn't let this device in (any more), or the two have different versions. */
  | "closed";

export type Station = {
  computer: RemoteComputer;
  contact: Contact;
  level: RemoteLevel;
  /** `null`: not known yet. Kept while the connection is being restored. */
  channels: RemoteChannel[] | null;
  /** Why the channels couldn't be read. */
  error: string | null;
};

/** Its content may be on the screen. Not before the person has confirmed their presence, and not after that lapsed. */
export const isOpen = (s: Station | null): boolean => s?.contact === "online" || s?.contact === "waiting";

type State = {
  /** `null`: the list hasn't been read yet. */
  stations: Station[] | null;
};

let state: State = { stations: null };
let started = false;
/** Grows with every lock, so that an answer for the previous profile isn't taken for the next one. */
let life = 0;
const listeners = new Set<() => void>();
const happened = new Set<(computer: string, e: RemoteHappened) => void>();

function set(next: State) {
  state = next;
  listeners.forEach((l) => l());
}

function patch(id: string, p: Partial<Station>) {
  if (!state.stations) return;
  set({ stations: state.stations.map((s) => (s.computer.id === id ? { ...s, ...p } : s)) });
}

export const stationOf = (id: string | null): Station | null =>
  state.stations?.find((s) => s.computer.id === id) ?? null;

const reading = new Map<string, "now" | "again">();

/** Read the channels of a computer. Calls made meanwhile become one more reading. */
export async function refreshChannels(id: string): Promise<void> {
  if (reading.has(id)) {
    reading.set(id, "again");
    return;
  }
  const mine = life;
  reading.set(id, "now");
  try {
    do {
      reading.set(id, "now");
      const { channels } = await remote.call(id, "channels", {});
      if (mine !== life) return;
      patch(id, { channels, error: null, contact: "online" });
    } while (reading.get(id) === "again");
  } catch (e) {
    if (mine !== life) return;
    const code = codeOf(e);
    if (code === "remote_confirm") patch(id, { contact: "confirm", channels: null });
    else if (code === "remote_no_access" || code === "remote_version")
      patch(id, { contact: "closed", channels: null, error: errorMessage(e) });
    else patch(id, { error: errorMessage(e) });
  } finally {
    if (mine === life) reading.delete(id);
  }
}

/** The list of computers again: one was added, forgotten, or its level changed. */
export async function refreshComputers(): Promise<void> {
  const mine = life;
  const list = await remote.computers();
  if (mine !== life) return;
  const had = state.stations ?? [];
  set({
    stations: list.map((computer) => {
      const old = had.find((s) => s.computer.id === computer.id);
      return old
        ? { ...old, computer, level: computer.level }
        : { computer, contact: "connecting", level: computer.level, channels: null, error: null };
    }),
  });
  for (const c of list) if (!had.some((s) => s.computer.id === c.id)) void watch(c.id);
}

async function watch(id: string): Promise<void> {
  const mine = life;
  try {
    await remote.watch(id);
  } catch (e) {
    if (mine === life) patch(id, { contact: "offline", error: errorMessage(e) });
  }
}

function onNews(n: RemoteNews) {
  const s = stationOf(n.computer);
  if (!s) return;
  if (n.type === "state") {
    switch (n.state) {
      case "online":
        patch(n.computer, { contact: "online", error: null });
        void refreshChannels(n.computer);
        break;
      case "waiting": {
        const was = s.contact === "online" || s.contact === "waiting";
        patch(n.computer, { contact: was ? "waiting" : "offline" });
        break;
      }
      case "confirm":
        // What was on the screen stays there no longer than the right to see it.
        patch(n.computer, { contact: "confirm", channels: null });
        break;
      case "closed":
        patch(n.computer, { contact: "closed", channels: null });
        break;
    }
    return;
  }
  const e = n.event;
  if (e.kind === "level") patch(n.computer, { level: e.level });
  // Seen here or there: no need to wait for the list.
  if (e.kind === "channel" && e.what === "waiting" && s.channels)
    patch(n.computer, { channels: s.channels.map((c) => (c.uid === e.channel ? { ...c, waiting: true } : c)) });
  if (e.kind !== "ownAgent") void refreshChannels(n.computer);
  happened.forEach((f) => f(n.computer, e));
}

/** After this long without the person the computers want the presence confirmed anew (`IDLE` in `remote/host`). */
const AWAY_LONG = 15 * 60_000;

/** The person is back after a long time: only the computer knows whether the confirmation still holds, so ask it first. */
function askAnew() {
  for (const s of state.stations ?? []) {
    if (!isOpen(s)) continue;
    patch(s.computer.id, { channels: null });
    void retryComputer(s.computer.id);
  }
}

/** A connection that stays broken for this long is shown as "not on the network". */
const GIVE_UP = 20_000;
const broken = new Map<string, number>();

function ageContacts() {
  for (const s of state.stations ?? []) {
    if (s.contact !== "waiting") broken.delete(s.computer.id);
    else {
      const since = broken.get(s.computer.id) ?? Date.now();
      broken.set(s.computer.id, since);
      if (Date.now() - since >= GIVE_UP) {
        broken.delete(s.computer.id);
        patch(s.computer.id, { contact: "offline", channels: null });
      }
    }
  }
}

let stop: (() => void) | null = null;

/** Begin to watch the computers (the person opened Flow). Does nothing if it is already on. */
export function startRemote(): void {
  if (started || !isTauri()) return;
  started = true;
  const mine = life;
  const off = listen<RemoteNews>(REMOTE_EVENT, (e) => {
    if (mine === life) onNews(e.payload);
  });
  const timer = setInterval(ageContacts, 2000);
  // Android freezes an app in the background and its connections die unnoticed; back on the screen, ask again at once.
  let left = Date.now();
  const back = () => {
    if (document.visibilityState === "hidden") left = Date.now();
    else if (Date.now() - left >= AWAY_LONG) askAnew();
    else void remote.wake().catch(() => {});
  };
  if (isAndroid()) document.addEventListener("visibilitychange", back);
  stop = () => {
    clearInterval(timer);
    document.removeEventListener("visibilitychange", back);
    void off.then((f) => f());
  };
  // Listening first: the first news come right after `watch`.
  void off
    .then(() => refreshComputers())
    .catch(() => {
      if (mine === life) set({ stations: [] });
    });
}

/** The profile is locked: forget everything about its computers. The core ends the connections by itself. */
export function resetRemote(): void {
  life++;
  started = false;
  stop?.();
  stop = null;
  reading.clear();
  broken.clear();
  set({ stations: null });
}

/** Ask a computer again now ("Try again"). */
export async function retryComputer(id: string): Promise<void> {
  const mine = life;
  patch(id, { contact: "connecting", error: null });
  await remote.wake().catch(() => {});
  try {
    const p = await remote.probe(id);
    if (mine !== life) return;
    patch(id, { level: p.level, contact: p.confirm ? "confirm" : "online" });
    // A watch that was refused before has ended.
    await watch(id);
    if (!p.confirm) await refreshChannels(id);
  } catch (e) {
    if (mine !== life) return;
    const denied = ["remote_no_access", "remote_version"].includes(codeOf(e));
    patch(id, { contact: denied ? "closed" : "offline", channels: null, error: errorMessage(e) });
  }
}

/** The person has confirmed their presence. */
export function confirmed(id: string): void {
  patch(id, { contact: "online" });
  void refreshChannels(id);
}

/** An operation failed: if it was because of the access, the page has to show that, not only an error. */
export function noteFault(id: string, e: unknown): void {
  const code = codeOf(e);
  if (code === "remote_confirm") patch(id, { contact: "confirm", channels: null });
  else if (code === "remote_no_access") patch(id, { contact: "closed", channels: null, error: errorMessage(e) });
}

/** Mark a channel as seen at once, without waiting for the computer. */
export function markSeen(id: string, uid: string): void {
  const s = stationOf(id);
  if (s?.channels?.some((c) => c.uid === uid && c.unread))
    patch(id, { channels: s.channels.map((c) => (c.uid === uid ? { ...c, unread: false } : c)) });
}

/** Hear what happens on the computers. Returns how to stop. */
export function onRemote(f: (computer: string, e: RemoteHappened) => void): () => void {
  happened.add(f);
  return () => {
    happened.delete(f);
  };
}

const subscribe = (l: () => void) => {
  listeners.add(l);
  return () => {
    listeners.delete(l);
  };
};

/** The computers. `watch`: begin to watch them, if nobody did. */
export function useStations(watchThem = false): Station[] | null {
  useEffect(() => {
    if (watchThem) startRemote();
  }, [watchThem]);
  return useSyncExternalStore(subscribe, () => state.stations);
}

/** Agents that wait for the person on other computers. */
export function useRemoteWaiting(): number {
  return useSyncExternalStore(subscribe, () =>
    (state.stations ?? []).reduce((n, s) => n + (s.channels ?? []).filter((c) => c.waiting).length, 0),
  );
}
