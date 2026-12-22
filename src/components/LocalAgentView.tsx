// The own agent's conversation in a Flow channel: the app draws it itself (no terminal). The model works in the
// channel folder: reads and searches on its own, writes and runs commands after the user allows them.
import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  api,
  type FlowChannel,
  type LocalAsk,
  type LocalDecision,
  type LocalEvent,
  type LocalMessage,
  type LocalStatus,
  type LocalUsage,
} from "../api";
import { useLang, useT, type Key } from "../i18n";
import { renderMarkdown } from "../lib/markdown";
import { useApp } from "../state/app";
import { Icon } from "./Icon";
import { Confirm } from "./ui";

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

/** A diff line's look: added, removed, a hunk header or context. */
function diffClass(line: string): string {
  if (line.startsWith("+++") || line.startsWith("---")) return "hunk";
  if (line.startsWith("+")) return "add";
  if (line.startsWith("-")) return "del";
  if (line.startsWith("@@")) return "hunk";
  return "";
}

function Diff({ text }: { text: string }) {
  return (
    <pre className="local-diff">
      {text.split("\n").map((l, i) => (
        <div key={i} className={diffClass(l)}>
          {l || " "}
        </div>
      ))}
    </pre>
  );
}

function Markdown({ text }: { text: string }) {
  const html = useMemo(() => renderMarkdown(text), [text]);
  return <div className="local-md" dangerouslySetInnerHTML={{ __html: html }} />;
}

/** One message of the conversation. Tool results are shown under the call that asked for them. */
function Message({ m, results }: { m: LocalMessage; results: Map<string, string> }) {
  const t = useT();
  if (m.role === "user") {
    return <div className="local-msg user">{m.content}</div>;
  }
  if (m.role !== "assistant") return null;
  return (
    <div className="local-msg agent stack" style={{ gap: 6 }}>
      {m.reasoning_content && (
        <details className="local-think">
          <summary className="muted small">{t("local.thinking")}</summary>
          <div className="small muted local-pre">{m.reasoning_content}</div>
        </details>
      )}
      {m.content && <Markdown text={m.content} />}
      {(m.tool_calls ?? []).map((c) => {
        const l = toolLine(c.function.name, c.function.arguments);
        const out = results.get(c.id);
        return (
          <details key={c.id} className="local-tool">
            <summary className="small">
              <span className="muted">{t(l.key)}</span> <code>{l.detail}</code>
              {out === undefined && <span className="muted"> …</span>}
            </summary>
            {out !== undefined && <pre className="local-out small">{out}</pre>}
          </details>
        );
      })}
    </div>
  );
}

function AskCard({ ask, onAnswer }: { ask: LocalAsk; onAnswer: (d: LocalDecision) => void }) {
  const t = useT();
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
      <div className="row wrap" style={{ gap: 8 }}>
        <button className="btn primary sm" onClick={() => onAnswer("allow")} autoFocus>
          <Icon name="check" size={15} />
          {t("local.allow")}
        </button>
        <button className="btn sm" onClick={() => onAnswer("allowAll")}>
          {t(ask.type === "write" ? "local.allowAllWrites" : "local.allowAllCommands")}
        </button>
        <button className="btn sm" onClick={() => onAnswer("deny")}>
          <Icon name="x" size={15} />
          {t("local.deny")}
        </button>
      </div>
    </div>
  );
}

export function LocalAgentView({ channel, onSettings }: { channel: FlowChannel; onSettings: () => void }) {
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
  const [status, setStatus] = useState<LocalStatus | null>(null);
  const [remote, setRemote] = useState(false);
  const [draft, setDraft] = useState("");
  const [clearing, setClearing] = useState(false);
  const feed = useRef<HTMLDivElement>(null);
  const id = channel.id;

  const load = useCallback(() => {
    api.localHistory(id).then(setMessages).catch(fail);
    api
      .localBusy()
      .then((b) => {
        setBusy(b.channels.includes(id));
        const a = b.asks.find((x) => x.channel === id);
        setAsk(a ? { id: a.id, ask: a.ask } : null);
      })
      .catch(() => {});
    api
      .localInfo()
      .then((i) => {
        setStatus(i.status);
        setRemote(i.config.source === "remote");
      })
      .catch(() => {});
  }, [id, fail]);

  // A new channel remounts this view (`key`), so the state starts empty.
  useEffect(load, [load]);

  useEffect(() => {
    const off = listen<LocalEvent>("local-agent", (e) => {
      const ev = e.payload;
      if (ev.channel !== id) return;
      switch (ev.kind) {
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
    const offStatus = listen<LocalStatus>("local-status", (e) => setStatus(e.payload));
    return () => {
      void off.then((f) => f());
      void offStatus.then((f) => f());
    };
  }, [id]);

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

  const ready = remote || status?.state === "ready";
  const send = () => {
    const text = draft.trim();
    if (!text || busy || !ready) return;
    setError("");
    setBusy(true);
    pinned.current = true;
    api
      .localSend(id, text)
      .then(() => setDraft(""))
      .catch((e) => {
        setBusy(false);
        fail(e);
      });
  };
  const answer = (d: LocalDecision) => {
    if (!ask) return;
    const a = ask.id;
    setAsk(null);
    api.localAnswer(a, d).catch(fail);
  };
  const clear = () => {
    setClearing(false);
    api
      .localClear(id)
      .then(() => {
        setMessages([]);
        setUsage(null);
        setError("");
      })
      .catch(fail);
  };

  return (
    <div className="local-agent stack">
      {!ready && (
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
      )}
      <div
        className="local-feed stack"
        ref={feed}
        onScroll={(e) => {
          const el = e.currentTarget;
          pinned.current = el.scrollHeight - el.scrollTop - el.clientHeight < 40;
        }}
      >
        {messages.length === 0 && !busy && (
          <p className="muted small local-empty">{t("local.empty", { dir: channel.dir })}</p>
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
        {ask && <AskCard ask={ask.ask} onAnswer={answer} />}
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
            if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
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
              : t("local.enterHint")}
          </span>
          {!busy && messages.length > 0 && (
            <button className="btn sm" onClick={() => setClearing(true)}>
              {t("local.newChat")}
            </button>
          )}
          {busy ? (
            <button className="btn sm" onClick={() => api.localTurnStop(id).catch(fail)}>
              <Icon name="stop" size={15} />
              {t("local.stopTurn")}
            </button>
          ) : (
            <button className="btn sm primary" disabled={!draft.trim() || !ready} onClick={send}>
              <Icon name="send" size={15} />
              {t("local.send")}
            </button>
          )}
        </div>
      </div>
      {clearing && (
        <Confirm
          text={t("local.newChatConfirm")}
          yesLabel={t("local.newChat")}
          onNo={() => setClearing(false)}
          onYes={clear}
        />
      )}
    </div>
  );
}
