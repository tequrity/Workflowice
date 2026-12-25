// Where the own agent's conversations live: on this computer (api.local…) or on another one (remote Flow). The chat
// draws both the same way.
import { listen } from "@tauri-apps/api/event";
import {
  api,
  type LocalAsk,
  type LocalConversation,
  type LocalDecision,
  type LocalEvent,
  type LocalMessage,
} from "../api";
import { remote, type RemoteHappened } from "../api/remote";

type WithoutChannel<T> = T extends unknown ? Omit<T, "channel" | "conversation"> : never;
export type OwnEvent =
  | WithoutChannel<LocalEvent>
  /** Another computer may have changed the list or the open conversation. */
  | { kind: "changed" }
  /** Something was missed: read everything again. */
  | { kind: "reload" };

export type OwnSource = {
  list(): Promise<LocalConversation[]>;
  history(conversation: string): Promise<LocalMessage[]>;
  busy(): Promise<{ busy: boolean; conversation: string | null; ask: { id: number; ask: LocalAsk } | null }>;
  /** Returns the conversation: a new one for `null`. */
  send(conversation: string | null, text: string): Promise<string>;
  answer(ask: number, d: LocalDecision): Promise<unknown>;
  stop(): Promise<unknown>;
  /** `null`: conversations can't be deleted from here. */
  remove: ((conversation: string) => Promise<unknown>) | null;
  listen(f: (e: OwnEvent) => void): () => void;
};

export function localSource(id: number): OwnSource {
  return {
    list: () => api.localConversations(id).then((r) => r.list),
    history: (c) => api.localHistory(c),
    busy: async () => {
      const b = await api.localBusy();
      const a = b.asks.find((x) => x.channel === id);
      return {
        busy: b.channels.includes(id),
        conversation: b.conversations[id] ?? null,
        ask: a ? { id: a.id, ask: a.ask } : null,
      };
    },
    send: (c, text) => api.localSend(id, c, text),
    answer: (ask, d) => api.localAnswer(ask, d),
    stop: () => api.localTurnStop(id),
    remove: (c) => api.localDelete(c),
    listen: (f) => {
      const offs = [
        listen("local-sync", () => f({ kind: "changed" })),
        listen<LocalEvent>("local-agent", (e) => {
          if (e.payload.channel === id) f(e.payload);
        }),
      ];
      return () => offs.forEach((o) => void o.then((g) => g()));
    },
  };
}

/** The most messages read from another computer, whatever it says it has. */
const MAX_MESSAGES = 20_000;

/** `on`: how to hear what happens there (lib/remoteStore). */
export function remoteSource(
  computer: string,
  channel: string,
  on: (f: (computer: string, e: RemoteHappened) => void) => () => void,
): OwnSource {
  return {
    list: async () => {
      const { conversations } = await remote.call(computer, "ownConversations", { channel });
      return conversations.map((c) => ({
        id: c.id,
        title: c.title,
        branchOf: null,
        updatedAt: c.updated,
        count: c.count,
        busyElsewhere: c.busyElsewhere,
      }));
    },
    history: async (conversation) => {
      const all: LocalMessage[] = [];
      for (;;) {
        const p = await remote.call(computer, "ownHistory", { channel, conversation, from: all.length });
        all.push(...p.messages);
        if (!p.messages.length || all.length >= Math.min(p.total, MAX_MESSAGES)) return all;
      }
    },
    busy: async () => {
      const b = await remote.call(computer, "ownBusy", {});
      const turn = b.turns.find((x) => x.channel === channel);
      const a = b.asks.find((x) => x.channel === channel);
      return { busy: !!turn, conversation: turn?.conversation ?? null, ask: a ? { id: a.id, ask: a.ask } : null };
    },
    send: async (conversation, text) =>
      (await remote.call(computer, "ownSend", { channel, conversation, text })).conversation,
    answer: (ask, verdict) => remote.call(computer, "ownAnswer", { channel, ask, verdict }),
    stop: () => remote.call(computer, "ownStop", { channel }),
    remove: null,
    listen: (f) =>
      on((from, e) => {
        if (from !== computer) return;
        if (e.kind === "reload") f({ kind: "reload" });
        else if (e.kind === "ownAgent" && e.channel === channel) f(e.event ?? { kind: "reload" });
      }),
  };
}
