// The own agent's conversation in a Flow channel: the app draws it itself (no terminal). The model works in the
// channel folder: reads and searches on its own, writes and runs commands after the user allows them.
import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import {
  api,
  type FlowChannel,
  type LocalAsk,
  type LocalConversation,
  type LocalDecision,
  type LocalMessage,
  type LocalStatus,
  type LocalUsage,
} from "../api";
import { useLang, useT, type Key } from "../i18n";
import { localSource, type OwnSource } from "../lib/ownAgent";
import { useSteady } from "../lib/useHeld";
import { useApp } from "../state/app";
import { ActionRow, Diff, Markdown } from "./ChatParts";
import { Icon, type IconName } from "./Icon";
import { Confirm } from "./ui";

const LOCAL_TOOL_ICON: Partial<Record<Key, IconName>> = {
  "local.tool.list": "folder",
  "local.tool.read": "file",
  "local.tool.search": "search",
  "local.tool.write": "filePlus",
  "local.tool.edit": "edit",
  "local.tool.run": "terminal",
};

/** What a tool call did, in one short line. */
export function toolLine(name: string, rawArgs: string): { key: Key; detail: string } {
  let a: Record<string, unknown> = {};
  try {
    a = JSON.parse(rawArgs || "{}") as Record<string, unknown>;
  } catch {
    /* shown without details */
  }
  const s = (k: string) => (typeof a[k] === "string" ? (a[k] as string) : "");
  switch (name) {
    case "list_dir":
      return { key: "local.tool.list", detail: s("path") || "." };
    case "read_file":
      return { key: "local.tool.read", detail: s("path") };
    case "search":
      return { key: "local.tool.search", detail: s("pattern") };
    case "write_file":
      return { key: "local.tool.write", detail: s("path") };
    case "edit_file":
      return { key: "local.tool.edit", detail: s("path") };
    case "run_command":
      return { key: "local.tool.run", detail: s("command") };
    default:
      return { key: "local.tool.other", detail: name };
  }
}

/** One message of the conversation. Tool results are shown under the call that asked for them. */
function Message({ m, results }: { m: LocalMessage; results: Map<string, string> }) {
  const t = useT();
  if (m.role === "user") {
    return <div className="local-msg user content-card msg-card">{m.content}</div>;
  }
  if (m.role !== "assistant") return null;
  return (
    <div className="local-msg agent stack" style={{ gap: 6 }}>
      {m.reasoning_content && (
        <ActionRow icon="info" what={t("local.thinking")}>
          <div className="small muted local-pre chat-think-text">{m.reasoning_content}</div>
        </ActionRow>
      )}
      {m.content && <Markdown text={m.content} />}
      {(m.tool_calls ?? []).map((c) => {
        const l = toolLine(c.function.name, c.function.arguments);
        const out = results.get(c.id);
        return (
          <ActionRow
            key={c.id}
            icon={LOCAL_TOOL_ICON[l.key] ?? "steps"}
            what={t(l.key)}
            detail={l.detail}
            running={out === undefined}
          >
            {out !== undefined && out !== "" ? <pre className="local-out small">{out}</pre> : null}
          </ActionRow>
        );
      })}
    </div>
  );
}

function AskCard({ ask, onAnswer }: { ask: LocalAsk; onAnswer: ((d: LocalDecision) => void) | null }) {
  const t = useT();
  // It appears under the finger or while the person types: nothing here takes the focus or a tap at once.
  const ready = useSteady(JSON.stringify(ask));
  return (
    <div className="local-ask raised stack" role="alertdialog" aria-live="assertive" style={{ gap: 8 }}>
      {ask.type === "write" ? (
        <>
          <strong>{t(ask.created ? "local.ask.create" : "local.ask.write", { path: ask.path })}</strong>
          <Diff text={ask.diff} />
        </>
      ) : (
        <>
          <strong>{t("local.ask.command")}</strong>
          <pre className="local-out">{ask.command}</pre>
        </>
      )}
      {onAnswer && (
        <div className="row wrap" style={{ gap: 8 }}>
          <button className="btn primary sm" disabled={!ready} onClick={() => onAnswer("allow")}>
            <Icon name="check" size={15} />
            {t("local.allow")}
          </button>
          <button className="btn sm" disabled={!ready} onClick={() => onAnswer("allowAll")}>
            {t(ask.type === "write" ? "local.allowAllWrites" : "local.allowAllCommands")}
          </button>
          <button className="btn sm" disabled={!ready} onClick={() => onAnswer("deny")}>
            <Icon name="x" size={15} />
            {t("local.deny")}
          </button>
        </div>
      )}
    </div>
  );
}

