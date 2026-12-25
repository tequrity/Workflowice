// Typed core calls (Tauri commands from src-tauri/src/commands).
import { announceDone } from "./done";
import { asLang, translate, type Lang } from "../i18n";
import { invoke, convertFileSrc, isTauri, type Channel } from "@tauri-apps/api/core";
import { sendBytes } from "./bytes";

/** A task whose timer has been running since a previous day. */
export type Overnight = { id: number; title: string; day: string; since: number };
export type OvernightAction = "pause" | "done" | "keep";

export type ProfileMeta = {
  id: string;
  login: string;
  name: string;
  color: string;
  storageDir?: string;
  createdAt: number;
};
export type DataProblem =
  | { kind: "missing"; path: string }
  | { kind: "busy"; path: string; host: string; since: number }
  | { kind: "older"; path: string; ours: string; newest: string; host: string };
export type ProfilesView = {
  profiles: ProfileMeta[];
  lastProfile: string | null;
  unlocked: string | null;
  problem?: DataProblem | null;
};
export type DataInfo = { dir: string; portable: boolean; changeable: boolean; custom: boolean };
export type DirInfo = { target: string; hasData: boolean; profiles: string[] };
export type ImportCandidate = {
  id: string;
  login: string;
  name: string;
  color: string;
  importedChange: number;
  localChange: number | null;
};
export type ImportReport = { added: number; replaced: number; backup: string | null };
export type AppInfo = { version: string; dataDir: string; portable: boolean };
/** `uiLang: ""` means no language chosen yet (first run): the UI uses the system language. */
export type AppSettings = { uiLang: Lang | ""; closeToTray: boolean; theme: string };
export type Attachment = {
  id: string;
  messageId: number | null;
  day: string;
  name: string;
  mime: string;
  size: number;
  kind: "image" | "file" | "link" | "sound" | "avatar";
  url: string | null;
  createdAt: number;
};
export type Interval = { start: number; end: number | null };
export type TaskState = "running" | "paused" | "done";
export type Task = {
  id: number;
  messageId: number | null;
  title: string;
  day: string;
  state: TaskState;
  createdAt: number;
  doneAt: number | null;
  intervals: Interval[];
  /** Planner event timer: the entry was started from the planner. */
  eventId?: number | null;
};
export type Message = {
  /** Cancelled: the text is struck through, sub-items stay as they were. */
  cancelled?: boolean;
  id: number;
  day: string;
  createdAt: number;
  kind: "text" | "event";
  body: string;
  /** Marker (emoji or symbols), visual only; not included in reports. */
  mark: string;
  eventId: number | null;
  attachments: Attachment[];
  task: Task | null;
  /** Process steps of the entry (from its task, if time was tracked on it). */
  steps: Step[];
};
export type Report = { day: string; content: string; updatedAt: number | null };
export type ReportVersion = { id: number; day: string; content: string; savedAt: number };
export type EventStatus = "planned" | "in_progress" | "done" | "missed";
/** "In progress" state timer: `doneMs` accumulated, the current span runs from `since`. */
export type EventTimer = { taskId: number; state: "running" | "paused" | "done"; doneMs: number; since: number | null };
export type Reminder = { id: number; offsetMin: number; fireAt: number; fired: boolean };
export type Comment = { id: number; eventId: number; body: string; createdAt: number; updatedAt: number };
export type PlannerEvent = {
  id: number;
  title: string;
  kind: "event" | "countdown";
  startAt: number;
  day: string;
  status: EventStatus;
  createdAt: number;
  updatedAt: number;
  /** Recurring event: series, rule (daily | weekdays | weekly | monthly) and last day. */
  seriesId: number | null;
  repeat: Repeat | null;
  repeatUntil: string | null;
  /** Event created from a note (the "Remind" button). */
  noteId?: string | null;
  reminders: Reminder[];
  comments: Comment[];
  timer?: EventTimer | null;
};
export type Repeat = "daily" | "weekdays" | "weekly" | "monthly";
/** For a recurring event: change or delete only this one, or this and following ones. */
export type SeriesScope = "one" | "following";
export type ProcessItem = {
  /** Cancelled: the name is struck through. */
  cancelled?: boolean;
  refType: "message" | "task" | "event";
  refId: number;
  title: string;
  day: string;
  state: string;
  steps: number;
  messageId: number | null;
  editTitle?: string | null;
  mark?: string;
};
export type Step = {
  id: number;
  refType: string;
  refId: number;
  parentId: number | null;
  position: number;
  title: string;
  body: string;
  createdAt: number;
  updatedAt: number;
};
export type DayStats = {
  day: string;
  tasksCreated: number;
  tasksDone: number;
  messages: number;
  taskTimeMs: number;
  workTimeMs: number;
  eventsDone: number;
  eventsMissed: number;
  eventsPlanned: number;
};
/** A task on a single-day timeline: spans within the day, in ms. */
export type DayTask = {
  id: number;
  title: string;
  channelId: number | null;
  done: boolean;
  parts: [number, number][];
  totalMs: number;
};
/** Agent work in a channel for a day. */
export type AgentDay = { day: string; channelId: number; name: string; activeMs: number; commits: number };
export type FlowAgent = { id: string; name: string };
/** The own agent (local model): settings, see `local_commands.rs`. */
export type LocalConfig = {
  source: "local" | "remote";
  modelDir: string;
  modelFile: string;
  context: number;
  variant: string;
  serverPath: string;
  extra: string;
  remoteUrl: string;
  remoteModel: string;
  remoteContext: number;
  allowWrites: boolean;
  allowCommands: boolean;
};
export type LocalStatus =
  | { state: "stopped" }
  | { state: "installing"; done: number; total: number | null }
  | { state: "loading" }
  | { state: "ready"; model: string; context: number }
  | { state: "failed"; message: string; log: string[] };
