// Git state of Flow folders: one shared cache for channels and the projects folder. Local state is refreshed often
// because it is fast; servers (`git ls-remote`, up to 10 s) every 5 minutes, on returning to the window (at most once a
// minute) and via the button.
import { useEffect, useSyncExternalStore } from "react";
import { api, type GitState } from "../api";
import { mergeGit } from "./flow";

const LOCAL_EVERY = 30_000;
const REMOTE_EVERY = 5 * 60_000;
const REMOTE_ON_FOCUS_AFTER = 60_000;

type Entry = { state?: GitState; remoteAt: number; checking: boolean };
const cache = new Map<string, Entry>();
const inFlight = new Set<string>();
const listeners = new Set<() => void>();
let version = 0;

function emit() {
  version++;
  listeners.forEach((l) => l());
}
function entry(dir: string): Entry {
  let e = cache.get(dir);
  if (!e) {
    e = { remoteAt: 0, checking: false };
    cache.set(dir, e);
  }
  return e;
}

/** Check folders. `remotes` — servers too; `force` — even if just checked. */
export async function refreshGit(dirs: string[], remotes: boolean, force = false): Promise<void> {
  const now = Date.now();
  await Promise.all(
    [...new Set(dirs)].map(async (dir) => {
      const e = entry(dir);
      const withRemotes = remotes && (force || now - e.remoteAt >= REMOTE_ON_FOCUS_AFTER);
      const key = `${dir}\n${withRemotes}`;
      if (inFlight.has(key)) return;
      inFlight.add(key);
      if (withRemotes) {
        e.checking = true;
        emit();
      }
      try {
        const s = await api.flowGit(dir, withRemotes);
        e.state = mergeGit(e.state, s);
        if (withRemotes) e.remoteAt = Date.now();
      } catch {
        /* the folder disappeared or there is no git — the state is simply not shown */
      } finally {
        inFlight.delete(key);
        if (withRemotes) e.checking = false;
        emit();
      }
    }),
  );
}

export function gitOf(dir: string): Entry | undefined {
  return cache.get(dir);
}

/** Subscribe to folder state and keep it fresh while the component is on screen. */
export function useGit(dirs: string[]): number {
  const v = useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => version,
  );
  const key = [...new Set(dirs)].sort().join("\n");
  useEffect(() => {
    const list = key ? key.split("\n") : [];
    if (!list.length) return;
    void refreshGit(list, true);
    const local = setInterval(() => void refreshGit(list, false), LOCAL_EVERY);
    const remote = setInterval(() => void refreshGit(list, true, true), REMOTE_EVERY);
    const focus = () => void refreshGit(list, true);
    window.addEventListener("focus", focus);
    return () => {
      clearInterval(local);
      clearInterval(remote);
      window.removeEventListener("focus", focus);
    };
  }, [key]);
  return v;
}
