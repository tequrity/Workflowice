// Which channel of which computer is open, and what the pages remember about it.
import type { RemoteChannel } from "../api/remote";
import { channelKey, hasChat } from "./remoteFlow";
import { stationOf } from "./remoteStore";
import { recall, remember } from "./snapshot";

export type RemotePick = { computer: string; uid: string | null };

const FOLD = "remote.fold";
export const foldedOf = (): string[] => recall<string[]>(FOLD) ?? [];
export function toggleFold(id: string): string[] {
  const now = foldedOf();
  const next = now.includes(id) ? now.filter((x) => x !== id) : [...now, id];
  remember(FOLD, next.length ? next : null);
  return next;
}

/** Chat or terminal of a channel. */
export function remoteViewOf(computer: string, c: RemoteChannel): "chat" | "term" {
  if (!hasChat(c)) return "term";
  if (c.agent === "local") return "chat";
  return recall<"chat" | "term">(`remote.view.${channelKey(computer, c.uid)}`) ?? "chat";
}
export const setRemoteView = (computer: string, uid: string, v: "chat" | "term"): void =>
  remember(`remote.view.${channelKey(computer, uid)}`, v);

/** The channel open right now, for "don't disturb": the person sees it already. */
let watched: RemotePick | null = null;
export const setWatched = (p: RemotePick | null): void => {
  watched = p;
};
export const isWatched = (computer: string, uid: string): boolean =>
  watched?.computer === computer && watched.uid === uid && !!stationOf(computer);
