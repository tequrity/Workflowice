// The Flow channel's session controls: menu items (new session, resume a chosen one, compact, export, import…), the
// dialogs they open, and a quiet hint when the conversation gets long. The page passes in how to start and restart a
// channel; everything about sessions lives here.
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import { api, type AgentSession, type ChatListing, type FlowChannel, type SessionsView, type StartFrom } from "../api";
import { useLang, useT } from "../i18n";
import { compactCommand, copyName, isAgentCli, isLong, sizeLabel } from "../lib/flowSessions";
import { useApp } from "../state/app";
import type { MenuItem } from "./ActionMenu";
import { pasteToTerminal } from "./FlowTerminal";
import { Icon } from "./Icon";
import { Confirm, Modal } from "./ui";

type Actions = {
  channels: FlowChannel[];
  select: (id: number) => void;
  /** Start a stopped channel, or stop and start a running one, with the chosen conversation. */
  launch: (ch: FlowChannel, from: StartFrom) => Promise<void>;
  reload: () => Promise<void>;
};

/** Type text into the agent's prompt and press Enter, once its terminal is on screen and running (a channel just
 *  started takes a moment). */
async function typeIntoAgent(id: number, text: string, select: (id: number) => void): Promise<boolean> {
  select(id);
  for (let i = 0; i < 40; i++) {
    await new Promise((r) => setTimeout(r, i ? 300 : 50));
    if (pasteToTerminal(id, text, true)) return true;
  }
  return false;
}

export function when(ms: number | null, lang: string): string {
  return ms ? new Date(ms).toLocaleString(lang, { dateStyle: "medium", timeStyle: "short" }) : "";
}

/** A list to pick a session or a conversation from, newest first, with a filter by title. */
export function Picker<T extends { id: string; title: string }>({
  title,
  items,
  empty,
  meta,
  action,
  onPick,
  onClose,
}: {
  title: string;
  items: T[] | null;
  empty: string;
  meta: (x: T) => string;
  action: string;
  onPick: (x: T) => void;
  onClose: () => void;
}) {
  const t = useT();
  const [q, setQ] = useState("");
  const shown = useMemo(() => {
    const s = q.trim().toLowerCase();
    return (items ?? []).filter((x) => !s || x.title.toLowerCase().includes(s));
  }, [items, q]);
  return (
    <Modal title={title} onClose={onClose}>
      {items === null ? (
        <p className="muted">{t("common.loading")}</p>
      ) : items.length === 0 ? (
        <p className="muted">{empty}</p>
      ) : (
        <>
          {items.length > 6 && (
            <input
              className="input"
              value={q}
              onChange={(e) => setQ(e.target.value)}
              placeholder={t("flow.sess.filter")}
              aria-label={t("flow.sess.filter")}
            />
          )}
          <ul className="sess-list" role="list">
            {shown.map((x, i) => (
              <li key={x.id}>
                <button
                  className="sess-item"
                  onClick={() => onPick(x)}
                  title={action}
                  // Keyboard: the newest one is ready for Enter, arrows/Tab move on.
                  autoFocus={i === 0 && items.length <= 6}
                >
                  <span className="sess-title">{x.title || t("flow.sess.untitled")}</span>
                  <span className="muted small">{meta(x)}</span>
                </button>
              </li>
            ))}
          </ul>
        </>
      )}
    </Modal>
  );
}

type Dialog =
  | { kind: "resume" | "export"; ch: FlowChannel }
  | { kind: "chats"; ch: FlowChannel; path: string; listing: ChatListing }
  | { kind: "confirmNew"; ch: FlowChannel };