export type LocalInfo = {
  config: LocalConfig;
  status: LocalStatus;
  models: string[];
  variant: string;
  variantSize: number;
  installed: boolean;
  remoteKey: boolean;
};
/** A message of the own agent's conversation, in the OpenAI chat format. */
export type LocalMessage = {
  role: "user" | "assistant" | "tool" | "system";
  content: string | null;
  reasoning_content?: string;
  tool_calls?: { id: string; function: { name: string; arguments: string } }[];
  tool_call_id?: string;
};
export type LocalAsk =
  { type: "write"; path: string; diff: string; created: boolean } | { type: "command"; command: string };
export type LocalUsage = { prompt: number; completion: number; speed: number | null; context: number };
/** An own-agent conversation in a channel's list (see `store/local_messages.rs`). */
export type LocalConversation = {
  id: string;
  title: string;
  branchOf: string | null;
  updatedAt: number;
  count: number;
  /** A turn is running in it on another of the person's computers. */
  busyElsewhere: boolean;
};
export type LocalConversations = { project: string; auto: string; manual: boolean; list: LocalConversation[] };
/** Conversation sync between the person's own computers (`local/peers.rs`). */
export type LocalPeer = { id: string; name: string; addr: string; online: boolean; lastSync: number | null };
/** A computer that asks to be let in; name and address are its own claim. `old` — a version that cannot show its key. */
export type LocalPeerRequest = { id: string; name: string; key: string; addr: string; old: boolean };
export type LocalPeers = {
  on: boolean;
  discovery: boolean;
  addresses: string[];
  /** The beginning of this computer's key, for comparing with a request on another one. */
  key: string;
  peers: LocalPeer[];
  requests: LocalPeerRequest[];
  /** Computers removed on any of the person's computers; `by` is that computer's own claim and may be empty. */
  removed: { name: string; by: string; at: number }[];
  /** This computer itself was removed, on the computer with this name (may be empty). */
  removedHere: string | null;
  code: string | null;
  /** The last code was withdrawn after too many wrong attempts. */
  codeGuessed: boolean;
  /** A computer with 0.62–0.64 tried to join; it has to be updated first. */
  outdated: boolean;
};
export type LocalEvent = { channel: number; conversation: string } & (
  | { kind: "text"; text: string }
  | { kind: "reasoning"; text: string }
  | { kind: "tool"; name: string }
  | { kind: "message"; message: LocalMessage }
  | { kind: "ask"; id: number; ask: LocalAsk }
  | { kind: "done"; stopped: boolean; usage: LocalUsage | null }
  | { kind: "error"; message: string }
);
export type LocalDecision = "allow" | "allowAll" | "deny";
export type FlowChannel = {
  id: number;
  /** The channel's identity for other devices; never changes. */
  uid: string;
  /** Grows with every edit; sent back when saving, so that a stale edit is refused instead of undoing a newer one. */
  revision: number;
  name: string;
  dir: string;
  agent: string;
  command: string;
  position: number;
  createdAt: number;
  /** The process is running; `exit` is the exit code if it ended but the screen is still kept. */
  running: boolean;
  unread: boolean;
  exit: number | null;
  /** Whether Claude Code in the channel renders a dark (true) or light theme; null if unknown. */
  agentDark?: boolean | null;
  /** The agent is waiting for the user. */
  waiting?: boolean;
  /** Runs inside a tmux session: copy with Shift + selection. */
  tmux?: boolean;
  /** An agent installer is running: when it started (ms). */
  installingSince?: number | null;
};
export type FlowEntry = { name: string; path: string; dir: boolean };
export type FlowListing = { root: string; dir: string; entries: FlowEntry[] };
/** Claude Code folder: the one chosen in the app (empty means system default), the one Claude uses, and whether it exists. */
export type ClaudeDir = { chosen: string; effective: string; available: boolean };

export type AgentStatus = {
  id: string;
  name: string;
  path: string | null;
  version: string | null;
  /** Signed in (a credentials file exists); `null` if the app cannot check. */
  signedIn: boolean | null;
  hasKey: boolean;
  keyEnv: string | null;
  /** Official install command; `null` means manual. `missing` is what is lacking (npm). */
  install: string | null;
  missing: string | null;
};
/** A paste blocked from reaching the agent: only size and circumstances, never the text. */
export type PasteBlocked = { lines: number; chars: number; sinceGestureMs: number | null; focusedMs: number | null };
export type GitLocal = {
  branch: string | null;
  head: string | null;
  changed: number;
  untracked: number;
  tags: string[];
};
export type GitRemote = { name: string; url: string } & (
  | {
      state: "ok";
      missingBranch: boolean;
      ahead: number | null;
      behind: number | null;
      newerUnknown: boolean;
      missingTags: string[];
    }
  | { state: "unreachable"; reason: string }
);
/** Git state of a folder. `remotes: null` means remotes were not checked in this request. */
export type GitState = { dir: string; local: GitLocal | null; remotes: GitRemote[] | null };
export type SearchHit = {
  file: string;
  project: string;
  started: string | null;
  at: string | null;
  person: boolean;
  turn: number;
  snippet: string;
  mark: [number, number];
};
export type ConversationTurn = { person: boolean; at: string | null; text: string; actions: string[] };
export type Conversation = { file: string; project: string; started: string | null; turns: ConversationTurn[] };
export type FlowUsage = {
  day: string;
  model: string;
  requests: number;
  input: number;
  output: number;
  cacheWrite5m: number;
  cacheWrite1h: number;
  cacheRead: number;
};
export type DiffFile = { path: string; added: number | null; removed: number | null; untracked: boolean };
export type SessionDiff = {
  base: string | null;
  commits: number;
  files: DiffFile[];
  patch: string;
  truncated: boolean;
};
export type FlowStatus = {
  id: number;
  /** "seen": no longer waiting for the user, though nobody opened the channel here (e.g. answered another way). */
  kind: "start" | "exit" | "unread" | "waiting" | "seen";
  code: number | null;
  message?: string | null;
};
/** Core error: `message` is already in the app's chosen language (the core builds it from the key); `key` and `params`
 * are the stable text key from `src-tauri/src/i18n/texts.rs` and its variables (`null` means raw text, e.g. another program's output). */
