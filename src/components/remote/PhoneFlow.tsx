// Flow on a phone: the agents of the person's computers. One screen: the computer on top, its channels in a strip with
// those that wait first, and below the chat, the terminal or the files. Nothing of it is shown before the person has
// confirmed their presence.
import { useEffect, useState } from "react";
import type { RemoteChannel } from "../../api/remote";
import { useT, type Key } from "../../i18n";
import { hasChat, remoteState, waitingFirst, type RemoteViewKind } from "../../lib/remoteFlow";
import { setWatched } from "../../lib/remotePick";
import { confirmed, isOpen, refreshComputers, useStations, type Station } from "../../lib/remoteStore";
import { useSecureScreen } from "../../lib/secureScreen";
import { useHeldChannel } from "../../lib/useHeld";
import { useSaved } from "../../lib/useSaved";
import { useApp } from "../../state/app";
import type { MenuItem } from "../ActionMenu";
import { Icon, type IconName } from "../Icon";
import { Modal } from "../ui";
import { AddComputer } from "./pair/AddComputer";
import { ConfirmPresence } from "./pair/ConfirmPresence";
import { NewRemoteChannel } from "./NewRemoteChannel";
import { RemoteFiles } from "./channel/RemoteFiles";
import { agentWord } from "./RemoteGroups";
import { RemoteStage } from "./channel/RemoteStage";
import { contactDot, Unreachable, useContactWord } from "./Unreachable";
import { useRemoteActions } from "./useRemoteActions";
import { useRemotePanels } from "./channel/useRemotePanels";

type Saved = { computer: string; channels: Record<string, string> };
const savedOf = (v: unknown): Saved | null =>
  v && typeof v === "object" && "computer" in v && "channels" in v ? (v as Saved) : null;

/** The computer to open: the one chosen before, else one that answers. */
export const pickStation = (list: Station[], id: string | undefined): Station | null =>
  list.find((s) => s.computer.id === id) ??
  list.find((s) => s.contact === "online" || s.contact === "confirm") ??
  list[0] ??
  null;

/** Nothing is drawn until Android has closed the window to screenshots and the list of recent apps. */
export function PhoneFlow() {
  return useSecureScreen() ? <Unlocked /> : <div className="remote-phone" />;
}

