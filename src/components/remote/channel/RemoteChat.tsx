// The chat of an agent that runs on another computer. Everything the person does here goes there: a message is typed and
// sent by that computer in one step, an answer to a question goes with the screen the person was looking at, and the
// field for messages is locked while a question is open, so that a message never becomes an accidental answer.
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { errorMessage } from "../../../api";
import { remote } from "../../../api/remote";
import { useT, type Key } from "../../../i18n";
import { nameFor } from "../../../lib/flowFiles";
import { askSize, liveLines, screenTail, statusLine } from "../../../lib/flowChat";
import {
  aboveOptions,
  askedText,
  channelKey,
  codeOf,
  hasChat,
  pictureOf,
  questionOf,
  remoteState,
  wholeText,
  type Question,
} from "../../../lib/remoteFlow";
import { markSeen, noteFault, type Station } from "../../../lib/remoteStore";
import { recall, remember } from "../../../lib/snapshot";
import { useSteady } from "../../../lib/useHeld";
import type { RemoteChannel } from "../../../api/remote";
import { useApp } from "../../../state/app";
import { FeedItemView, LiveLines, type Picture } from "../../FeedItems";
import { Icon } from "../../Icon";
import { useRemoteFeed, useRemoteScreen, type RemoteScreen } from "./useRemoteChat";

/** Keys of the card when the options weren't recognised: the name for the computer, what is on the button, how it is read. */
const PLAIN_KEYS: { key: string; label: string; aria?: Key }[] = [
  { key: "1", label: "1" },
  { key: "2", label: "2" },
  { key: "3", label: "3" },
  { key: "up", label: "↑", aria: "remote.key.up" },
  { key: "down", label: "↓", aria: "remote.key.down" },
  { key: "enter", label: "Enter" },
  { key: "left", label: "←", aria: "remote.key.left" },
  { key: "right", label: "→", aria: "remote.key.right" },
  { key: "space", label: "Space" },
];
/** Below recognised options: what their numbers can't do. */
const MOVE_KEYS = PLAIN_KEYS.filter((k) => !/^\d$/.test(k.key));

/** How often and how soon to look again whether the agent has drawn its screen after a key. */
const REDRAWS = 4;
const REDRAW_MS = 120;

/** At most this many files wait to go with the next message (the computer takes no more). */
const MAX_FILES = 20;

type Attached = { name: string; file: string };

/** A picture of the conversation, fetched when it comes near the screen. */
function RemotePicture({
  computer,
  channel,
  session,
  src,
}: {
  computer: string;
  channel: string;
  session: string | null;
  src: string;
}) {
  const t = useT();
  const pic = pictureOf(src);
  const ask = pic && "ask" in pic ? pic.ask : null;
  const [got, setGot] = useState<{ ask: string; data: string | null } | null>(null);
  const box = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    if (!ask || !session) return;
    let live = true;
    const load = () =>
      void wholeText(async (offset) => {
        const { part } = await remote.call(computer, "feedImage", { channel, session, reference: ask, offset });
        return part;
      })
        .then((r) => {
          const p = r && !r.cut ? pictureOf(r.text) : null;
          if (live) setGot({ ask, data: p && "data" in p ? p.data : null });
        })
        .catch(() => {
          if (live) setGot({ ask, data: null });
        });
    const el = box.current;
    if (!el || typeof IntersectionObserver === "undefined") {
      load();
      return () => {
        live = false;
      };
    }
    const seen = new IntersectionObserver(
      (e) => {
        if (!e.some((x) => x.isIntersecting)) return;
        seen.disconnect();
        load();
      },
      { rootMargin: "400px" },
    );
    seen.observe(el);
    return () => {
      live = false;
      seen.disconnect();
    };
  }, [ask, computer, channel, session]);
  const data = pic && "data" in pic ? pic.data : got && got.ask === ask ? got.data : undefined;
  if (data) return <img src={data} alt="" />;
  return (
    <span ref={box} className="remote-picture muted small">
      <Icon name="image" size={18} />
      {data === null || !pic ? t("remote.noPicture") : t("common.loading")}
    </span>
  );
}

