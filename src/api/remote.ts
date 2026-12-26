// Remote Flow: the person's other computers, and this computer as one that lets other devices in. Mirrors
// src-tauri/src/remote/wire.rs (operations, answers, events) and the commands around it. Every operation is checked by
// the computer it is sent to; nothing here decides who may do what.
import { Channel, invoke } from "@tauri-apps/api/core";
import type {
  AgentSession,
  FeedItem,
  FlowUsage,
  HubFirewall,
  LocalAsk,
  LocalDecision,
  LocalEvent,
  LocalMessage,
} from "./index";
import { sendBytes } from "./bytes";

export type RemoteLevel = "none" | "view" | "control";
export type RemoteKind = "phone" | "computer";

// ── This computer lets others in (Settings, desktop only) ───────────────────

/** A device that waits for the person's answer. `name` is what it calls itself. */
export type RemoteRequest = {
  id: string;
  name: string;
  kind: RemoteKind;
  words: [string, string, string, string];
  /** It has access already; the answer replaces it. */
  known: boolean;
};
export type RemotePairing = {
  /** For a phone: the QR and its text. */
  svg: string | null;
  text: string | null;
  /** For a computer: what to type there. */
  address: string | null;
  code: string | null;
  until: number;
  request: RemoteRequest | null;
  /** Why nobody was let in. */
  ended: "expired" | "tooManyAttempts" | "refused" | "gone" | "kindChanged" | "revokedKey" | "failed" | null;
};
export type RemoteDevice = {
  id: number;
  name: string;
  kind: RemoteKind;
  level: RemoteLevel;
  added: number;
  lastSeen: number | null;
  revoked: number | null;
  /** Connections open now. */
  connections: number;
};
export type RemoteHostState = {
  on: boolean;
  running: boolean;
  error: string | null;
  port: number | null;
  /** The port the firewall should let through; another one than `port` while some program holds it. */
  usualPort: number | null;
  /** A device has got in on this port before: the firewall lets at least one network through. */
  reached: boolean;
  addresses: string[];
  pairing: RemotePairing | null;
  devices: RemoteDevice[];
  /** Somebody floods the list of revoked devices: the person should look at who is connected to sync. */
  listFull: boolean;
};
export type RemoteLogWord =
  | "on"
  | "off"
  | "paired"
  | "connected"
  | "confirmed"
  | "notConfirmed"
  | "refused"
  | "terminal"
  | "read"
  | "search"
  | "channels"
  | "start"
  | "stop"
  | "message"
  | "key"
  | "answer"
  | "files"
  | "upload"
  | "level"
  | "revoked"
  | "revokedElsewhere";
export type RemoteLogRow = { at: number; device: number | null; name: string; what: RemoteLogWord; count: number };

/** No payload: read `remoteHost.state()` again. */
export const REMOTE_HOST_CHANGED = "remote-host-changed";

export const remoteHost = {
  state: () => invoke<RemoteHostState>("remote_host_state"),
  switch: (on: boolean) => invoke<void>("remote_host_switch", { on }),
  /** Open a window for a phone (QR) or for a computer (address and code); it is then in `state().pairing`. */
  pair: (phone: boolean) => invoke<void>("remote_host_pair", { phone }),
  pairCancel: () => invoke<void>("remote_host_pair_cancel"),
  /** `request`: the id of the request in `state().pairing`. */
  approve: (request: string, level: "view" | "control") => invoke<void>("remote_host_approve", { request, level }),
  refuse: (request: string) => invoke<void>("remote_host_refuse", { request }),
  setLevel: (device: number, level: RemoteLevel) => invoke<void>("remote_host_set_level", { device, level }),
  revoke: (device: number) => invoke<void>("remote_host_revoke", { device }),
  /** Ends every session; the devices may come back. Returns how many there were. */
  disconnectAll: () => invoke<number>("remote_host_disconnect_all"),
  /** Commands that let devices through this computer's firewall; `null` while access is off. */
  /** `code`: for a computer that joins by a code. */
  firewall: (code: boolean) => invoke<Omit<HubFirewall, "port"> | null>("remote_host_firewall", { code }),
  log: () => invoke<RemoteLogRow[]>("remote_host_log"),
};

