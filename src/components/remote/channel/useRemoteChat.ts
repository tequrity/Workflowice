// The conversation and the agent's screen of a channel on another computer, read again while the page is visible.
import { useCallback, useEffect, useRef, useState } from "react";
import { errorMessage, type FeedItem } from "../../../api";
import { remote, type RemoteOps } from "../../../api/remote";
import { askedSession, isLeftBehind, pinOf, setPin } from "../../../lib/flowChat";
import { channelKey, codeOf, joinFeed } from "../../../lib/remoteFlow";
import { noteFault } from "../../../lib/remoteStore";

export type RemoteScreen = RemoteOps["screen"][1]["screen"];

/** While the agent works, and while nothing happens. */
const FAST = 1000;
const SLOW = 4000;

/** Run `f` again and again while the page is visible, never two at once, and at once when it is shown again. */
function useWhileVisible(f: () => Promise<unknown>, every: number, on: boolean) {
  useEffect(() => {
    if (!on) return;
    let alive = true;
    let busy = false;
    let timer: ReturnType<typeof setTimeout>;
    const tick = async () => {
      if (busy) return;
      clearTimeout(timer);
      busy = true;
      if (document.visibilityState === "visible") await f().catch(() => {});
      busy = false;
      if (alive) timer = setTimeout(() => void tick(), every);
    };
    const shown = () => {
      if (document.visibilityState === "visible") void tick();
    };
    void tick();
    document.addEventListener("visibilitychange", shown);
    return () => {
      alive = false;
      clearTimeout(timer);
      document.removeEventListener("visibilitychange", shown);
    };
  }, [f, every, on]);
}

type Known = { session: string | null; stamp: string | null; offset: number; items: FeedItem[] };
const NOTHING: Known = { session: null, stamp: null, offset: 0, items: [] };

/** `online`: the computer can be asked; what is here stays on the screen meanwhile. */
export function useRemoteFeed(computer: string, uid: string, online: boolean, working: boolean) {
  const key = channelKey(computer, uid);
  const [state, setState] = useState({
    items: [] as FeedItem[],
    session: null as string | null,
    supported: true,
    loaded: false,
    earlier: false,
    fresh: false,
    error: null as string | null,
  });
  const known = useRef<Known>(NOTHING);
  // Answers come one after another; asking for earlier items waits for the reading in progress.
  const queue = useRef<Promise<unknown>>(Promise.resolve());

  const read = useCallback(
    async (before: number | null) => {
      for (;;) {
        const pin = pinOf(key);
        const k = known.current;
        const v = await remote.call(computer, "feed", {
          channel: uid,
          session: askedSession(pin),
          stamp: before === null ? k.stamp : null,
          have: k.offset + k.items.length,
          before,
        });
        if (pinOf(key) !== pin) continue; // another session was chosen meanwhile
        if (isLeftBehind(pin, v.session)) {
          known.current = NOTHING;
          setState({ ...NOTHING, supported: v.supported, loaded: true, earlier: false, fresh: true, error: null });
          return;
        }
        if (pin && "fresh" in pin && v.session) setPin(key, undefined);
        const same = v.session === k.session;
        // Earlier items of a conversation that is no longer the one on the screen.
        if (before !== null && !same) return;
        const base = same ? k : { ...NOTHING, offset: v.start };
        const { offset, items } = v.items ? joinFeed(base, v.start, v.items) : base;
        known.current = { session: v.session, stamp: before === null ? v.stamp : k.stamp, offset, items };
        setState((s) => {
          const next = { ...s, items, session: v.session, supported: v.supported, loaded: true };
          Object.assign(next, { earlier: offset > 0, fresh: false, error: null });
          // Most readings bring nothing new: nothing to draw then.
          return (Object.keys(next) as (keyof typeof next)[]).every((k) => next[k] === s[k]) ? s : next;
        });
        // Newer items that didn't fit into one answer.
        const more = before === null && !!v.items?.length && offset + items.length < v.total;
        if (!more) return;
        known.current.stamp = null;
      }
    },
    [computer, uid, key],
  );
  const load = useCallback(
    (before: number | null = null) => {
      const next = queue.current.then(() => read(before));
      queue.current = next.catch(() => {});
      return next.catch((e) => {
        noteFault(computer, e);
        if (codeOf(e) !== "remote_offline") setState((s) => ({ ...s, loaded: true, error: errorMessage(e) }));
        if (before !== null) throw e;
      });
    },
    [read, computer],
  );
  const poll = useCallback(() => load(), [load]);
  useWhileVisible(poll, working ? FAST : SLOW, online);
  const earlier = useCallback(() => load(known.current.offset), [load]);
  return { ...state, refresh: poll, showEarlier: earlier };
}

/** The agent's screen as text; `null` until it is known or while the channel doesn't run. */
export function useRemoteScreen(computer: string, uid: string, on: boolean) {
  const [screen, setScreen] = useState<RemoteScreen | null>(null);
  // Answers may come out of order: an older screen must not replace a newer one.
  const order = useRef({ asked: 0, shown: 0 });
  const refresh = useCallback(async (): Promise<RemoteScreen | null> => {
    const mine = ++order.current.asked;
    try {
      const s = await remote.call(computer, "screen", { channel: uid });
      if (mine < order.current.shown) return s;
      order.current.shown = mine;
      setScreen((old) => (old?.hash === s.hash && old.lines.join("\n") === s.lines.join("\n") ? old : s));
      return s;
    } catch (e) {
      noteFault(computer, e);
      return null;
    }
  }, [computer, uid]);
  useWhileVisible(refresh, FAST, on);
  return { screen: on ? screen : null, refresh };
}