export function LocalAgentView({ channel, onSettings }: { channel: FlowChannel; onSettings: () => void }) {
  const t = useT();
  const { fail } = useApp();
  const [status, setStatus] = useState<LocalStatus | null>(null);
  const [remote, setRemote] = useState(false);
  const source = useMemo(() => localSource(channel.id), [channel.id]);
  useEffect(() => {
    api
      .localInfo()
      .then((i) => {
        setStatus(i.status);
        setRemote(i.config.source === "remote");
      })
      .catch(() => {});
    const off = listen<LocalStatus>("local-status", (e) => setStatus(e.payload));
    return () => void off.then((f) => f());
  }, []);
  const ready = remote || status?.state === "ready";
  return (
    <OwnAgentChat
      source={source}
      folder={channel.dir}
      ready={ready}
      notice={
        !ready && (
          <div className="flow-note small row" role="status">
            <span className="grow">
              {status?.state === "loading" || status?.state === "installing"
                ? t("local.starting")
                : status?.state === "failed"
                  ? t("local.failed", { message: status.message })
                  : t("local.notRunning")}
            </span>
            {status?.state !== "loading" && status?.state !== "installing" && (
              <button className="btn sm primary" onClick={() => api.localStart().catch(fail)}>
                <Icon name="play" size={15} />
                {t("local.start")}
              </button>
            )}
            <button className="btn sm" onClick={onSettings}>
              {t("local.openSettings")}
            </button>
          </div>
        )
      }
    />
  );
}

