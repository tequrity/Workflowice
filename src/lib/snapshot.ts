/**
 * Seamless restart after an update: live state that isn't stored anywhere else (the open page, the settings tab, an
 * unfinished message) is kept here in memory. Before an update it is written into the profile settings (encrypted, like
 * everything in the profile, and not in localStorage), and after login it is restored once and erased. The chat draft
 * also survives navigating between pages this way.
 */
export const SNAPSHOT_KEY = "resumeSnapshot";
/** Only in a snapshot: Settings on a phone opens the section `settingsTab` once instead of the list of sections. */
export const OPEN_SECTION = "settingsOpen";

const live = new Map<string, unknown>();

export function remember(key: string, value: unknown) {
  if (value === "" || value == null) live.delete(key);
  else live.set(key, value);
}

export function recall<T>(key: string): T | undefined {
  return live.get(key) as T | undefined;
}

export function snapshot(): Record<string, unknown> {
  return Object.fromEntries(live);
}

/** A new profile login: drop the previous session's state and restore the snapshot (if any). */
export function restore(saved: unknown) {
  live.clear();
  if (saved && typeof saved === "object" && !Array.isArray(saved)) {
    for (const [k, v] of Object.entries(saved)) remember(k, v);
  }
}