/** Menu items and dialogs for the channel's sessions. */
export function useSessionMenu(a: Actions): {
  items: (ch: FlowChannel) => MenuItem[];
  dialogs: ReactNode;
  newSession: (ch: FlowChannel) => void;
} {
  const t = useT();
  const lang = useLang();
  const { fail, toast } = useApp();
  const [dialog, setDialog] = useState<Dialog | null>(null);
  const [list, setList] = useState<SessionsView | null>(null);
  const [local, setLocal] = useState<{ id: string; title: string; updatedAt: number; count: number }[] | null>(null);

  const newSession = useCallback(
    (ch: FlowChannel) => {
      // Working right now (not waiting for the person): ask first, a reply would be cut off.
      if (ch.running && !ch.waiting) setDialog({ kind: "confirmNew", ch });
      else void a.launch(ch, { kind: "new" }).catch(fail);
    },
    [a, fail],
  );

  const openList = useCallback(
    (kind: "resume" | "export", ch: FlowChannel) => {
      setList(null);
      setLocal(null);
      setDialog({ kind, ch });
      if (ch.agent === "local")
        api
          .localConversations(ch.id)
          .then((r) => setLocal(r.list))
          .catch((e) => (fail(e), setLocal([])));
      else
        api
          .flowSessions(ch.id)
          .then(setList)
          .catch((e) => (fail(e), setList({ supported: false, sessions: [], contextTokens: null })));
    },
    [fail],
  );

  const exportTo = useCallback(
    async (ch: FlowChannel, session: string) => {
      const dest = await openDialog({ directory: true, multiple: false, title: t("flow.sess.exportWhere") });
      if (typeof dest !== "string") return;
      const dir = await api.flowSessionExport(ch.id, session, dest);
      toast(t("flow.sess.exported"), "info", {
        label: t("flow.sess.showFolder"),
        run: () => void revealItemInDir(dir).catch(fail),
      });
    },
    [fail, t, toast],
  );

  const hand = useCallback(
    async (ch: FlowChannel, text: string) => {
      if (!ch.running) await a.launch(ch, { kind: "continue" });
      if (!(await typeIntoAgent(ch.id, text, a.select))) toast(t("flow.sess.notRunning"), "error");
    },
    [a, t, toast],
  );

  const importInto = useCallback(
    async (ch: FlowChannel) => {
      const path = await openDialog({
        multiple: false,
        title: t("flow.sess.importWhat"),
        filters: [{ name: t("flow.sess.importFilter"), extensions: ["md", "zip", "jsonl", "json", "html"] }],
      });
      if (typeof path !== "string") return;
      const r = await api.flowSessionImport(ch.id, path);
      if (r.kind === "session") await a.launch(ch, { kind: "session", id: r.id });
      else if (r.kind === "prompt") await hand(ch, r.text);
      else setDialog({ kind: "chats", ch, path, listing: r.listing });
    },
    [a, hand, t],
  );

  const copyId = useCallback(
    async (ch: FlowChannel) => {
      const v = await api.flowSessions(ch.id);
      const id = v.sessions[0]?.id;
      if (!id) return toast(t("flow.sess.none"), "info");
      await navigator.clipboard.writeText(id);
      toast(t("flow.sess.idCopied"), "info");
    },
    [t, toast],
  );

  const duplicate = useCallback(
    async (ch: FlowChannel) => {
      const name = copyName(
        ch.name,
        a.channels.map((c) => c.name),
      );
      const c = await api.flowCreateChannel(name, ch.dir, ch.agent, ch.command);
      await a.reload();
      a.select(c.id);
    },
    [a],
  );

  const items = useCallback(
    (ch: FlowChannel): MenuItem[] => {
      const run = (f: () => Promise<unknown> | void) => () => void Promise.resolve(f()).catch(fail);
      const out: MenuItem[] = [];
      if (isAgentCli(ch)) {
        out.push(
          { label: t("flow.sess.new"), icon: "plus", run: () => newSession(ch) },
          { label: t("flow.sess.resume"), icon: "history", run: () => openList("resume", ch) },
        );
        if (!ch.running)
          out.push({
            label: t("flow.sess.continue"),
            icon: "play",
            run: run(() => a.launch(ch, { kind: "continue" })),
          });
        const compact = compactCommand(ch.agent);
        if (ch.running && compact)
          out.push({ label: t("flow.sess.compact"), icon: "compress", run: run(() => hand(ch, compact)) });
        out.push({ label: t("flow.sess.copyId"), icon: "copy", run: run(() => copyId(ch)) });
      }
      // The own agent's conversations can be exported; importing into it is not there yet (it has no terminal to
      // hand the conversation to).
      if (ch.agent !== "custom")
        out.push({ label: t("flow.sess.export"), icon: "download", run: () => openList("export", ch) });
      if (isAgentCli(ch)) out.push({ label: t("flow.sess.import"), icon: "file", run: run(() => importInto(ch)) });
      out.push(
        "sep",
        { label: t("flow.sess.openDir"), icon: "folder", run: run(() => api.flowOpenDir(ch.id)) },
        { label: t("flow.sess.duplicate"), icon: "duplicate", run: run(() => duplicate(ch)) },
      );
      return out;
    },
    [a, copyId, duplicate, fail, hand, importInto, newSession, openList, t],
  );

  const close = () => setDialog(null);
  let dialogs: ReactNode = null;
  if (dialog?.kind === "confirmNew") {
    const ch = dialog.ch;
    dialogs = (
      <Confirm
        text={t("flow.sess.confirmNew")}
        yesLabel={t("flow.sess.new")}
        onNo={close}
        onYes={() => {
          close();
          void a.launch(ch, { kind: "new" }).catch(fail);
        }}
      />
    );
  } else if (dialog?.kind === "resume" || dialog?.kind === "export") {
    const ch = dialog.ch;
    const resume = dialog.kind === "resume";
    const sessions: AgentSession[] | null =
      ch.agent === "local"
        ? local && local.map((c) => ({ id: c.id, title: c.title, started: null, updated: c.updatedAt, bytes: 0 }))
        : list && list.sessions;
    const empty = list && !list.supported ? t("flow.sess.unsupported") : t("flow.sess.none");
    dialogs = (
      <Picker
        title={t(resume ? "flow.sess.resumeTitle" : "flow.sess.exportTitle")}
        items={sessions}
        empty={empty}
        action={t(resume ? "flow.sess.resume" : "flow.sess.export")}
        meta={(s) => [when(s.updated, lang), s.bytes ? sizeLabel(s.bytes, lang) : ""].filter(Boolean).join(" · ")}
        onClose={close}
        onPick={(s) => {
          close();
          if (resume) void a.launch(ch, { kind: "session", id: s.id }).catch(fail);
          else void exportTo(ch, s.id).catch(fail);
        }}
      />
    );
  } else if (dialog?.kind === "chats") {
    const { ch, path, listing } = dialog;
    const source = { chatGpt: "ChatGPT", claudeAi: "Claude.ai", gemini: "Gemini" }[listing.source];
    dialogs = (
      <Picker
        title={t("flow.sess.chatsTitle", { source })}
        items={listing.chats}
        empty={t("flow.sess.none")}
        action={t("flow.sess.import")}
        meta={(c) => [when(c.updated, lang), t("flow.sess.messages", { n: c.messages })].filter(Boolean).join(" · ")}
        onClose={close}
        onPick={(c) => {
          close();
          void api
            .flowChatTake(ch.id, path, c.id)
            .then((text) => hand(ch, text))
            .catch(fail);
        }}
      />
    );
  }
  return { items, dialogs, newSession };
}

