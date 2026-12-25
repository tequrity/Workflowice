// What the person looks at must not change by itself: a tap or a key meant for one channel would go to another. So a
// choice the app made for the person holds like their own.
import { useEffect, useState } from "react";
import type { RemoteChannel } from "../api/remote";
import { pickChannel } from "./remoteFlow";

/**
 * The channel to show of `list`: the chosen one, else the one shown so far, else a first pick, made once per computer.
 * `null` with a list that isn't empty: the channel that was shown is gone, and the person has to choose.
 */
export function useHeldChannel(
  computer: string,
  list: RemoteChannel[] | null,
  chosen: string | null | undefined,
): RemoteChannel | null {
  const [shown, setShown] = useState<Record<string, string>>({});
  if (!list) return null;
  const by = (uid: string | null | undefined) => (uid ? list.find((c) => c.uid === uid) : undefined);
  const pick = by(chosen) ?? by(shown[computer]) ?? (computer in shown ? null : pickChannel(list, null));
  // While rendering, so that no frame shows anything else.
  if (pick && shown[computer] !== pick.uid) setShown({ ...shown, [computer]: pick.uid });
  return pick;
}

/** `true` once `what` has stayed the same for a moment: a button that has just changed its meaning isn't pressed yet. */
export function useSteady(what: string | null, ms = 500): boolean {
  const [steady, setSteady] = useState<string | null>(null);
  useEffect(() => {
    const t = setTimeout(() => setSteady(what), ms);
    return () => clearTimeout(t);
  }, [what, ms]);
  return what !== null && steady === what;
}
