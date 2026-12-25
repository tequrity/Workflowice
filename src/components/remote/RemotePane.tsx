// The PC's Flow page while a channel of another computer is open. The plum frame and the band say where the words go:
// the two computers must not be mixed up.
import { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import type { RemoteChannel } from "../../api/remote";
import { useT, type Key } from "../../i18n";
import { TopBar } from "../../layout/Shell";
import { isSearchKey } from "../../lib/flow";
import { hasChat, remoteState } from "../../lib/remoteFlow";
import { remoteViewOf, setRemoteView } from "../../lib/remotePick";
import { retryComputer, type Station } from "../../lib/remoteStore";
import { ActionMenu, type MenuItem } from "../ActionMenu";
import { GitChips } from "../GitBadges";
import { Icon } from "../Icon";
import { RemoteFolder, useRemoteGit } from "./channel/RemoteFiles";
import { agentWord } from "./RemoteGroups";
import { RemoteStage } from "./channel/RemoteStage";
import { Unreachable } from "./Unreachable";
import { useRemotePanels } from "./channel/useRemotePanels";

export function RemotePane({
  station,
  channel,
  slot,
  items,
  onStart,
  onHere,
}: {
  station: Station;
  channel: RemoteChannel | null;
  /** The window's right column. */
  slot: HTMLElement | null;
  items: (ch: RemoteChannel) => MenuItem[];
  onStart: (ch: RemoteChannel) => void;
  onHere: () => void;
}) {
  const t = useT();
  const panels = useRemotePanels(station, channel);
  const git = useRemoteGit(station, channel && hasChat(channel) ? channel.folder : null);
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null);
  const [, redraw] = useState(0);
  const computer = station.computer.id;
  const name = station.computer.name;
  const broken = station.contact === "waiting";
  const shown = station.contact === "online" || broken;
  const view = channel ? remoteViewOf(computer, channel) : "chat";
  const choose = (v: "chat" | "term") => {
    if (channel) setRemoteView(computer, channel.uid, v);
    panels.close();
    redraw((n) => n + 1);
  };
  const { search } = panels;
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!isSearchKey(e) || !shown) return;
      e.preventDefault();
      search();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });
  const state = channel && remoteState(channel);
  const control = station.level === "control";
  return (
    <div className={`framewrap pcframe${broken ? " recon" : shown ? "" : " off"}`}>
      <TopBar
        title={shown && channel ? channel.name : name}
        sub={
          shown && channel ? (
            <>
              <b className="pcname">{t("remote.onComputer", { name })}</b> · {agentWord(channel, t)}
              {channel.folder && (
                <>
                  {" · "}
                  <bdi dir="ltr">{channel.folder}</bdi>
                </>
              )}
            </>
          ) : undefined
        }
      >
        {shown && (
          <button className="search-field" title={t("remote.searchTitle", { name })} onClick={panels.search}>
            <Icon name="search" size={16} />
            <span className="grow">{t("search.button")}</span>
            <kbd>Ctrl+Shift+F</kbd>
          </button>
        )}
      </TopBar>
      <section className="flow-center">
        {broken ? (
          <div className="rband recon" role="status">
            <span className="flow-dot recon" />
            <span className="grow">
              <b>{t("remote.brokenTitle", { name })}</b>
              <span className="small">{t("remote.brokenBody")}</span>
            </span>
            <button className="btn sm" onClick={() => void retryComputer(computer)}>
              {t("remote.retryNow")}
            </button>
          </div>
        ) : (
          shown && (
            <div className="rband">
              <Icon name="pc" size={20} />
              <span className="grow">
                <b>{t("remote.bandTitle", { name })}</b>
                <span className="small">{t(control ? "remote.bandBody" : "remote.bandView")}</span>
              </span>
              <button className="btn sm" onClick={onHere}>
                {t("remote.toHere")}
              </button>
            </div>
          )
        )}
        {!shown ? (
          <Unreachable station={station} onHere={onHere} />
        ) : panels.node ? (
          panels.node
        ) : !channel ? (
          <p className="muted chat-empty">
            {t(!station.channels ? "common.loading" : station.channels.length ? "remote.choose" : "remote.noChannels")}
          </p>
        ) : (
          <>
            <div className="flow-head row">
              <span className={`flow-dot ${state}`} aria-label={t(`flow.state.${state}` as Key)} />
              {hasChat(channel) && channel.folder !== null && (
                <GitChips state={git.state} checking={git.checking} full />
              )}
              <span className="grow" />
              {hasChat(channel) && channel.agent !== "local" && (
                <div className="seg flow-view" role="group" aria-label={t("flow.chat.view.hint")}>
                  {(["chat", "term"] as const).map((v) => {
                    const label = t(v === "chat" ? "flow.chat.view.chat" : "flow.chat.view.terminal");
                    return (
                      <button key={v} aria-pressed={view === v} title={label} onClick={() => choose(v)}>
                        <Icon name={v === "chat" ? "chat" : "terminal"} size={15} />
                        <span className="flow-head-label">{label}</span>
                      </button>
                    );
                  })}
                </div>
              )}
              {hasChat(channel) && channel.folder !== null && (
                <button className="btn sm" title={t("diff.title")} onClick={() => panels.show({ kind: "diff" })}>
                  <Icon name="history" size={15} />
                  <span className="flow-head-label">{t("diff.button")}</span>
                </button>
              )}
              {control && (
                <button
                  className="icon-btn sm"
                  title={t("flow.sess.menu")}
                  aria-label={t("flow.sess.menu")}
                  onClick={(e) => {
                    const r = e.currentTarget.getBoundingClientRect();
                    setMenu({ x: r.right - 220, y: r.bottom + 4 });
                  }}
                >
                  <Icon name="more" size={16} />
                </button>
              )}
            </div>
            <div className={`flow-stage${view === "chat" ? " chat" : ""}`}>
              <RemoteStage
                station={station}
                channel={channel}
                view={view}
                phone={false}
                onTerminal={() => choose("term")}
                onStart={() => onStart(channel)}
              />
            </div>
          </>
        )}
      </section>
      {menu && channel && <ActionMenu menu={menu} onClose={() => setMenu(null)} items={items(channel)} />}
      {panels.dialog}
      {slot &&
        createPortal(
          !shown ? (
            <section className="content-card metric">
              <h2>{t("remote.talksTitle")}</h2>
              <p className="muted small">{t("remote.talksBody", { name })}</p>
            </section>
          ) : (
            <>
              {channel && channel.agent !== "local" && (
                <RemoteControls
                  channel={channel}
                  items={items(channel)}
                  onStart={control && !channel.ownCommand ? () => onStart(channel) : null}
                  onCosts={channel.agent === "claude" ? () => panels.show({ kind: "costs" }) : null}
                />
              )}
              <section className="content-card flow-projects stack">
                <h2>
                  {t("flow.projects")} · <span className="pcname">{name}</span>
                </h2>
                <RemoteFolder
                  key={computer}
                  station={station}
                  start=""
                  channel={channel}
                  onOpen={(path) => panels.show({ kind: "file", path })}
                />
              </section>
            </>
          ),
          slot,
        )}
    </div>
  );
}

function RemoteControls({
  channel,
  items,
  onStart,
  onCosts,
}: {
  channel: RemoteChannel;
  items: MenuItem[];
  onStart: (() => void) | null;
  onCosts: (() => void) | null;
}) {
  const t = useT();
  // The same action, with its question, as in the menu.
  const stop = items.find((i) => i !== "sep" && i.icon === "stop");
  return (
    <section className="content-card metric" aria-label={t("metrics.controls")}>
      <h2>{t("metrics.controls")}</h2>
      <div className="row">
        {channel.running ? (
          <button className="btn grow" disabled={!stop} onClick={() => stop && stop !== "sep" && stop.run()}>
            <Icon name="stop" size={15} />
            {t("flow.stop")}
          </button>
        ) : (
          <button className="btn primary grow" disabled={!onStart} onClick={() => onStart?.()}>
            <Icon name="play" size={15} />
            {t("flow.start")}
          </button>
        )}
        {onCosts && (
          <button className="btn grow" title={t("cost.title")} onClick={onCosts}>
            <Icon name="stats" size={15} />
            {t("cost.button")}
          </button>
        )}
      </div>
    </section>
  );
}