/** A quiet strip in a running agent channel when its conversation has grown long: start a new session or compact. It
 *  checks once a minute and can be hidden for the session it is about. */
export function LongSessionHint({ ch, onNew }: { ch: FlowChannel; onNew: (ch: FlowChannel) => void }) {
  const t = useT();
  // The long session, for the channel it was found in (a stale answer for another channel or a stopped one is ignored).
  const [found, setFound] = useState<{ ch: number; session: string | null } | null>(null);
  const [hidden, setHidden] = useState<string[]>(() => JSON.parse(sessionStorage.getItem("flowLongHidden") ?? "[]"));
  const { id, running, agent } = ch;
  useEffect(() => {
    if (!running || !isAgentCli({ agent, command: "" })) return;
    let alive = true;
    const check = () =>
      api
        .flowSessions(id)
        .then((v) => {
          const latest = v.sessions[0];
          if (alive) setFound({ ch: id, session: latest && isLong(latest, v.contextTokens) ? latest.id : null });
        })
        .catch(() => {});
    void check();
    const iv = setInterval(check, 60_000);
    return () => {
      alive = false;
      clearInterval(iv);
    };
  }, [id, running, agent]);
  const long = running && found?.ch === id ? found.session : null;
  if (!long || hidden.includes(long)) return null;
  const compact = compactCommand(ch.agent);
  const hide = () => {
    const n = [...hidden, long];
    setHidden(n);
    sessionStorage.setItem("flowLongHidden", JSON.stringify(n));
  };
  return (
    <div className="flow-theme-note row small" role="status">
      <Icon name="info" size={15} />
      <span className="grow">{t("flow.sess.long")}</span>
      <button className="btn sm" onClick={() => onNew(ch)}>
        <Icon name="plus" size={15} />
        {t("flow.sess.new")}
      </button>
      {compact && (
        <button className="btn sm" onClick={() => void pasteToTerminal(ch.id, compact, true)}>
          <Icon name="minus" size={15} />
          {t("flow.sess.compact")}
        </button>
      )}
      <button className="icon-btn sm" onClick={hide} title={t("flow.sess.hide")} aria-label={t("flow.sess.hide")}>
        <Icon name="x" size={15} />
      </button>
    </div>
  );
}