/** The conversation itself, wherever it lives (`source`). A new source needs a new `key`. */
export function OwnAgentChat({
  source,
  folder,
  ready,
  notice,
  enterSends = true,
  sendLabel,
}: {
  source: OwnSource;
  folder: string;
  /** Whether messages can be sent and questions answered. */
  ready: boolean;
  /** Why not, and what to do. */
  notice?: ReactNode;
  /** On a phone Enter begins a new line. */
  enterSends?: boolean;
  sendLabel?: string;
}) {
  const t = useT();
  const lang = useLang();
  const fmt = (n: number) => n.toLocaleString(lang);
  const { fail } = useApp();
  const [messages, setMessages] = useState<LocalMessage[]>([]);
  const [live, setLive] = useState({ text: "", reasoning: "", tool: "" });
  const [busy, setBusy] = useState(false);
  const [ask, setAsk] = useState<{ id: number; ask: LocalAsk } | null>(null);
  const [usage, setUsage] = useState<LocalUsage | null>(null);
  const [error, setError] = useState("");
  const [draft, setDraft] = useState("");
  const [deleting, setDeleting] = useState(false);
  // The conversations of the channel's project (also those from the person's other computers) and the open one;
  // `null` — a new conversation, made with the first message.
  const [list, setList] = useState<LocalConversation[]>([]);
  const [conv, setConv] = useState<string | null>(null);
  const feed = useRef<HTMLDivElement>(null);
  // The open conversation and whether a turn runs, for the sync listener (it is set up once).
  const convRef = useRef(conv);
  useEffect(() => {
    convRef.current = conv;
  }, [conv]);

  const open = useCallback(
    (c: string | null) => {
      setConv(c);
      setUsage(null);
      setError("");
      if (c) source.history(c).then(setMessages).catch(fail);
      else setMessages([]);
    },
    [fail, source],
  );

  // The list again (another computer may have added or deleted one); the open conversation is reloaded unless a turn
  // is writing to it here.
  const refresh = useCallback(
    (reopen: boolean) =>
      source
        .list()
        .then((l) => {
          setList(l);
          const cur = convRef.current;
          if (cur && !l.some((c) => c.id === cur)) open(l[0]?.id ?? null);
          else if (cur && reopen) source.history(cur).then(setMessages).catch(fail);
        })
        .catch(() => {}),
    [source, open, fail],
  );

  const load = useCallback(() => {
    Promise.all([source.list(), source.busy()])
      .then(([l, b]) => {
        setList(l);
        setBusy(b.busy);
        setAsk(b.ask);
        // After a break in the connection the person goes on reading the same conversation.
        const cur = l.find((c) => c.id === convRef.current);
        open(b.conversation ?? (cur ?? l[0])?.id ?? null);
      })
      .catch(fail);
  }, [source, fail, open]);

  // A new channel remounts this view (`key`), so the state starts empty.
  useEffect(load, [load]);

  const busyRef = useRef(busy);
  useEffect(() => {
    busyRef.current = busy;
  }, [busy]);
  useEffect(() => {
    return source.listen((ev) => {
      switch (ev.kind) {
        case "changed":
          void refresh(!busyRef.current);
          break;
        case "reload":
          setLive({ text: "", reasoning: "", tool: "" });
          load();
          break;
        case "text":
          setLive((l) => ({ ...l, text: l.text + ev.text, tool: "" }));
          break;
        case "reasoning":
          setLive((l) => ({ ...l, reasoning: l.reasoning + ev.text }));
          break;
        case "tool":
          setLive((l) => ({ ...l, tool: ev.name }));
          break;
        case "message":
          setMessages((m) => [...m, ev.message]);
          setLive({ text: "", reasoning: "", tool: "" });
          break;
        case "ask":
          setAsk({ id: ev.id, ask: ev.ask });
          break;
        case "done":
          setBusy(false);
          void refresh(false);
          setAsk(null);
          setLive({ text: "", reasoning: "", tool: "" });
          if (ev.usage) setUsage(ev.usage);
          break;
        case "error":
          setError(ev.message);
          setBusy(false);
          break;
      }
    });
  }, [source, refresh, load]);

  // Follow the conversation while it grows, unless the user scrolled up to read.
  const pinned = useRef(true);
  useEffect(() => {
    const el = feed.current;
    if (el && pinned.current) el.scrollTop = el.scrollHeight;
  }, [messages, live, ask]);

  const results = useMemo(() => {
    const r = new Map<string, string>();
    for (const m of messages) if (m.role === "tool" && m.tool_call_id) r.set(m.tool_call_id, m.content ?? "");
    return r;
  }, [messages]);

  const current = list.find((c) => c.id === conv);
  const elsewhere = !!current?.busyElsewhere;
  const send = () => {
    const text = draft.trim();
    if (!text || busy || !ready || elsewhere) return;
    setError("");
    setBusy(true);
    pinned.current = true;
    source
      .send(conv, text)
      .then((c) => {
        setDraft("");
        setConv(c);
        void refresh(false);
      })
      .catch((e) => {
        setBusy(false);
        fail(e);
      });
  };
  const answer = (d: LocalDecision) => {
    if (!ask) return;
    const a = ask.id;
    setAsk(null);
    // The question is still open if the answer didn't get there.
    source.answer(a, d).catch((e) => {
      setAsk((now) => now ?? ask);
      fail(e);
    });
  };
  const remove = () => {
    setDeleting(false);
    if (!conv || !source.remove) return;
    const gone = conv;
    source
      .remove(gone)
      .then(() => {
        const rest = list.filter((c) => c.id !== gone);
        setList(rest);
        open(rest[0]?.id ?? null);
      })
      .catch(fail);
  };
  const label = (c: LocalConversation) =>
    (c.title || t("local.untitled")) + (c.branchOf ? ` · ${t("local.branch")}` : "");

  return (
    <div className="local-agent stack">
      <div className="local-convs row" style={{ gap: 8 }}>
        <select
          className="input grow"
          aria-label={t("local.conversation")}
          value={conv ?? ""}
          disabled={busy}
          onChange={(e) => open(e.target.value || null)}
        >
          {conv === null && <option value="">{t("local.newChat")}</option>}
          {list.map((c) => (
            <option key={c.id} value={c.id}>
              {label(c)}
            </option>
          ))}
        </select>
        <button className="btn sm" disabled={busy || conv === null} onClick={() => open(null)}>
          <Icon name="plus" size={15} />
          {t("local.newChat")}
        </button>
        {source.remove && (
          <button
            className="icon-btn"
            disabled={busy || conv === null}
            title={t("local.deleteChat")}
            aria-label={t("local.deleteChat")}
            onClick={() => setDeleting(true)}
          >
            <Icon name="trash" size={16} />
          </button>
        )}
      </div>
      {elsewhere && (
        <div className="flow-note small" role="status">
          {t("local.busyElsewhere")}
        </div>
      )}
      {notice}
      <div
        className="local-feed stack"
        ref={feed}
        onScroll={(e) => {
          const el = e.currentTarget;
          pinned.current = el.scrollHeight - el.scrollTop - el.clientHeight < 40;
        }}
      >
        {messages.length === 0 && !busy && (
          <p className="muted small local-empty">{t("local.empty", { dir: folder })}</p>
        )}
        {messages.map((m, i) => (
          <Message key={i} m={m} results={results} />
        ))}
        {busy && (live.text || live.reasoning || live.tool) && (
          <div className="local-msg agent stack" style={{ gap: 6 }}>
            {live.reasoning && !live.text && <div className="small muted local-pre">{live.reasoning.slice(-600)}</div>}
            {live.text && <Markdown text={live.text} />}
            {live.tool && (
              <span className="small muted">{t("local.preparing", { tool: t(toolLine(live.tool, "").key) })}</span>
            )}
          </div>
        )}
        {busy && !ask && !live.text && !live.tool && (
          <p className="muted small" role="status">
            {t("local.working")}
          </p>
        )}
        {ask && <AskCard ask={ask.ask} onAnswer={ready ? answer : null} />}
        {error && (
          <p className="flow-note small" role="alert">
            {t("local.error", { message: error })}
          </p>
        )}
      </div>
      <div className="local-input stack" style={{ gap: 6 }}>
        <textarea
          className="input"
          rows={3}
          value={draft}
          placeholder={t("local.placeholder")}
          aria-label={t("local.placeholder")}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            if (enterSends && e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
              e.preventDefault();
              send();
            }
          }}
        />
        <div className="row small" style={{ gap: 8 }}>
          <span className="muted grow tabular">
            {usage
              ? t("local.usage", {
                  used: fmt(usage.prompt + usage.completion),
                  total: fmt(usage.context),
                  speed: usage.speed ? usage.speed.toFixed(1) : "—",
                })
              : enterSends && t("local.enterHint")}
          </span>
          {busy ? (
            <button className="btn sm" onClick={() => source.stop().catch(fail)}>
              <Icon name="stop" size={15} />
              {t("local.stopTurn")}
            </button>
          ) : (
            <button className="btn sm primary" disabled={!draft.trim() || !ready || elsewhere} onClick={send}>
              <Icon name="send" size={15} />
              {sendLabel ?? t("local.send")}
            </button>
          )}
        </div>
      </div>
      {deleting && (
        <Confirm
          danger
          text={t("local.deleteChatConfirm")}
          yesLabel={t("local.deleteChat")}
          onNo={() => setDeleting(false)}
          onYes={remove}
        />
      )}
    </div>
  );
}