export type ApiError = { code: string; key?: string | null; params?: Record<string, string> | null; message: string };

export function errorMessage(e: unknown): string {
  const m = e && typeof e === "object" && "message" in e ? String((e as ApiError).message) : String(e);
  // Core messages put commands in `backticks` (that is how they read in the log); users see «quotes» instead.
  return m.replace(/`([^`\n]+)`/g, "«$1»");
}
export function errorCode(e: unknown): string | null {
  return e && typeof e === "object" && "code" in e ? String((e as ApiError).code) : null;
}

export type SyncState = "off" | "needsKey" | "syncing" | "ok" | "offline" | "error";
export type SyncStatus = { state: SyncState; message: string | null; lastOk: number | null; filesLeft: number };
/** `source`: where sync comes from: `hub` this PC serves it, `pc` connected to another PC, `null` the server. */
export type SyncView = SyncStatus & {
  connected: boolean;
  server: string | null;
  addresses: string[];
  device: string | null;
  pending: number;
  source?: "hub" | "pc" | null;
  /** The profile is a copy from another installation, disconnected from sync. */
  copied?: boolean;
  /** The direct path (iroh): its state on this device and the node's relay (`public`, `off` or a URL). */
  /** `addresses`: where the node can be reached directly. */
  direct?: { state: DirectState; relay: string | null; addresses?: string[] } | null;
};
export type DirectState = "off" | "unsupported" | "waiting" | "direct" | "relay";
/** State of sync serving from this PC. */
/** Check of a single source address. */
export type Probe = {
  kind: "ok" | "refused" | "timeout" | "unreachable" | "cert" | "denied" | "forbidden" | "other";
  detail?: string;
};
export type Checked = { addr: string; result: Probe };

export type HubStatus = {
  mode: "off" | "server" | "pc" | "hub";
  enabled: boolean;
  running: boolean;
  name: string | null;
  port: number | null;
  portManual: boolean;
  addresses: string[];
  manualAddresses: string[];
  fingerprint: string | null;
  portChanged: { from: number; to: number } | null;
  error: string | null;
  /** APK served to phones; `null` means nothing is published. */
  app: HubApp | null;
};
export type HubApp = { version: string; versionCode: number; size: number };
/** Firewall hint: allow and undo commands (one per line); `none` means no firewall is active, nothing to do. */
export type HubFirewall = {
  port: number | null;
  kind?: "ufw" | "firewalld" | "windows" | "none" | "unknown";
  allow?: string | null;
  undo?: string | null;
};
export type SyncDevice = { id: string; name: string; createdAt: number; seenAt: number; revoked: boolean };

const call = <T>(cmd: string, args?: Record<string, unknown>) => invoke<T>(cmd, args);

/** URL of a decrypted attachment for <img>/<audio> (wffile protocol, see lib.rs). */
export const fileUrl = (id: string) => (isTauri() ? convertFileSrc(id, "wffile") : "");

/** Phone: a decrypted temporary copy of an attachment opened by another app. */
export type PhoneOpen = { path: string; mime: string };
/** A newer phone app on the sync server. */
export type AppRelease = { version: string; size: number };
/** Desktop app update: `installable: false` means a portable build, notify only. */
/** `tried`: this version was already being installed, yet the old one is still running. */
export type DesktopRelease = { version: string; installable: boolean; tried?: boolean };
type AndroidBridge = {
  open(path: string, mime: string): boolean;
  /** "Share" a file. */
  share?(path: string, mime: string): boolean;
  /** Report from the export folder goes to "Downloads/Workflowice/…"; returns a user-facing path or "". */
  saveToDownloads?(path: string): string;
  /**
   * App update goes to "Downloads", and that folder opens. Returns the file's name there, "" if it could not be saved
   * (Android 9), "refused" if the file is not an update of this app.
   */
  saveUpdate?(path: string): string;
};
const bridge = () => (window as unknown as { WfAndroid?: AndroidBridge }).WfAndroid;
const uiLang = () => asLang(document.documentElement.lang);

/** On Android the native bridge hands the copy to another app (FileProvider with a single-file grant); on desktop, nothing. */
export function openOnPhone(f: PhoneOpen | null): void {
  if (!f) return;
  if (!bridge()?.open(f.path, f.mime)) throw new Error(translate(uiLang(), "att.noViewer"));
}

/** "Share" a file on the phone (log, report): the Android system sheet to send or save it. */
export function shareOnPhone(f: PhoneOpen): void {
  if (!bridge()?.share?.(f.path, f.mime)) throw new Error(translate(uiLang(), "share.failed"));
}

/**
 * The spare way to update the phone app, when it may not install the file itself: into "Downloads". Where that isn't
 * possible, the user picks a place in the system sheet. `refused`: the file is not an update of this app.
 */
export function saveUpdateOnPhone(f: PhoneOpen): { at: "saved"; name: string } | { at: "shared" | "refused" } {
  const name = bridge()?.saveUpdate?.(f.path);
  if (name === "refused") return { at: "refused" };
  if (name) return { at: "saved", name };
  shareOnPhone(f);
  return { at: "shared" };
}

/** Report on the phone goes to "Downloads"; a user-facing path or `null` if not possible (Android 9, failure). */
export function saveExportOnPhone(path: string): string | null {
  return bridge()?.saveToDownloads?.(path) || null;
}

export type StartFrom = { kind: "continue" } | { kind: "new" } | { kind: "session"; id: string };
export type AgentSession = { id: string; title: string; started: number | null; updated: number | null; bytes: number };
export type SessionsView = { supported: boolean; sessions: AgentSession[]; contextTokens: number | null };
/** What kind of action an agent's tool call is (its icon and wording in the channel chat). */
export type FeedTool = "run" | "read" | "edit" | "write" | "search" | "web" | "task" | "plan" | "other";
/** One piece of a channel's chat, read from the agent's own session file. */
export type FeedItem =
  | { kind: "person"; text: string; at: number | null; images: string[] }
  | { kind: "agent"; text: string; at: number | null }
  | { kind: "thinking"; text: string }
  | {
      kind: "action";
      id: string;
      tool: FeedTool;
      name: string;
      detail: string;
      /** `null` while it still runs. */
      output: string | null;
      diff: string | null;
      failed: boolean;
      at: number | null;
    }
  | { kind: "note"; note: "compacted" | "interrupted" };
export type FeedView = {
  supported: boolean;
  session: string | null;
  stamp: string | null;
  total: number;
  /** `items` replace the page's items from this index on; `items: null` — nothing changed. */
  start: number;
  items: FeedItem[] | null;
};
export type ChatSource = "chatGpt" | "claudeAi" | "gemini";
export type ChatListing = {
  source: ChatSource;
  chats: { id: string; title: string; updated: number | null; messages: number }[];
};
export type Imported =
  { kind: "session"; id: string } | { kind: "prompt"; text: string } | { kind: "archive"; listing: ChatListing };

export const api = {
  localInfo: () => call<LocalInfo>("local_info"),
  localConfigSave: (config: LocalConfig) => call<void>("local_config_save", { config }),
  localKeySet: (key: string | null) => call<void>("local_key_set", { key }),
  localModels: (dir: string) => call<string[]>("local_models", { dir }),
  localStart: () => call<void>("local_start"),
  localStop: () => call<void>("local_stop"),
  localRemoteModels: (url: string) => call<string[]>("local_remote_models", { url }),
  localConversations: (channel: number) => call<LocalConversations>("local_conversations", { channel }),
  localProjectSet: (channel: number, project: string) => call<void>("local_project_set", { channel, project }),
  localHistory: (conversation: string) => call<LocalMessage[]>("local_history", { conversation }),
  localDelete: (conversation: string) => call<void>("local_delete", { conversation }),
  localBusy: () =>
    call<{
      channels: number[];
      conversations: Record<number, string>;
      asks: { id: number; channel: number; ask: LocalAsk }[];
    }>("local_busy"),
  /** Starts a turn; returns the conversation (a new one when `conversation` is null). */
  localSend: (channel: number, conversation: string | null, text: string) =>
    call<string>("local_send", { channel, conversation, text }),
  localPeers: () => call<LocalPeers>("local_peers"),
  localPeersOn: (on: boolean) => call<LocalPeers>("local_peers_on", { on }),
  localPairStart: () => call<string>("local_pair_start"),
  localPairCancel: () => call<void>("local_pair_cancel"),
  localPairJoin: (code: string, address: string | null) => call<string>("local_pair_join", { code, address }),
  localPeerAllow: (id: string) => call<void>("local_peer_allow", { id }),
  localPeerRefuse: (id: string) => call<void>("local_peer_refuse", { id }),
  localPeerForget: (id: string) => call<void>("local_peer_forget", { id }),
  localPeerAddress: (id: string, address: string) => call<void>("local_peer_address", { id, address }),
  localTurnStop: (channel: number) => call<void>("local_turn_stop", { channel }),
  localAnswer: (id: number, decision: LocalDecision) => call<void>("local_answer", { id, decision }),
  flowAgents: () => call<FlowAgent[]>("flow_agents"),
  flowChannels: () => call<FlowChannel[]>("flow_channels"),
  flowCreateChannel: (name: string, dir: string, agent: string, command: string) =>
    call<FlowChannel>("flow_channel_save", { id: null, revision: null, name, dir, agent, command }),
  /** `revision` is the one the person was editing: if the channel has changed since, the edit is refused. */
  flowEditChannel: (id: number, revision: number, name: string, dir: string, agent: string, command: string) =>
    call<FlowChannel>("flow_channel_save", { id, revision, name, dir, agent, command }),
  flowRenameChannel: (id: number, name: string) => call<FlowChannel>("flow_channel_rename", { id, name }),
  flowDeleteChannel: (id: number) => call<void>("flow_channel_delete", { id }),
  /** New terminal in the home folder; `base` is "Terminal" in the UI language. */
  flowTerminalCreate: (base: string) => call<FlowChannel>("flow_terminal_create", { base }),
  flowReorder: (ids: number[]) => call<FlowChannel[]>("flow_channel_reorder", { ids }),
  /** Shells installed on this computer (Settings → Agents). */
  flowShells: () => call<{ path: string; name: string }[]>("flow_shells"),
  /** `from`: which conversation the agent opens with; by default the last one in the folder. */
  flowStart: (id: number, cols: number, rows: number, from?: StartFrom) =>
    call<void>("flow_start", { id, cols, rows, from: from ?? null }),
  /** The agent's sessions in the channel folder, the latest first. */
  flowSessions: (id: number) => call<SessionsView>("flow_sessions", { id }),
  flowFeed: (id: number, session: string | null, stamp: string | null, have: number, all = false) =>
    call<FeedView>("flow_feed", { id, session, stamp, have, all }),
  /** Export a session as a folder (conversation.md, media/, original/) inside `dest`; returns the folder. */
  flowSessionExport: (id: number, session: string, dest: string) =>
    call<string>("flow_session_export", { id, session, dest }),
  flowSessionImport: (id: number, path: string) => call<Imported>("flow_session_import", { id, path }),
  /** One conversation of a chat export archive into the channel: returns the text that hands it to the agent. */
  flowChatTake: (id: number, path: string, chat: string) => call<string>("flow_chat_take", { id, path, chat }),
  /** Keep a pasted or dropped file for the channel's agent; returns its path, quoted for the prompt. */
  flowFileSave: (id: number, name: string, bytes: Uint8Array) =>
    sendBytes<string>("flow_file_save", bytes, { "x-channel": String(id), "x-name": encodeURIComponent(name) }),
  flowOpenDir: (id: number) => call<void>("flow_open_dir", { id }),
  /** `wait`: return once the agent session is closed (for restarts). */
  flowStop: (id: number, wait = false) => call<void>("flow_stop", { id, wait }),
  /** `seen`: marker from the previous display, so the core sends only newer output. */
  flowAttach: (id: number, seen: { epoch: number; end: number } | null, onData: Channel<ArrayBuffer | number[]>) =>
    call<number>("flow_attach", { id, epoch: seen?.epoch ?? null, end: seen?.end ?? null, onData }),
  /** `attach`: attachment id from flowAttach; only it is detached, not a newer attachment to the same channel. */
  flowDetach: (id: number, attach?: number) => call<void>("flow_detach", { id, attach: attach ?? null }),
  flowInput: (id: number, data: string) => call<void>("flow_input", { id, data }),
  flowResize: (id: number, cols: number, rows: number) => call<void>("flow_resize", { id, cols, rows }),
  flowLs: (path?: string) => call<FlowListing>("flow_ls", { path: path ?? null }),
  flowMkdir: (parent: string, name: string) => call<FlowEntry>("flow_mkdir", { parent, name }),
  flowNewMd: (parent: string, name: string) => call<FlowEntry>("flow_new_md", { parent, name }),
  flowRename: (path: string, name: string) => call<FlowEntry>("flow_rename", { path, name }),
  flowTrash: (path: string) => call<void>("flow_trash", { path }),
  flowRead: (path: string) => call<string>("flow_read", { path }),
  flowSave: (path: string, content: string) => call<void>("flow_save", { path, content }),
  flowAgentsStatus: () => call<AgentStatus[]>("flow_agents_status"),
  flowAgentKeySet: (agent: string, key: string | null) => call<void>("flow_agent_key_set", { agent, key }),
  flowAgentInstall: (agent: string) => call<FlowChannel>("flow_agent_install", { agent }),
  flowLogsOpen: () => call<void>("flow_logs_open"),
  flowClaudeDir: () => call<ClaudeDir>("flow_claude_dir"),
  flowTmuxAvailable: () => call<boolean>("flow_tmux_available"),
  flowSplit: (id: number, vertical: boolean) => call<void>("flow_split", { id, vertical }),
  /** The agent's whole tmux pane history as plain text; `null` if the channel is not in tmux (text comes from the app terminal). */
  flowText: (id: number) => call<string | null>("flow_text", { id }),
  flowClipboard: () => call<string>("flow_clipboard"),
  /** What a paste key puts into the channel: the clipboard's text, or the path of its picture kept for the agent. */
  flowClipboardPaste: (id: number) => call<string>("flow_clipboard_paste", { id }),
  flowPrimary: (text: string) => call<void>("flow_primary", { text }),
  flowPasteBlocked: (id: number, b: PasteBlocked) =>
    call<void>("flow_paste_blocked", {
      id,
      lines: b.lines,
      chars: b.chars,
      sinceGestureMs: b.sinceGestureMs,
      focusedMs: b.focusedMs,
    }),
  flowDiff: (id: number) => call<SessionDiff | null>("flow_diff", { id }),
  statsDayTasks: (day: string) => call<DayTask[]>("stats_day_tasks", { day }),
  statsAgents: (days: string[]) => call<AgentDay[]>("stats_agents", { days }),
  flowUsage: (id: number, days: number) => call<FlowUsage[]>("flow_usage", { id, days }),
  flowSearch: (query: string) => call<SearchHit[]>("flow_search", { query }),
  flowSearchWarm: () => call<void>("flow_search_warm"),
  flowConversation: (file: string) => call<Conversation>("flow_conversation", { file }),
  flowGit: (dir: string, remotes: boolean) => call<GitState>("flow_git", { dir, remotes }),

  appInfo: () => call<AppInfo>("app_info"),
  appSettings: () => call<AppSettings>("app_settings_get"),
  setAppSettings: (value: AppSettings) => call<AppSettings>("app_settings_set", { value }),
  listFonts: () => call<string[]>("list_fonts"),

  profiles: () => call<ProfilesView>("profiles_list"),
  dataInfo: () => call<DataInfo>("data_info"),
  dataInspectDir: (path: string) => call<DirInfo>("data_inspect_dir", { path }),
  dataSetDir: (target: string, connect: boolean) => call<void>("data_set_dir", { target, connect }),
  dataUseDefault: () => call<void>("data_use_default"),
  dataRestart: () => call<void>("data_restart"),
  dataTakeOver: () => call<void>("data_take_over"),
  dataAcceptOlder: () => call<void>("data_accept_older"),
  appQuit: () => call<void>("app_quit"),
  appQuitCancel: () => call<void>("app_quit_cancel"),
  tasksOvernight: () => call<{ tasks: Overnight[]; suggested: number }>("tasks_overnight"),
  tasksOvernightResolve: (items: [number, OvernightAction][], at: number) =>
    call<void>("tasks_overnight_resolve", { items, at }),
  dataOpenDir: () => call<void>("data_open_dir"),
  dataExport: (path: string) => call<number>("data_export", { path }),
  dataImportInspect: (path: string) => call<ImportCandidate[]>("data_import_inspect", { path }),
  dataImport: (take: string[]) => call<ImportReport>("data_import", { take }),
  createProfile: (login: string, name: string, password: string) =>
    call<{ profile: ProfileMeta; recoveryKey: string }>("profile_create", { login, name, password }),
  unlock: (id: string, password: string) => call<ProfileMeta>("profile_unlock", { id, password }),
  resume: () => call<ProfileMeta | null>("profile_resume"),
  recover: (id: string, recoveryKey: string, newPassword: string) =>
    call<ProfileMeta>("profile_recover", { id, recoveryKey, newPassword }),
  lock: () => call<void>("profile_lock"),
  renameProfile: (id: string, name: string) => call<ProfileMeta>("profile_rename", { id, name }),
  deleteProfile: (id: string, password: string) => call<void>("profile_delete", { id, password }),
  appUpdateCheck: () => call<AppRelease | null>("app_update_check"),
  desktopUpdateCheck: () => call<DesktopRelease | null>("desktop_update_check"),
  desktopUpdateInstall: () => call<void>("desktop_update_install"),
  /** Downloads the newer phone app (with SHA-256 verification); see components/PhoneUpdate. */
  appUpdateDownload: () => call<PhoneOpen>("app_update_download"),
  checkPassword: (password: string) => call<void>("profile_check_password", { password }),
  changePassword: (oldPassword: string, newPassword: string) =>
    call<void>("profile_change_password", { oldPassword, newPassword }),
  moveStorage: (newParent: string) => call<ProfileMeta>("profile_move_storage", { newParent }),
  storageDir: () => call<string>("profile_storage_dir"),

  // Sync between devices.
  syncStatus: () => call<SyncView>("sync_status"),
  syncDirectSet: (on: boolean) => call<void>("sync_direct_set", { on }),
  syncDefaultName: () => call<string>("sync_default_name"),
  /** `IP:port` addresses inside a connection string or QR, without connecting. */
  syncLinkAddresses: (text: string) => call<string[]>("sync_link_addresses", { text }),
  /** `false`: connected to an existing store, but the recovery key is still needed. */
  syncConnect: (text: string, name: string, recovery?: string) =>
    call<boolean>("sync_connect", { text, name, recovery: recovery || null }),
  /** Rescan the PC's QR: `addresses` lists only new addresses, `reconnected` means connected again. */
  syncRescan: (text: string, name: string) => call<"addresses" | "reconnected">("sync_rescan", { text, name }),
  syncDiagnose: () => call<Checked[]>("sync_diagnose"),
  syncSetRecovery: (key: string) => call<void>("sync_set_recovery", { key }),
  syncPair: () => call<{ text: string; svg: string }>("sync_pair"),
  syncDevices: () => call<{ me: string; devices: SyncDevice[] }>("sync_devices"),
  syncRevoke: (id: string) => call<void>("sync_revoke", { id }),
  syncRecoveryKey: () => call<string>("sync_recovery_key"),
  syncDisconnect: (wipe: boolean) => call<void>("sync_disconnect", { wipe }),
  syncNow: () => call<void>("sync_now"),
  syncCopiedDismiss: () => call<void>("sync_copied_dismiss"),
  // Serving sync from this PC (desktop only).
  hubStatus: () => call<HubStatus>("hub_status"),
  hubEnable: (name?: string, port?: number | null) =>
    call<HubStatus>("hub_enable", { port: port ?? null, name: name || null }),
  hubDisable: (wipe: boolean) => call<HubStatus>("hub_disable", { wipe }),
  hubReissue: () => call<HubStatus>("hub_reissue"),
  hubSetAddresses: (addresses: string[]) => call<HubStatus>("hub_set_addresses", { addresses }),
  hubSetPort: (port: number | null) => call<HubStatus>("hub_set_port", { port }),
  hubPair: () => call<{ text: string; svg: string }>("hub_pair"),
  hubFirewall: () => call<HubFirewall>("hub_firewall"),
  hubAppPublish: (path: string) => call<HubStatus>("hub_app_publish", { path }),
  hubAppRemove: () => call<HubStatus>("hub_app_remove"),

  settings: () => call<Record<string, unknown>>("settings_get"),
  setSetting: (key: string, value: unknown) => call<void>("settings_set", { key, value }),

  putFile: (bytes: Uint8Array, meta: { name: string; mime: string; kind: Attachment["kind"]; day: string }) =>
    sendBytes<Attachment>("attachment_put", bytes, {
      "x-name": encodeURIComponent(meta.name),
      "x-mime": encodeURIComponent(meta.mime || "application/octet-stream"),
      "x-kind": encodeURIComponent(meta.kind),
      "x-day": encodeURIComponent(meta.day),
    }),
  addLink: (day: string, url: string, name?: string) => call<Attachment>("attachment_add_link", { day, url, name }),
  attachmentsDay: (day: string) => call<Attachment[]>("attachments_day", { day }),
  deleteAttachment: (id: string) => call<void>("attachment_delete", { id }),
  saveAttachmentAs: (id: string, path: string) => call<void>("attachment_save_as", { id, path }),
  openAttachment: (id: string) => call<PhoneOpen | null>("attachment_open", { id }).then(openOnPhone),
  openUrl: (url: string) => call<void>("open_url", { url }),

  messages: (day: string) => call<Message[]>("messages_day", { day }),
  send: (day: string, body: string, attachmentIds: string[]) =>
    call<Message>("message_send", { day, body, attachmentIds }),
  editMessage: (id: number, body: string) => call<Message>("message_edit", { id, body }),
  deleteMessage: (id: number) => call<void>("message_delete", { id }),
  renameMessage: (id: number, title: string) => call<Message>("message_rename", { id, title }),
  markMessage: (id: number, mark: string) => call<Message>("message_mark", { id, mark }),
  chatProcesses: (day: string) => call<Message[]>("chat_processes", { day }),
  /** Messages in the selected topic; `parentId` is the selected subtopic, `null` the topic itself. */
  chatStep: (refType: string, refId: number, parentId: number | null, text: string, attachmentIds: string[]) =>
    call<Step[]>("chat_step", { refType, refId, parentId, text, attachmentIds }),

  activeTasks: () => call<Task[]>("tasks_active"),
  startTask: (messageId: number) => call<Task>("task_start_for_message", { messageId }),
  taskAction: (id: number, action: "pause" | "resume" | "finish") =>
    call<Task>("task_action", { id, action }).then((x) => (action === "finish" ? announceDone(x) : x)),
  renameTask: (id: number, title: string) => call<Task>("task_rename", { id, title }),
  deleteTask: (id: number) => call<void>("task_delete", { id }),

  report: (day: string) => call<Report>("report_get", { day }),
  saveReport: (day: string, content: string, base?: string) => call<Report>("report_save", { day, content, base }),
  reportVersions: (day: string) => call<ReportVersion[]>("report_versions", { day }),
  restoreReport: (versionId: number) => call<Report>("report_restore", { versionId }),
  marks: (from: string, to: string) =>
    call<{ reportDays: string[]; eventDays: string[] }>("calendar_marks", { from, to }),
  composeReport: (day: string, details: boolean, lang: string) =>
    call<string>("report_compose", { day, details, lang }),
  reportForClipboard: (day: string, details: boolean, lang: string) =>
    call<string>("report_clipboard", { day, details, lang }),
  reportToggle: (kind: "message" | "step", id: number, open: boolean) =>
    call<void>("report_toggle", { kind, id, open }),
  reportOpenAll: (day: string, open: boolean) => call<void>("report_open_all", { day, open }),
  exportReport: (day: string, details: boolean, lang: string) => call<string>("report_export", { day, details, lang }),

  events: (from: string, to: string) => call<PlannerEvent[]>("events_range", { from, to }),
  event: (id: number) => call<PlannerEvent>("event_get", { id }),
  createEvent: (
    title: string,
    startAt: number,
    offsets: number[],
    noteDay?: string,
    repeat?: Repeat | null,
    until?: string | null,
    noteId?: string | null,
  ) =>
    call<PlannerEvent>("event_create", {
      title,
      startAt,
      offsets,
      noteDay,
      repeat: repeat ?? null,
      until: until ?? null,
      noteId: noteId ?? null,
    }),
  countdown: (title: string, minutes: number, noteDay?: string) =>
    call<PlannerEvent>("event_countdown", { title, minutes, noteDay }),
  updateEvent: (
    id: number,
    title: string,
    startAt: number,
    offsets: number[],
    opts: { scope?: SeriesScope; repeat?: Repeat | null; until?: string | null } = {},
  ) =>
    call<PlannerEvent>("event_update", {
      id,
      title,
      startAt,
      offsets,
      scope: opts.scope ?? "one",
      repeat: opts.repeat ?? null,
      until: opts.until ?? null,
    }),
  setEventStatus: (id: number, status: EventStatus) =>
    call<PlannerEvent>("event_set_status", { id, status }).then((x) => (status === "done" ? announceDone(x) : x)),
  deleteEvent: (id: number, scope: SeriesScope = "one") => call<void>("event_delete", { id, scope }),
  addComment: (eventId: number, body: string) => call<PlannerEvent>("event_comment", { action: "add", eventId, body }),
  editComment: (commentId: number, body: string) =>
    call<PlannerEvent>("event_comment", { action: "edit", commentId, body }),
  deleteComment: (commentId: number) => call<PlannerEvent>("event_comment", { action: "delete", commentId }),
  snooze: (id: number, minutes: number) => call<PlannerEvent>("event_snooze", { id, minutes }),

  /** Cancel a process or take it back (`on` = false); its time and sub-items stay. */
  cancelProcess: (refType: string, refId: number, on: boolean) => call<void>("process_cancel", { refType, refId, on }),
  processItems: (from: string, to: string) => call<ProcessItem[]>("process_items", { from, to }),
  steps: (refType: string, refId: number) => call<Step[]>("process_steps", { refType, refId }),
  addStep: (refType: string, refId: number, title: string, body: string, parentId: number | null = null) =>
    call<Step[]>("process_step", { action: "add", refType, refId, parentId, title, body }),
  updateStep: (id: number, title: string, body: string) =>
    call<Step[]>("process_step", { action: "update", id, title, body }),
  deleteStep: (id: number) => call<Step[]>("process_step", { action: "delete", id }),
  /** How many nested items will be deleted together with the item. */
  stepDescendants: (id: number) => call<number>("process_step_descendants", { id }),
  moveStep: (id: number, delta: number) => call<Step[]>("process_step", { action: "move", id, delta }),

  stats: (days: string[]) => call<DayStats[]>("stats_days", { days }),

  reminderPayload: (label: string) => call<ReminderPayload | LongTaskPayload>("reminder_payload", { label }),
  reminderClose: (label: string) => call<void>("reminder_close", { label }),
  reminderOpen: (label: string, day: string, eventId: number) => call<void>("reminder_open", { label, day, eventId }),
  reminderOpenNote: (label: string, noteId: string) => call<void>("reminder_open_note", { label, noteId }),
  showMain: () => call<void>("show_main"),
  writeTextFile: (path: string, content: string) => call<void>("write_text_file", { path, content }),

  notes: () => call<NotesView>("notes_list"),
  note: (id: string) => call<Note>("note_get", { id }),
  createNote: (parent: string | null, kind: NodeKind, title: string, body = "") =>
    call<NoteNode>("note_create", { parent, kind, title, body }),
  saveNote: (id: string, title: string, body: string) => call<NoteNode>("note_save", { id, title, body }),
  noteIcon: (id: string, icon: string) => call<NoteNode>("note_icon", { id, icon }),
  noteFavorite: (id: string, favorite: boolean) => call<NoteNode>("note_favorite", { id, favorite }),
  moveNote: (id: string, parent: string | null, index: number) => call<void>("note_move", { id, parent, index }),
  duplicateNote: (id: string) => call<NoteNode>("note_duplicate", { id }),
  trashNote: (id: string) => call<void>("note_trash", { id }),
  restoreNote: (id: string) => call<void>("note_restore", { id }),
  purgeNote: (id: string) => call<void>("note_purge", { id }),
  searchNotes: (query: string) => call<NoteHit[]>("notes_search", { query }),
  relinkNote: (id: string, old: string) => call<number>("note_relink", { id, old }),
  openLogs: () => call<void>("logs_open"),
  /** Phone: the log as a single file for "Share". */
  shareLogs: () => call<PhoneOpen>("logs_share").then(shareOnPhone),
  /** UI crash goes to the app log: only the error name and component stack. */
  uiError: (name: string, stack: string) => call<void>("ui_error", { name, stack }),
  exportNotes: (dir: string) => call<string>("notes_export", { dir }),
  importNotes: (dir: string, parent: string | null, folderTitle: string) =>
    call<number>("notes_import", { dir, parent, folderTitle }),
  inboxTake: (folderTitle: string) => call<number>("notes_inbox_take", { folderTitle }),
  openInbox: () => call<void>("notes_inbox_open"),
  noteVersions: (id: string) => call<NoteVersion[]>("note_versions", { id }),
  restoreNoteVersion: (id: string, savedAt: number) => call<NoteNode>("note_version_restore", { id, savedAt }),
  /** File into a note; returns the markup for the text: `![name](att:ID)` or `![[name]]`. */
  /** File from disk by path (dragged or pasted from a file manager). */
  putNoteMediaPath: (path: string, meta: { note: string; day: string }) =>
    call<string>("note_media_put_path", { path, ...meta }),
  putNoteMedia: (bytes: Uint8Array, meta: { name: string; mime: string; note: string; day: string }) =>
    sendBytes<string>("note_media_put", bytes, {
      "x-name": encodeURIComponent(meta.name),
      "x-mime": encodeURIComponent(meta.mime || "application/octet-stream"),
      "x-note": encodeURIComponent(meta.note),
      "x-day": encodeURIComponent(meta.day),
    }),
  openNoteFile: (target: string) => call<PhoneOpen | null>("note_file_open", { target }).then(openOnPhone),
  backlinks: (id: string) => call<NoteHit[]>("note_backlinks", { id }),
  noteTags: () => call<TagCount[]>("notes_tags"),
  notesByTag: (tag: string) => call<NoteHit[]>("notes_by_tag", { tag }),
  noteFromMessage: (messageId: number, parent: string | null, folderTitle: string) =>
    call<NoteNode>("note_from_message", { messageId, parent, folderTitle }),
  setNotesStorage: (storage: NotesStorage, intoFolder: string) =>
    call<number>("notes_set_storage", { storage, intoFolder }),
};

export type NodeKind = "folder" | "note";
export type NoteNode = {
  id: string;
  parentId: string | null;
  kind: NodeKind;
  title: string;
  icon: string;
  favorite: boolean;
  position: number;
  createdAt: number;
  updatedAt: number;
  deletedAt: number | null;
};
export type Note = NoteNode & { body: string };
export type NoteHit = { id: string; kind: NodeKind; title: string; icon: string; snippet: string; path: string[] };
export type NotesStorage = { mode: "db" } | { mode: "folder"; path: string };
export type TagCount = { tag: string; count: number };
export type NoteVersion = { savedAt: number; title: string; body: string };
export type NotesView = { nodes: NoteNode[]; storage: NotesStorage };

export type ReminderPayload = {
  reminder: {
    reminderId: number;
    eventId: number;
    title: string;
    kind: string;
    startAt: number;
    offsetMin: number;
    noteId?: string | null;
  };
  day: string;
  sound: string;
  volume: number;
  lang: Lang;
  appearance: Record<string, unknown>;
};
/** "Task has been running for N hours". */
export type LongTaskPayload = Omit<ReminderPayload, "reminder"> & {
  long: { id: number; title: string; day: string; totalMs: number; times: number };
};
