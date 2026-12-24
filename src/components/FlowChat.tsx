// A CLI agent's channel as a chat, in the app's theme. The agent keeps running as the real CLI in its terminal (its own
// login, its tmux session): the conversation is read from the agent's own session file, what the person writes is typed
// into the terminal, and when the agent asks something (a permission, a menu) its screen is shown with keys to answer.
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { api, type FeedItem, type FeedTool, type FlowChannel } from "../api";
import { useT, type Key } from "../i18n";
import {
  askedSession,
  isLeftBehind,
  mergeFeed,
  pinOf,
  QUICK_KEYS,
  screenTail,
  setPin,
  statusLine,
} from "../lib/flowChat";
import { promptText } from "../lib/flowFiles";
import { useApp } from "../state/app";
import { ActionRow, Diff, Markdown } from "./ChatParts";
import { keepForChannel, screenLines, sendKeys, typeIntoAgent } from "./FlowTerminal";
import { Icon, type IconName } from "./Icon";

const TOOL_ICON: Record<FeedTool, IconName> = {
  run: "terminal",
  read: "file",
  edit: "edit",
  write: "filePlus",
  search: "search",
  web: "globe",
  task: "users",
  plan: "list",
  other: "steps",
};

/** A diff this short opens by itself; a longer one waits for a click. */
const DIFF_OPEN_LINES = 40;
const FEED_MS = 1000;
const SCREEN_MS = 500;

function Action({ it }: { it: Extract<FeedItem, { kind: "action" }> }) {
  const t = useT();
  const body = it.diff ?? it.output;
  return (
    <ActionRow
      icon={TOOL_ICON[it.tool]}
      what={t(`flow.chat.tool.${it.tool}` as Key)}
      detail={it.detail}
      running={it.output === null}
      runningLabel={t("flow.chat.running")}
      failed={it.failed}
      failedLabel={t("flow.chat.failed")}
      open={!!it.diff && it.diff.split("\n").length <= DIFF_OPEN_LINES}
    >
      {body ? it.diff ? <Diff text={it.diff} /> : <pre className="local-out small">{it.output}</pre> : null}
    </ActionRow>
  );
}

function Item({ it }: { it: FeedItem }) {
  const t = useT();
  switch (it.kind) {
    case "person":
      return (
        <div className="chat-msg person content-card msg-card">
          {it.images.length > 0 && (
            <div className="chat-images">
              {it.images.map((src, i) => (
                <img key={i} src={src} alt="" />
              ))}
            </div>
          )}
          {it.text && <div className="chat-person-text">{it.text}</div>}
        </div>
      );
    case "agent":
      return (
        <div className="chat-msg agent">
          <Markdown text={it.text} />
        </div>
      );
    case "thinking":
      return (
        <ActionRow icon="info" what={t("flow.chat.thinking")}>
          <div className="small muted local-pre chat-think-text">{it.text}</div>
        </ActionRow>
      );
    case "action":
      return <Action it={it} />;
    case "note":
      return <p className="chat-note muted small">{t(`flow.chat.${it.note}` as Key)}</p>;
  }
}