// ── Another computer ────────────────────────────────────────────────────────

/** `id` is what every call below takes as `computer`. */
export type RemoteComputer = { id: string; name: string; level: RemoteLevel; added: number; lastSeen: number | null };
/** `confirm`: the person must confirm their presence before anything else. */
export type RemoteProbe = { ms: number; level: RemoteLevel; confirm: boolean };
/** How confirming the person's presence ended; the same names as in src-tauri/src/remote/presence.rs. */
export type PresenceEnd =
  | "confirmed"
  | "cancelled"
  /** Too many wrong fingers: for half a minute, and until the phone is unlocked with its code. */
  | "lockout"
  | "lockoutLong"
  /** No screen lock; no fingerprint on Android 9 and 10, where only that will do; the phone can't at all. */
  | "noLock"
  | "noFingerprint"
  | "unsupported"
  /** The key is no longer valid: add the computer again. */
  | "keyLost"
  /** Android closed the question; another question is open. */
  | "interrupted"
  | "busy"
  /** The computer didn't accept it: too late, or it knows another key of this phone. */
  | "rejected"
  | "failed";
/** `problem`: what has to be put right first. `code`: the screen lock will do, too, not only a fingerprint. */
export type PresenceState = { problem: PresenceEnd | null; code: boolean };
export type RemoteOffer = { name: string; words: [string, string, string, string] };

export type RemoteChannel = {
  uid: string;
  name: string;
  /** `null`: a plain terminal, or a command of the person's own. */
  agent: string | null;
  /** Can be watched and stopped, but not started from afar. */
  ownCommand: boolean;
  /** Relative to the projects folder; `null`: outside of it. */
  folder: string | null;
  running: boolean;
  unread: boolean;
  waiting: boolean;
  exit: number | null;
};
export type RemoteEntry = { name: string; path: string; dir: boolean };
/** A piece of a long text. Ask for the next with `offset: next`; a different `hash` means the text has changed. */
export type RemotePart = { text: string; next: number | null; hash: string };
export type RemoteGitRemote = {
  name: string;
  url: string;
  reachable: boolean;
  missingBranch: boolean;
  ahead: number | null;
  behind: number | null;
  newerUnknown: boolean;
  missingTags: string[];
};
export type RemoteHit = {
  id: string;
  project: string;
  started: string | null;
  at: string | null;
  person: boolean;
  turn: number;
  snippet: string;
  mark: [number, number];
};
export type RemoteStart = { continue: object } | { new: object } | { session: { id: string } };