function Unlocked() {
  const t = useT();
  const { settings, setSetting, setHelpOpen, dark } = useApp();
  const stations = useStations(true);
  const [saved, setSaved, picked] = useSaved<Saved>(savedOf(settings.remoteOpen));
  const [view, setView] = useState<RemoteViewKind>("chat");
  const [sheet, setSheet] = useState<"pcs" | "chans" | "menu" | null>(null);
  const [adding, setAdding] = useState(false);
  const [making, setMaking] = useState(false);
  const word = useContactWord();

  // The computer on the screen stays there when another one answers first.
  const [held, setHeld] = useState<string>();
  const station = pickStation(
    stations ?? [],
    stations?.some((s) => s.computer.id === saved?.computer) ? saved?.computer : held,
  );
  const computer = station?.computer.id ?? "";
  const shown = isOpen(station);
  if (station && (shown || station.contact === "confirm") && held !== computer) setHeld(computer);
  const list = station?.channels ?? null;
  const channel = useHeldChannel(computer, shown ? list : null, saved?.channels[computer]);
  const panels = useRemotePanels(station, channel);
  const open = (id: string, uid?: string) => {
    const next: Saved = { computer: id, channels: { ...saved?.channels, ...(uid ? { [id]: uid } : {}) } };
    picked();
    setSaved(next);
    setSetting("remoteOpen", next).catch(() => {});
    setSheet(null);
    panels.close();
  };
  const actions = useRemoteActions(station, (uid) => open(computer, uid));
  const uid = channel?.uid ?? null;
  useEffect(() => {
    setWatched(uid ? { computer, uid } : null);
    return () => setWatched(null);
  }, [computer, uid]);

  if (adding)
    return (
      <div className="remote-phone">
        <AddComputer
          dark={dark}
          onCancel={() => setAdding(false)}
          onDone={(c) => {
            setAdding(false);
            void refreshComputers().catch(() => {});
            open(c.id);
          }}
        />
      </div>
    );
  if (!stations || !station)
    return (
      <div className="remote-phone">
        <header className="topbar">
          <div className="topbar-title grow">
            <h1>{t("nav.flow")}</h1>
          </div>
          <button className="icon-btn" aria-label={t("common.help")} onClick={() => setHelpOpen(true)}>
            <Icon name="help" size={21} />
          </button>
        </header>
        <div className="remote-stage center">
          {!stations ? (
            <p className="muted" role="status">
              {t("common.loading")}
            </p>
          ) : (
            <>
              <span className="bigic">
                <Icon name="pc" size={46} />
              </span>
              <h2>{t("remote.firstTitle")}</h2>
              <p>{t("remote.firstBody")}</p>
              <button className="btn primary" onClick={() => setAdding(true)}>
                <Icon name="qr" size={20} />
                {t("remote.add")}
              </button>
              <p className="muted small">{t("remote.firstWhere")}</p>
            </>
          )}
        </div>
      </div>
    );

  // A plain terminal has no chat, the own agent no terminal.
  const at: RemoteViewKind =
    view === "files" || !channel ? view : !hasChat(channel) ? "term" : channel.agent === "local" ? "chat" : view;
  const go = (v: RemoteViewKind) => {
    panels.close();
    setView(v);
  };
  const viewButton = (v: RemoteViewKind, icon: IconName, label: string) => (
    <button
      className="icon-btn"
      aria-label={label}
      aria-pressed={at === v && !panels.node}
      // The system Back leads from the terminal and the files to the chat.
      data-back={v === "chat" && at !== "chat" ? "" : undefined}
      onClick={() => go(v)}
    >
      <Icon name={icon} size={21} />
    </button>
  );
  const menu: MenuItem[] = [
    ...(channel ? actions.items(channel) : []),
    ...(shown
      ? ([
          "sep",
          ...(channel?.agent === "claude"
            ? [{ label: t("cost.button"), icon: "stats" as const, run: () => panels.show({ kind: "costs" }) }]
            : []),
          { label: t("search.title"), icon: "search", run: panels.search },
        ] as MenuItem[])
      : []),
    { label: t("common.help"), icon: "help", run: () => setHelpOpen(true) },
  ];
  const name = station.computer.name;
  return (
    <div className="remote-phone" data-view={at}>
      <header className="topbar">
        <button
          className="pcbtn"
          aria-label={t("remote.pickNow", { name })}
          aria-haspopup="dialog"
          onClick={() => setSheet("pcs")}
        >
          <span className={`flow-dot ${contactDot(station)}`} />
          <span>{name}</span>
          <Icon name="chevronDown" size={16} />
        </button>
        {channel && (
          <>
            {hasChat(channel) && viewButton("chat", "chat", t("flow.chat.view.chat"))}
            {channel.agent !== "local" && viewButton("term", "terminal", t("flow.chat.view.terminal"))}
            {viewButton("files", "file", t("remote.filesView"))}
          </>
        )}
        <button
          className="icon-btn"
          aria-label={t("flow.sess.menu")}
          aria-haspopup="dialog"
          onClick={() => setSheet("menu")}
        >
          <Icon name="more" size={21} />
        </button>
      </header>
      {station.contact === "confirm" ? (
        <ConfirmPresence
          key={computer}
          computer={station.computer}
          onConfirmed={() => confirmed(computer)}
          onAddAgain={() => setAdding(true)}
        />
      ) : !shown ? (
        <div className="remote-stage pad">
          <Unreachable station={station} />
        </div>
      ) : (
        <>
          <div className="strip" role="group" aria-label={t("flow.channels")}>
            <button
              className="sbtn"
              aria-label={t("remote.allChannels")}
              aria-haspopup="dialog"
              onClick={() => setSheet("chans")}
            >
              <Icon name="list" size={21} />
            </button>
            {waitingFirst(list ?? []).map((c) => {
              const st = remoteState(c);
              return (
                <button
                  key={c.uid}
                  className={c.waiting ? "w" : undefined}
                  aria-current={c.uid === uid ? "true" : undefined}
                  aria-label={`${c.name}, ${t(`flow.state.${st}` as Key)}`}
                  onClick={() => open(computer, c.uid)}
                >
                  <span className={`flow-dot ${st}`} />
                  <span>{c.name}</span>
                </button>
              );
            })}
          </div>
          {station.contact === "waiting" && (
            <p className="remote-broken small" role="status">
              <span className="flow-dot recon" />
              {t("remote.reconnecting", { name })}
            </p>
          )}
          {panels.node ? (
            <div className="remote-stage pad">
              <button className="btn sm" data-back onClick={panels.close}>
                <Icon name="chevronLeft" size={16} />
                {t("common.back")}
              </button>
              <div className="remote-scroll">{panels.node}</div>
            </div>
          ) : !channel ? (
            <div className="remote-stage center">
              <p className="muted">
                {t(!list ? "common.loading" : list.length ? "remote.choose" : "remote.noChannels")}
              </p>
              {list?.length === 0 && station.level === "control" && (
                <button className="btn primary" onClick={() => setMaking(true)}>
                  <Icon name="plus" size={18} />
                  {t("flow.newChannel")}
                </button>
              )}
            </div>
          ) : at === "files" ? (
            <RemoteFiles key={channel.uid} station={station} channel={channel} />
          ) : (
            <div className="remote-stage">
              <RemoteStage
                station={station}
                channel={channel}
                view={at}
                phone
                onTerminal={() => go("term")}
                onStart={() => actions.start(channel)}
              />
            </div>
          )}
        </>
      )}
      {sheet === "pcs" && (
        <Modal sheet title={t("remote.pickTitle")} onClose={() => setSheet(null)}>
          <div>
            {stations.map((s) => {
              const waits = (s.channels ?? []).filter((c) => c.waiting).length;
              return (
                <Row
                  key={s.computer.id}
                  mark={<span className={`flow-dot ${contactDot(s)}`} />}
                  title={s.computer.name}
                  note={`${word(s)}${waits ? ` · ${t("remote.waitCount", { n: waits })}` : ""}`}
                  current={s === station}
                  onClick={() => open(s.computer.id)}
                />
              );
            })}
            <div className="menu-sep" />
            <Row
              mark={<Icon name="qr" size={20} />}
              title={t("remote.add")}
              note={t("remote.addNote")}
              onClick={() => {
                setSheet(null);
                setAdding(true);
              }}
            />
          </div>
        </Modal>
      )}
      {sheet === "chans" && shown && (
        <Modal sheet title={`${t("flow.channels")} · ${name}`} onClose={() => setSheet(null)}>
          <div>
            {waitingFirst(list ?? []).map((c: RemoteChannel) => (
              <Row
                key={c.uid}
                mark={<span className={`flow-dot ${remoteState(c)}`} />}
                title={c.name}
                note={`${t(`flow.state.${remoteState(c)}` as Key)} · ${agentWord(c, t)}`}
                current={c.uid === uid}
                onClick={() => open(computer, c.uid)}
              />
            ))}
            {station.level === "control" && (
              <>
                <div className="menu-sep" />
                <Row
                  mark={<Icon name="plus" size={20} />}
                  title={t("flow.newChannel")}
                  onClick={() => {
                    setSheet(null);
                    setMaking(true);
                  }}
                />
              </>
            )}
          </div>
        </Modal>
      )}
      {sheet === "menu" && (
        <Modal sheet title={channel ? `${channel.name} · ${name}` : name} onClose={() => setSheet(null)}>
          <div>
            {menu.map((i, k) =>
              i === "sep" ? (
                <div key={k} className="menu-sep" />
              ) : (
                <Row
                  key={i.label}
                  mark={<Icon name={i.icon} size={20} />}
                  title={i.label}
                  danger={i.danger}
                  onClick={() => {
                    setSheet(null);
                    i.run();
                  }}
                />
              ),
            )}
          </div>
        </Modal>
      )}
      {making && shown && (
        <NewRemoteChannel
          station={station}
          onClose={() => setMaking(false)}
          onMade={(made) => {
            setMaking(false);
            open(computer, made);
          }}
        />
      )}
      {actions.dialogs}
      {panels.dialog}
    </div>
  );
}

function Row({
  mark,
  title,
  note,
  current,
  danger,
  onClick,
}: {
  mark: React.ReactNode;
  title: string;
  note?: string;
  current?: boolean;
  danger?: boolean;
  onClick: () => void;
}) {
  return (
    <button className={`mi${danger ? " danger" : ""}`} aria-current={current ? "true" : undefined} onClick={onClick}>
      {mark}
      <span className="t">
        <b>{title}</b>
        {note && <small>{note}</small>}
      </span>
    </button>
  );
}
