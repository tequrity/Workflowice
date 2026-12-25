// Confirming on the phone that the person is there: the hardware key signs a number from the computer after a
// fingerprint or the screen lock. The key, what it signs and the signature never pass through the page: it only asks
// the core and learns how it ended (src-tauri/src/remote/presence.rs, PresencePlugin.kt).
import { remote, type PresenceEnd } from "../api/remote";
import type { Key } from "../i18n";

/** Every way it can end. `error`: the computer or the way to it, not the person or the phone; nobody was asked. */
export type Presence = { end: PresenceEnd } | { end: "error"; error: unknown };

/** What the person reads about it; `null`: there is nothing to say. */
export const PRESENCE_TEXT: Record<PresenceEnd, Key | null> = {
  confirmed: null,
  cancelled: null,
  lockout: "pair.lockout",
  lockoutLong: "pair.lockoutLong",
  noLock: "pair.noLock",
  noFingerprint: "pair.noFinger",
  unsupported: "pair.unsupported",
  keyLost: "pair.keyLost",
  interrupted: "pair.interrupted",
  busy: "pair.busy",
  rejected: "pair.rejected",
  failed: "pair.notConfirmed",
};

/** Whether this phone can confirm at all, without asking the person. */
export const presenceState = () => remote.presenceState();

/** Ask the person to confirm their presence for `computer` (its id). Never throws. */
export async function confirmPresence(computer: string): Promise<Presence> {
  try {
    return { end: await remote.presence(computer) };
  } catch (error) {
    return { end: "error", error };
  }
}