/** Everything the chat and the row of keys below it need to answer the agent. */
export function useAnswers(
  station: Station,
  channel: RemoteChannel,
  screen: RemoteScreen | null,
  look: () => Promise<RemoteScreen | null>,
  after: () => void,
) {
  const { fail } = useApp();
  const [sending, setSending] = useState(false);
  const id = station.computer.id;
  const run = async (what: () => Promise<unknown>) => {
    if (sending) return;
    setSending(true);
    try {
      await what();
    } catch (e) {
      noteFault(id, e);
      fail(e);
    } finally {
      setSending(false);
      // Also after a refusal: the screen has changed, and the person has to see the new one.
      after();
    }
  };
  /** Press a key and wait until the agent has drawn what it did: the next key is judged by that screen. */
  const press = async (key: string, seen: string) => {
    await remote.call(id, "pressKey", { channel: channel.uid, key, screen: seen });
    let now = await look();
    for (let i = 0; i < REDRAWS && now?.hash === seen; i++) {
      await new Promise((r) => setTimeout(r, REDRAW_MS));
      now = await look();
    }
    return now;
  };
  return {
    sending,
    press: (key: string) => void run(() => press(key, screen?.hash ?? "")),
    /** Send the ticked options: go to the row that does it, make sure it is the same question, and press Enter. */
    submit: () =>
      void run(async () => {
        if (!screen) return;
        const q = questionOf(screen.lines);
        if (!q?.submit) return;
        let now = screen;
        if (!q.submit.at) {
          const next = await press("tab", screen.hash);
          const then = next && questionOf(next.lines);
          // The next question or the summary is open already, or something else: the person has to see it first.
          if (!next || !then?.submit?.at || askedText(next.lines, then) !== askedText(screen.lines, q)) return;
          if (q.options.some((o, i) => o.on !== then.options[i]?.on)) return;
          now = next;
        }
        await press("enter", now.hash);
      }),
    interrupt: (hard: boolean) => void run(() => remote.call(id, "interrupt", { channel: channel.uid, hard })),
  };
}

function AskCard({
  question,
  tail,
  phone,
  disabled,
  onKey,
  onSubmit,
  onEsc,
  onTerminal,
}: {
  question: Question | null;
  tail: string[];
  phone: boolean;
  disabled: boolean;
  /** `null`: this device may only watch. */
  onKey: ((key: string) => void) | null;
  onSubmit: () => void;
  onEsc: () => void;
  onTerminal: () => void;
}) {
  const t = useT();
  return (
    <div className="chat-ask content-card stack" role="group" aria-label={t("flow.chat.waiting")}>
      <strong>{t("flow.chat.waiting")}</strong>
      <pre className="chat-screen">{tail.join("\n")}</pre>
      {onKey && (
        <>
          {question ? (
            <div className={phone ? "stack ask-options" : "row wrap chat-keys"}>
              {question.options.map((o) => (
                <button
                  key={o.key}
                  className={`btn${phone ? " opt" : " sm"}${o.key === question.yes?.key ? " primary" : ""}${o.marked ? " marked" : ""}`}
                  aria-pressed={o.on}
                  disabled={disabled}
                  onClick={() => onKey(o.key)}
                >
                  <b>{o.on ? <Icon name="check" size={14} /> : o.key}</b>
                  {o.label !== o.key && <span dir="auto">{o.label}</span>}
                </button>
              ))}
              {question.submit && (
                <button className={`btn primary${phone ? "" : " sm"}`} disabled={disabled} onClick={onSubmit}>
                  <Icon name="check" size={phone ? 20 : 15} />
                  {t("remote.submitChoice")}
                </button>
              )}
            </div>
          ) : (
            <p className="small" style={{ margin: 0 }}>
              {t("remote.unclear")}
            </p>
          )}
          <div className={phone ? "nums" : "row wrap chat-keys"} role="group" aria-label={t("flow.chat.keysHint")}>
            {(question ? MOVE_KEYS : PLAIN_KEYS).map((k) => (
              <button
                key={k.key}
                className={`btn${phone ? "" : " sm"}`}
                aria-label={k.aria && t(k.aria)}
                disabled={disabled}
                onClick={() => onKey(k.key)}
              >
                {k.label}
              </button>
            ))}
            {!phone && (
              <button className="btn sm" disabled={disabled} onClick={onEsc}>
                Esc
              </button>
            )}
          </div>
        </>
      )}
      <div className="row">
        <button className={`btn${phone ? "" : " sm"}`} onClick={onTerminal}>
          <Icon name="terminal" size={15} />
          {t("flow.chat.openTerminal")}
        </button>
      </div>
    </div>
  );
}

