// What can be done with a channel on another computer: the menu items and the dialogs they open. Shared by the PC's
// channel list and the phone.
import { useState, type ReactNode } from "react";
import { remote, type RemoteChannel, type RemoteOps, type RemoteStart } from "../../api/remote";
import { useLang, useT } from "../../i18n";
import { setPin } from "../../lib/flowChat";
import { sizeLabel } from "../../lib/flowSessions";
import { channelKey, hasChat } from "../../lib/remoteFlow";
import { isOpen, noteFault, refreshChannels, type Station } from "../../lib/remoteStore";
import { useApp } from "../../state/app";
import type { MenuItem } from "../ActionMenu";
import { Picker, when } from "../FlowSessions";
import { NameDialog } from "../NameDialog";
import { Confirm } from "../ui";

type Sessions = RemoteOps["sessions"][1]["sessions"];
type Agents = RemoteOps["agents"][1]["agents"]["agents"];
type Dialog =
  | { kind: "new" | "stop" | "delete" | "rename"; ch: RemoteChannel }
  | { kind: "resume"; ch: RemoteChannel; list: Sessions | null };

/** The size a started program gets until somebody shows it at another one. */
const SIZE = { cols: 120, rows: 36 };

const agentsOf = new Map<string, Agents>();
/** What can run on a computer; asked once. */
export async function remoteAgents(computer: string): Promise<Agents> {
  const have = agentsOf.get(computer);
  if (have) return have;
  const { agents } = await remote.call(computer, "agents", {});
  agentsOf.set(computer, agents);
  return agents;
}

export function useRemoteActions(station: Station | null, select: (uid: string) => void) {
  const t = useT();
  const lang = useLang();
  const { fail, toast } = useApp();
  const [dialog, setDialog] = useState<Dialog | null>(null);
  const computer = station?.computer.id ?? "";
  const close = () => setDialog(null);

  const run = async (f: () => Promise<unknown>): Promise<boolean> => {
    try {
      await f();
      return true;
    } catch (e) {
      noteFault(computer, e);
      fail(e);
      return false;
    } finally {
      void refreshChannels(computer);
    }
  };
  const start = async (ch: RemoteChannel, from: RemoteStart, restart = false) => {
    const key = channelKey(computer, ch.uid);
    let old: string | null = null;
    // After "New session" the folder's latest conversation is still the old one until the agent writes the new one.
    if ("new" in from && hasChat(ch) && ch.agent !== "local")
      old = await remote.call(computer, "sessions", { channel: ch.uid }).then(
        (v) => v.sessions[0]?.id ?? null,
        () => null,
      );
    const ok = await run(() => remote.call(computer, "start", { channel: ch.uid, ...SIZE, from, restart }));
    if (!ok) return;
    if ("session" in from) setPin(key, { session: from.session.id });
    else setPin(key, "new" in from ? { fresh: true, old } : undefined);
    select(ch.uid);
  };
  const newSession = (ch: RemoteChannel) =>
    // Working right now: ask first, its answer would be cut off.
    ch.running && !ch.waiting ? setDialog({ kind: "new", ch }) : void start(ch, { new: {} }, true);
  const resume = (ch: RemoteChannel) => {
    setDialog({ kind: "resume", ch, list: null });
    remote
      .call(computer, "sessions", { channel: ch.uid })
      .then((list) => setDialog((d) => (d?.kind === "resume" && d.ch.uid === ch.uid ? { ...d, list } : d)))
      .catch((e) => {
        close();
        noteFault(computer, e);
        fail(e);
      });
  };

  const items = (ch: RemoteChannel): MenuItem[] => {
    if (station?.level !== "control") return [];
    const out: MenuItem[] = [];
    if (hasChat(ch) && ch.agent !== "local") {
      out.push(
        { label: t("flow.sess.new"), icon: "plus", run: () => newSession(ch) },
        { label: t("flow.sess.resume"), icon: "history", run: () => resume(ch) },
      );
      if (ch.running)
        out.push({
          label: t("flow.sess.compact"),
          icon: "compress",
          run: () =>
            void run(() => remote.call(computer, "compact", { channel: ch.uid })).then(
              (ok) => ok && toast(t("remote.compacting")),
            ),
        });
      out.push("sep");
    }
    out.push({ label: t("flow.rename"), icon: "edit", run: () => setDialog({ kind: "rename", ch }) });
    // The own agent has no process of its own to start or stop.
    if (ch.agent !== "local") {
      if (ch.running)
        out.push({
          label: t(hasChat(ch) ? "remote.stopAgent" : "flow.stop"),
          icon: "stop",
          danger: true,
          run: () => setDialog({ kind: "stop", ch }),
        });
      else if (!ch.ownCommand)
        out.push({
          label: t(hasChat(ch) ? "remote.startAgent" : "flow.start"),
          icon: "play",
          run: () => void start(ch, { continue: {} }),
        });
    }
    out.push({
      label: t("flow.deleteChannel"),
      icon: "trash",
      danger: true,
      run: () => setDialog({ kind: "delete", ch }),
    });
    return out;
  };

  const name = station?.computer.name ?? "";
  let dialogs: ReactNode = null;
  if (dialog?.kind === "new")
    dialogs = (
      <Confirm
        text={t("flow.sess.confirmNew")}
        yesLabel={t("flow.sess.new")}
        onNo={close}
        onYes={() => {
          close();
          void start(dialog.ch, { new: {} }, true);
        }}
      />
    );
  else if (dialog?.kind === "stop")
    dialogs = (
      <Confirm
        danger
        text={t("remote.stopConfirm", { channel: dialog.ch.name, name })}
        yesLabel={t("flow.stop")}
        onNo={close}
        onYes={() => {
          close();
          void run(() => remote.call(computer, "stop", { channel: dialog.ch.uid }));
        }}
      />
    );
  else if (dialog?.kind === "delete")
    dialogs = (
      <Confirm
        danger
        text={`${t("flow.deleteConfirm", { name: dialog.ch.name })} (${name})`}
        yesLabel={t("common.delete")}
        onNo={close}
        onYes={() => {
          close();
          void run(() => remote.call(computer, "deleteChannel", { channel: dialog.ch.uid }));
        }}
      />
    );
  else if (dialog?.kind === "rename")
    dialogs = (
      <NameDialog
        title={t("flow.rename")}
        initial={dialog.ch.name}
        onClose={close}
        onSave={(v) => {
          close();
          void run(() => remote.call(computer, "renameChannel", { channel: dialog.ch.uid, name: v.trim() }));
        }}
      />
    );
  else if (dialog?.kind === "resume")
    dialogs = (
      <Picker
        title={t("flow.sess.resumeTitle")}
        items={dialog.list && dialog.list.sessions}
        empty={t(dialog.list && !dialog.list.supported ? "flow.sess.unsupported" : "flow.sess.none")}
        action={t("flow.sess.resume")}
        meta={(s) => [when(s.updated, lang), s.bytes ? sizeLabel(s.bytes, lang) : ""].filter(Boolean).join(" · ")}
        onClose={close}
        onPick={(s) => {
          close();
          void start(dialog.ch, { session: { id: s.id } }, true);
        }}
      />
    );
  return {
    items,
    dialogs: isOpen(station) ? dialogs : null,
    start: (ch: RemoteChannel) => void start(ch, { continue: {} }),
  };
}