export function FlowChat({ channel, onTerminal }: { channel: FlowChannel; onTerminal: () => void }) {
  const t = useT();
  const { fail } = useApp();
  const id = channel.id;
  const [items, setItems] = useState<FeedItem[]>([]);
  const [state, setState] = useState<{ supported: boolean; loaded: boolean; earlier: boolean; fresh: boolean }>({
    supported: true,
    loaded: false,
    earlier: false,
    fresh: false,
  });
  const [screen, setScreen] = useState<string[]>([]);
  const [text, setText] = useState("");
  const feedRef = useRef<HTMLDivElement>(null);
  const stick = useRef(true);
  // What the page has: the session, its stamp, and which items of it (`offset` — index of the first one shown).
  const known = useRef({
    session: null as string | null,
    stamp: null as string | null,
    offset: 0,
    items: [] as FeedItem[],
  });

  const load = useCallback(
    async (all = false) => {
      const pin = pinOf(id);
      const k = known.current;
      const have = k.offset + k.items.length;
      const v = await api.flowFeed(id, askedSession(pin), k.stamp, all ? 0 : have, all);
      if (isLeftBehind(pin, v.session)) {
        known.current = { session: null, stamp: null, offset: 0, items: [] };
        setItems([]);
        setState({ supported: v.supported, loaded: true, earlier: false, fresh: true });
        return;
      }
      // The agent wrote the new session: from now on the chat follows the folder's latest.
      if (pin && "fresh" in pin && v.session) setPin(id, undefined);
      const same = v.session === k.session && !all;
      let next = same ? k.items : [];
      let offset = same ? k.offset : v.start;
      if (v.items) {
        const rel = v.start - offset;
        if (rel < 0) {
          next = v.items;
          offset = v.start;
        } else next = mergeFeed(next, { ...v, start: rel });
      }
      known.current = { session: v.session, stamp: v.stamp, offset, items: next };
      setItems(next);
      setState({ supported: v.supported, loaded: true, earlier: offset > 0, fresh: false });
    },
    [id],
  );

  // The conversation, while the page is visible.
  useEffect(() => {
    let alive = true;
    let timer: ReturnType<typeof setTimeout>;
    const tick = async () => {
      if (document.visibilityState === "visible") await load().catch(() => {});
      if (alive) timer = setTimeout(() => void tick(), FEED_MS);
    };
    void tick();
    return () => {
      alive = false;
      clearTimeout(timer);
    };
  }, [load]);

  // The agent's screen: its status line while it works, the question when it waits.
  useEffect(() => {
    if (!channel.running) return;
    const timer = setInterval(() => setScreen(screenLines(id)), SCREEN_MS);
    return () => clearInterval(timer);
  }, [id, channel.running]);

  useLayoutEffect(() => {
    const el = feedRef.current;
    if (el && stick.current) el.scrollTop = el.scrollHeight;
  }, [items, screen, channel.waiting]);

  const send = () => {
    const msg = text.trim();
    if (!msg || !channel.running) return;
    if (typeIntoAgent(id, msg)) {
      setText("");
      stick.current = true;
    }
  };

  const addFiles = async (files: File[]) => {
    if (!files.length) return;
    try {
      const paths = await keepForChannel(id, files);
      setText((s) => (s && !s.endsWith(" ") ? `${s} ` : s) + paths);
    } catch (e) {
      fail(e);
    }
  };

  const pick = async () => {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const got = await open({ multiple: true });
    const paths = Array.isArray(got) ? got : got ? [got] : [];
    if (paths.length) setText((s) => (s && !s.endsWith(" ") ? `${s} ` : s) + promptText(paths));
  };

  const status = channel.running && !channel.waiting ? statusLine(screen) : null;
  const tail = channel.running && channel.waiting ? screenTail(screen) : [];

  return (
    <div className="flow-chat stack">
      <div
        className="flow-chat-feed stack"
        ref={feedRef}
        onScroll={(e) => {
          const el = e.currentTarget;
          stick.current = el.scrollHeight - el.scrollTop - el.clientHeight < 40;
        }}
      >
        {state.earlier && (
          <button className="btn sm chat-earlier" onClick={() => void load(true).catch(fail)}>
            {t("flow.chat.earlier")}
          </button>
        )}
        {!state.supported ? (
          <p className="muted chat-empty">{t("flow.chat.unreadable")}</p>
        ) : state.loaded && items.length === 0 ? (
          <p className="muted chat-empty">{t(state.fresh ? "flow.chat.fresh" : "flow.chat.empty")}</p>
        ) : (
          items.map((it, i) => <Item key={i} it={it} />)
        )}
        {status && (
          <p className="chat-status small row" role="status">
            <span className="chat-spin" aria-hidden />
            <span className="grow">{status}</span>
          </p>
        )}
        {tail.length > 0 && (
          <div className="chat-ask content-card stack" role="alertdialog" aria-label={t("flow.chat.waiting")}>
            <strong>{t("flow.chat.waiting")}</strong>
            <pre className="chat-screen">{tail.join("\n")}</pre>
            <div className="row wrap chat-keys" role="group" aria-label={t("flow.chat.keysHint")}>
              {QUICK_KEYS.map((k) => (
                <button key={k.label} className="btn sm" aria-label={k.aria} onClick={() => sendKeys(id, k.data)}>
                  {k.label}
                </button>
              ))}
              <span className="grow" />
              <button className="btn sm" onClick={onTerminal}>
                <Icon name="terminal" size={15} />
                {t("flow.chat.openTerminal")}
              </button>
            </div>
          </div>
        )}
      </div>
      <div
        className="flow-chat-input stack"
        onDragOver={(e) => {
          if (e.dataTransfer.types.includes("Files")) e.preventDefault();
        }}
        onDrop={(e) => {
          if (!e.dataTransfer.files.length) return;
          e.preventDefault();
          void addFiles([...e.dataTransfer.files]);
        }}
      >
        <textarea
          className="input"
          rows={Math.min(10, Math.max(2, text.split("\n").length))}
          value={text}
          disabled={!channel.running}
          placeholder={t(channel.running ? "flow.chat.placeholder" : "flow.chat.notRunning")}
          aria-label={t("flow.chat.placeholder")}
          onChange={(e) => setText(e.target.value)}
          onPaste={(e) => {
            const files = [...e.clipboardData.files];
            if (files.length) {
              e.preventDefault();
              void addFiles(files);
            }
          }}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
              e.preventDefault();
              send();
            }
          }}
        />
        <div className="row small chat-input-bar">
          <button
            className="icon-btn sm"
            title={t("flow.chat.attach")}
            aria-label={t("flow.chat.attach")}
            disabled={!channel.running}
            onClick={() => void pick().catch(fail)}
          >
            <Icon name="clip" size={16} />
          </button>
          <span className="muted grow">{t("flow.chat.hint")}</span>
          {status && (
            <button className="btn sm" onClick={() => sendKeys(id, "\x1b")}>
              <Icon name="stop" size={15} />
              {t("flow.chat.interrupt")}
            </button>
          )}
          <button className="btn sm primary" disabled={!channel.running || !text.trim()} onClick={send}>
            <Icon name="send" size={15} />
            {t("flow.chat.send")}
          </button>
        </div>
      </div>
    </div>
  );
}