export function RemoteChat({
  station,
  channel,
  phone,
  onTerminal,
  onStart,
}: {
  station: Station;
  channel: RemoteChannel;
  phone: boolean;
  onTerminal: () => void;
  onStart: () => void;
}) {
  const t = useT();
  const { fail, toast } = useApp();
  const computer = station.computer.id;
  const uid = channel.uid;
  const online = station.contact === "online";
  const control = station.level === "control";
  const draftKey = `remote.draft.${channelKey(computer, uid)}`;

  const { screen, refresh: refreshScreen } = useRemoteScreen(computer, uid, online && channel.running);
  const status = screen ? statusLine(screen.lines) : null;
  const asks = !!screen?.asks;
  const feed = useRemoteFeed(computer, uid, online, channel.running && (!!status || channel.waiting));
  const answers = useAnswers(station, channel, screen, refreshScreen, () => {
    void refreshScreen();
    void feed.refresh();
  });
  // A question has its card.
  const live = useMemo(() => (screen && !screen.asks ? liveLines(screen.lines, feed.items) : []), [screen, feed.items]);
  const question = asks && screen ? questionOf(screen.lines) : null;
  // A question that has just come or changed isn't answered by a tap meant for the one before it.
  // Moving the mark or ticking an option leaves the question the same, so the next key can follow at once.
  const steady = useSteady(asks && screen ? `${uid} ${askedText(screen.lines, question)}` : null);
  const held = !online || answers.sending || (asks && !steady);

  const [text, setTextState] = useState(() => recall<string>(draftKey) ?? "");
  const setText = (v: string) => {
    setTextState(v);
    remember(draftKey, v);
  };
  const [files, setFiles] = useState<Attached[]>([]);
  const [uploading, setUploading] = useState(0);
  const [sending, setSending] = useState(false);
  const picker = useRef<HTMLInputElement>(null);
  const box = useRef<HTMLDivElement>(null);
  const stick = useRef(true);
  /** How far the feed's end was when earlier items were asked for: they come above, and what is read stays in place. */
  const above = useRef<number | null>(null);
  const showEarlier = () => {
    const el = box.current;
    if (!el || above.current !== null) return;
    stick.current = false;
    above.current = el.scrollHeight - el.scrollTop;
    feed
      .showEarlier()
      .catch(fail)
      .finally(() => requestAnimationFrame(() => (above.current = null)));
  };

  // What is on this screen has been seen here; at the computer itself the mark stays.
  useEffect(() => {
    if (channel.unread) markSeen(computer, uid);
  }, [channel.unread, computer, uid]);
  useLayoutEffect(() => {
    const el = box.current;
    if (el && stick.current) el.scrollTop = el.scrollHeight;
    else if (el && above.current !== null) el.scrollTop = el.scrollHeight - above.current;
  }, [feed.items, asks, status, live]);

  const canSend = online && control && channel.running && !asks && !sending && !uploading;
  const send = async () => {
    const msg = text.trim();
    if (!canSend || (!msg && !files.length)) return;
    setSending(true);
    try {
      await remote.call(computer, "sendMessage", { channel: uid, text: msg, files: files.map((f) => f.file) });
      setText("");
      setFiles([]);
      stick.current = true;
    } catch (e) {
      // The words stay in the field: they weren't taken, or it isn't known.
      noteFault(computer, e);
      if (codeOf(e) === "remote_agent_asks") await refreshScreen();
      fail(e);
    } finally {
      setSending(false);
      void feed.refresh();
      void refreshScreen();
    }
  };
  const attach = async (list: File[]) => {
    if (!list.length || !control || !online) return;
    if (files.length + list.length > MAX_FILES) return fail(new Error(t("remote.tooManyFiles", { n: MAX_FILES })));
    setUploading((n) => n + list.length);
    for (const f of list) {
      try {
        const name = nameFor(f);
        const file = await remote.upload(computer, uid, name, new Uint8Array(await f.arrayBuffer()));
        setFiles((l) => [...l, { name, file }]);
      } catch (e) {
        noteFault(computer, e);
        toast(`${f.name}: ${errorMessage(e)}`, "error");
      } finally {
        setUploading((n) => n - 1);
      }
    }
  };

  const picture: Picture = ({ src }) => (
    <RemotePicture computer={computer} channel={uid} session={feed.session} src={src} />
  );
  const name = station.computer.name;
  const placeholder = !channel.running
    ? t("flow.chat.notRunning")
    : phone
      ? t("remote.placeholderPhone", { channel: channel.name, name })
      : t("remote.placeholder", { name });

  const field = asks ? (
    <div className="input held" role="status">
      <Icon name="lock" size={18} />
      <span>
        <b>{t(phone ? "remote.heldShort" : "remote.held")}</b>
        <small>{t(text ? "remote.heldDraft" : "remote.heldEmpty")}</small>
      </span>
    </div>
  ) : (
    <textarea
      className="input"
      rows={phone ? 3 : Math.min(10, Math.max(2, text.split("\n").length))}
      value={text}
      disabled={!channel.running}
      placeholder={placeholder}
      aria-label={placeholder}
      onChange={(e) => setText(e.target.value)}
      onPaste={(e) => {
        const list = [...e.clipboardData.files];
        if (list.length) {
          e.preventDefault();
          void attach(list);
        }
      }}
      onKeyDown={(e) => {
        // On a phone Enter begins a new line; only the button sends.
        if (!phone && e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
          e.preventDefault();
          void send();
        }
      }}
    />
  );
  const attachments = (files.length > 0 || uploading > 0) && (
    <div className="row wrap remote-files">
      {files.map((f) => (
        <span key={f.file} className="badge">
          <Icon name="clip" size={13} />
          <span className="remote-file-name">{f.name}</span>
          <button
            className="icon-btn sm"
            aria-label={t("remote.removeFile", { name: f.name })}
            onClick={() => setFiles((l) => l.filter((x) => x !== f))}
          >
            <Icon name="x" size={13} />
          </button>
        </span>
      ))}
      {uploading > 0 && (
        <span className="small muted" role="status">
          {t("remote.uploading", { n: uploading })}
        </span>
      )}
    </div>
  );
  const input = (
    <input
      ref={picker}
      type="file"
      multiple
      hidden
      onChange={(e) => {
        const list = [...(e.target.files ?? [])];
        e.target.value = "";
        void attach(list);
      }}
    />
  );
  const sendLabel = t("remote.send", { name });
  const attachButton = (big: boolean) => (
    <button
      className={`icon-btn${big ? "" : " sm"}`}
      title={t("flow.chat.attach")}
      aria-label={t("flow.chat.attach")}
      disabled={!channel.running || !online}
      onClick={() => picker.current?.click()}
    >
      <Icon name="clip" size={big ? 21 : 16} />
    </button>
  );
  const start = !channel.running && !channel.ownCommand && control && (
    <button className="btn primary" disabled={!online} onClick={onStart}>
      <Icon name="play" size={16} />
      {t("flow.start")}
    </button>
  );
  const quick = (what: "yes" | "no") => {
    const o = question?.[what];
    return (
      <button
        className={`btn ${o ? (what === "yes" ? "primary" : "") : "idle"}`}
        disabled={held}
        aria-disabled={!o}
        onClick={() => (o ? answers.press(o.key) : toast(t(asks ? "remote.unclear" : "remote.noQuestion")))}
      >
        {t(what === "yes" ? "remote.yes" : "remote.no")}
        {o && <small>{o.key}</small>}
      </button>
    );
  };

  return (
    <div className={`flow-chat stack remote-chat${phone ? " phone" : ""}`}>
      <div
        className="flow-chat-feed stack"
        ref={box}
        onScroll={(e) => {
          const el = e.currentTarget;
          stick.current = el.scrollHeight - el.scrollTop - el.clientHeight < 40;
          if (feed.earlier && online && !stick.current && el.scrollTop < 200) showEarlier();
        }}
      >
        {feed.earlier && (
          <button className="btn sm chat-earlier" onClick={showEarlier}>
            {t("flow.chat.earlier")}
          </button>
        )}
        {!feed.loaded ? (
          <p className="muted chat-empty">{t("common.loading")}</p>
        ) : !feed.supported ? (
          <p className="muted chat-empty">{t("flow.chat.unreadable")}</p>
        ) : feed.items.length === 0 && !feed.error ? (
          <p className="muted chat-empty">{t(feed.fresh ? "flow.chat.fresh" : "flow.chat.empty")}</p>
        ) : (
          feed.items.map((it, i) => <FeedItemView key={i} it={it} picture={picture} />)
        )}
        {feed.loaded && channel.running && <LiveLines lines={live} />}
        {feed.error && (
          <p className="error-text small" role="alert">
            {feed.error}
          </p>
        )}
        {channel.running && status && !asks && (
          <p className="chat-status small row" role="status">
            <span className="chat-spin" aria-hidden />
            <span className="grow">{status}</span>
          </p>
        )}
        {asks && screen && (
          <AskCard
            question={question}
            tail={screenTail(aboveOptions(screen.lines, question), askSize(screen.lines, feed.items))}
            phone={phone}
            disabled={held}
            onKey={control ? answers.press : null}
            onSubmit={answers.submit}
            onEsc={() => answers.interrupt(false)}
            onTerminal={onTerminal}
          />
        )}
        {!channel.running && hasChat(channel) && (
          <p className="chat-note muted small">
            {t(remoteState(channel) === "failed" ? "flow.state.failed" : "remote.stopped")}
          </p>
        )}
      </div>
      {!control ? (
        <p className="remote-readonly">
          <Icon name="lock" size={20} />
          <span>{t("remote.viewOnly", { name })}</span>
        </p>
      ) : phone ? (
        <div className="remote-dock">
          {channel.running && (
            <div className="keys" role="group" aria-label={t("remote.keys")}>
              {quick("yes")}
              {quick("no")}
              <button className="btn" disabled={!online} onClick={() => answers.interrupt(false)}>
                Esc
              </button>
              <button className="btn danger" disabled={!online} onClick={() => answers.interrupt(true)}>
                Ctrl+C
              </button>
            </div>
          )}
          {attachments}
          {start || (
            <div className={`comp${asks ? " asks" : ""}`}>
              {field}
              {!asks && attachButton(true)}
              {!asks && (
                <button
                  className="btn primary send"
                  aria-label={sendLabel}
                  disabled={!canSend || (!text.trim() && !files.length)}
                  onClick={() => void send()}
                >
                  <Icon name="send" size={21} />
                </button>
              )}
            </div>
          )}
        </div>
      ) : (
        <div
          className="flow-chat-input stack"
          onDragOver={(e) => {
            if (e.dataTransfer.types.includes("Files")) e.preventDefault();
          }}
          onDrop={(e) => {
            if (!e.dataTransfer.files.length) return;
            e.preventDefault();
            void attach([...e.dataTransfer.files]);
          }}
        >
          {attachments}
          {field}
          <div className="row small chat-input-bar">
            {attachButton(false)}
            <span className="muted grow">{t("remote.filesGo", { name })}</span>
            {status && !asks && (
              <button className="btn sm" disabled={!online} onClick={() => answers.interrupt(false)}>
                <Icon name="stop" size={15} />
                {t("flow.chat.interrupt")}
              </button>
            )}
            {start || (
              <button
                className="btn sm primary"
                disabled={!canSend || (!text.trim() && !files.length)}
                onClick={() => void send()}
              >
                <Icon name="send" size={15} />
                {sendLabel}
              </button>
            )}
          </div>
        </div>
      )}
      {input}
    </div>
  );
}