/** Each operation: what it takes and what it answers. */
export type RemoteOps = {
  status: [object, { status: { level: RemoteLevel; confirm: boolean; addrs: string[] } }];
  // Level "view".
  channels: [object, { channels: { channels: RemoteChannel[] } }];
  agents: [object, { agents: { agents: { id: string; name: string; compacts: boolean }[] } }];
  sessions: [
    { channel: string },
    { sessions: { supported: boolean; sessions: AgentSession[]; contextTokens: number | null } },
  ];
  feed: [
    { channel: string; session: string | null; stamp: string | null; have: number; before: number | null },
    {
      feed: {
        supported: boolean;
        session: string | null;
        stamp: string | null;
        total: number;
        start: number;
        items: FeedItem[] | null;
      };
    },
  ];
  feedImage: [{ channel: string; session: string; reference: string; offset: number }, { text: { part: RemotePart } }];
  screen: [
    { channel: string },
    {
      screen: {
        cols: number;
        rows: number;
        cursor: [number, number] | null;
        lines: string[];
        hash: string;
        asks: boolean;
      };
    },
  ];
  files: [{ path: string }, { files: { entries: RemoteEntry[]; cut: boolean } }];
  readFile: [{ path: string; offset: number }, { text: { part: RemotePart } }];
  git: [
    { path: string; remotes: boolean },
    {
      git: {
        local: {
          branch: string | null;
          head: string | null;
          changed: number;
          untracked: number;
          tags: string[];
        } | null;
        remotes: RemoteGitRemote[] | null;
      };
    },
  ];
  diff: [
    { channel: string; offset: number },
    {
      diff: {
        base: string | null;
        commits: number;
        files: { path: string; added: number | null; removed: number | null; untracked: boolean }[];
        truncated: boolean;
        /** `null`: not in git. */
        patch: RemotePart | null;
      };
    },
  ];
  usage: [{ channel: string; days: number }, { usage: { rows: FlowUsage[] } }];
  search: [{ query: string }, { hits: { hits: RemoteHit[] } }];
  conversation: [
    { id: string; from: number },
    {
      conversation: {
        project: string;
        started: string | null;
        total: number;
        turns: { person: boolean; at: string | null; text: string; actions: string[] }[];
      };
    },
  ];
  ownConversations: [
    { channel: string },
    {
      ownConversations: {
        project: string;
        conversations: { id: string; title: string; updated: number; count: number; busyElsewhere: boolean }[];
      };
    },
  ];
  ownHistory: [
    { channel: string; conversation: string; from: number },
    { ownHistory: { total: number; messages: LocalMessage[] } },
  ];
  ownBusy: [
    object,
    {
      ownBusy: {
        turns: { channel: string; conversation: string }[];
        asks: { channel: string; id: number; ask: LocalAsk }[];
      };
    },
  ];
  // Level "control".
  createChannel: [{ name: string; agent: string | null; folder: string }, { channel: { channel: RemoteChannel } }];
  renameChannel: [{ channel: string; name: string }, { channel: { channel: RemoteChannel } }];
  reorderChannels: [{ channels: string[] }, Done];
  deleteChannel: [{ channel: string }, Done];
  start: [{ channel: string; cols: number; rows: number; from: RemoteStart; restart: boolean }, Done];
  stop: [{ channel: string }, Done];
  compact: [{ channel: string }, Done];
  /** `files`: what `upload` returned. Error `remote_agent_asks` while the agent asks a question. */
  sendMessage: [{ channel: string; text: string; files: string[] }, Done];
  pasteFiles: [{ channel: string; files: string[] }, Done];
  /** `screen`: the hash of the screen the person answers. */
  pressKey: [{ channel: string; key: string; screen: string }, Done];
  interrupt: [{ channel: string; hard: boolean }, Done];
  makeFolder: [{ path: string; name: string }, { entry: { entry: RemoteEntry } }];
  newNote: [{ path: string; name: string }, { entry: { entry: RemoteEntry } }];
  renameFile: [{ path: string; name: string }, { entry: { entry: RemoteEntry } }];
  trashFile: [{ path: string }, Done];
  ownSend: [{ channel: string; conversation: string | null; text: string }, { ownSent: { conversation: string } }];
  ownAnswer: [{ channel: string; ask: number; verdict: LocalDecision }, Done];
  ownStop: [{ channel: string }, Done];
};
type Done = { done: object };
/** What is inside an answer, whatever its name. */
type Inside<A> = A[keyof A];

export type RemoteHappened =
  | {
      kind: "channel";
      channel: string;
      what: "start" | "exit" | "unread" | "waiting" | "seen";
      code: number | null;
      message: string | null;
    }
  | { kind: "channels" }
  /** `event: null`: too large to send, read the conversation again. */
  | { kind: "ownAgent"; channel: string; conversation: string; event: LocalEvent | null }
  | { kind: "level"; level: RemoteLevel }
  /** The stream has begun, or some events were lost: read everything again. */
  | { kind: "reload" };
export type RemoteNews =
  | { type: "event"; computer: string; event: RemoteHappened }
  | { type: "state"; computer: string; state: "online" | "waiting" | "confirm" | "closed" };

/** Payload: `RemoteNews`. Comes only for watched computers. */
export const REMOTE_EVENT = "remote-event";

/** The first byte of a terminal message; the rest is what `attach` of a local channel gives after its own first byte. */
export const REMOTE_TERM = {
  /** Header as in `readAttach` (lib/flow.ts), then the screen. */
  screen: 0,
  output: 1,
  /** Columns and rows, 2 bytes each, little-endian. */
  size: 2,
  /** Input wasn't taken: this device may only watch. */
  refused: 3,
  end: 4,
  /** No connection; it is being restored. */
  waiting: 5,
  /** The person has to confirm their presence; the terminal then goes on by itself. */
  confirm: 6,
  closed: 7,
} as const;

export const remote = {
  computers: () => invoke<RemoteComputer[]>("remote_computers"),
  /** One computer; ask about several at once and show whoever answers first. */
  probe: (computer: string) => invoke<RemoteProbe>("remote_probe", { computer }),
  /** `name`: what this device calls itself, "" for its usual name. A phone's key for confirming comes from the core. */
  pairQr: (text: string, name: string) => invoke<RemoteOffer>("remote_pair_start", { text, name }),
  pairCode: (address: string, code: string, name: string) =>
    invoke<RemoteOffer>("remote_pair_start", { address, code, name }),
  /**
   * The words are the same. Waits for the person at the computer. Error `remote_pair_again`: this device was revoked
   * and has new keys now: pair from the beginning.
   */
  pairConfirm: () => invoke<RemoteComputer>("remote_pair_confirm"),
  pairCancel: () => invoke<void>("remote_pair_cancel"),
  /** One operation; the error codes begin with `remote_`. After `remote_unknown` it isn't known whether it was done. */
  call: async <K extends keyof RemoteOps>(computer: string, op: K, args: RemoteOps[K][0]) => {
    const answer = await invoke<RemoteOps[K][1]>("remote_call", { computer, op: { [op]: args } });
    return Object.values(answer)[0] as Inside<RemoteOps[K][1]>;
  },
  /** Phone: whether it can confirm that the person is there. Use lib/presence.ts. */
  presenceState: () => invoke<PresenceState>("remote_presence_state"),
  /** Phone: Android asks the person and the core tells the computer. Use lib/presence.ts. */
  presence: (computer: string) => invoke<PresenceEnd>("remote_presence", { computer }),
  attach: (
    computer: string,
    channel: string,
    seen: { epoch: number; end: number } | null,
    sink: Channel<ArrayBuffer | number[]>,
  ) => invoke<number>("remote_attach", { computer, channel, seen, sink }),
  /** `typed`: by the person. `false` for what xterm answers to a program by itself: it must not count as presence. */
  input: (terminal: number, data: string, typed: boolean) => invoke<void>("remote_input", { terminal, data, typed }),
  resize: (terminal: number, cols: number, rows: number) => invoke<void>("remote_resize", { terminal, cols, rows }),
  /**
   * The page has drawn this many bytes of `attach`'s messages, whole with their first byte. Call it from the callback of
   * xterm's `write`: a computer stops sending when the page is 1 MiB behind.
   */
  drawn: (terminal: number, bytes: number) => invoke<void>("remote_drawn", { terminal, bytes }),
  detach: (terminal: number) => invoke<void>("remote_detach", { terminal }),
  watch: (computer: string) => invoke<void>("remote_watch", { computer }),
  unwatch: (computer: string) => invoke<void>("remote_unwatch", { computer }),
  /** Returns the file's name for `sendMessage` and `pasteFiles`. */
  upload: (computer: string, channel: string, name: string, bytes: Uint8Array) =>
    sendBytes<string>("remote_upload", bytes, {
      "x-computer": computer,
      "x-channel": channel,
      "x-name": encodeURIComponent(name),
    }),
  /** `hash`: of the text the person began with. Returns the new one. */
  saveText: (computer: string, path: string, hash: string, text: string) =>
    invoke<string>("remote_save_text", { computer, path, hash, text }),
  /** The app is back on screen (Android calls it by itself, too). */
  wake: () => invoke<void>("remote_wake"),
  disconnect: (computer: string) => invoke<void>("remote_disconnect", { computer }),
  forget: (computer: string) => invoke<void>("remote_forget", { computer }),
};
