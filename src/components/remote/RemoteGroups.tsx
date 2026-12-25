// The channels of the person's other computers, below this computer's own: a group for each computer.
import { useState } from "react";
import { remote, type RemoteChannel } from "../../api/remote";
import { useT, type Key } from "../../i18n";
import { isMiddleClick } from "../../lib/flow";
import { moveChannel, remoteState } from "../../lib/remoteFlow";
import type { RemotePick } from "../../lib/remotePick";
import { refreshChannels, type Station } from "../../lib/remoteStore";
import { useApp } from "../../state/app";
import { Icon } from "../Icon";
import { contactDot, useContactWord } from "./Unreachable";

export function GroupHead({
  name,
  dot,
  open,
  waiting,
  far,
  current,
  onClick,
  onAdd,
}: {
  name: string;
  dot: string;
  /** `null`: there is nothing to unfold. */
  open: boolean | null;
  waiting: number;
  far?: boolean;
  current?: boolean;
  onClick: () => void;
  onAdd?: () => void;
}) {
  const t = useT();
  return (
    <div className={`grp${far ? " rem" : ""}`}>
      <button
        className="grp-name"
        aria-expanded={open ?? undefined}
        aria-current={current ? "true" : undefined}
        onClick={onClick}
      >
        <span className={`flow-dot ${dot}`} />
        <span className="grow">{name}</span>
        {open === false && waiting > 0 && (
          <span className="badge warn" aria-label={t("flow.badgeWaiting", { n: waiting })}>
            {waiting}
          </span>
        )}
        {open !== null && <Icon name={open ? "chevronDown" : "chevronRight"} size={14} />}
      </button>
      {onAdd && (
        <button
          className="icon-btn sm"
          title={t("remote.newChannel", { name })}
          aria-label={t("remote.newChannel", { name })}
          onClick={onAdd}
        >
          <Icon name="plus" size={14} />
        </button>
      )}
    </div>
  );
}

export function RemoteGroups({
  stations,
  folded,
  pick,
  first,
  onPick,
  onFold,
  onMenu,
  onNew,
}: {
  stations: Station[];
  folded: string[];
  pick: RemotePick | null;
  /** The number of the first channel here for Ctrl+1…9. */
  first: number;
  onPick: (p: RemotePick) => void;
  onFold: (id: string) => void;
  onMenu: (s: Station, ch: RemoteChannel, x: number, y: number) => void;
  onNew: (s: Station) => void;
}) {
  const t = useT();
  const { fail } = useApp();
  const word = useContactWord();
  const [drag, setDrag] = useState<{ computer: string; uid: string } | null>(null);
  const [over, setOver] = useState<{ uid: string; after: boolean } | null>(null);
  let n = first;
  return stations.map((s) => {
    const id = s.computer.id;
    const list = s.channels;
    const open = list ? !folded.includes(id) : null;
    const control = s.level === "control" && s.contact === "online";
    return (
      <div key={id} role="group" aria-label={s.computer.name}>
        <GroupHead
          far
          name={s.computer.name}
          dot={contactDot(s)}
          open={open}
          waiting={(list ?? []).filter((c) => c.waiting).length}
          current={!list && pick?.computer === id}
          onClick={() => (list ? onFold(id) : onPick({ computer: id, uid: null }))}
          onAdd={control ? () => onNew(s) : undefined}
        />
        {!list && <p className="muted small grp-note">{word(s)}</p>}
        {list && open && list.length === 0 && <p className="muted small grp-note">{t("remote.noChannels")}</p>}
        {open &&
          list?.map((c) => {
            const i = n++;
            const st = remoteState(c);
            const on = pick?.computer === id && pick.uid === c.uid;
            const mark = over?.uid === c.uid && drag && drag.uid !== c.uid;
            return (
              <div
                key={c.uid}
                role="button"
                tabIndex={0}
                aria-current={on ? "true" : undefined}
                className={`flow-channel rem${on ? " active" : ""}${drag?.uid === c.uid ? " dragging" : ""}${mark ? (over.after ? " drop-after" : " drop-before") : ""}`}
                title={`${c.name}\n${s.computer.name}\n${t(`flow.state.${st}` as Key)}${i < 9 ? ` · Ctrl+${i + 1}` : ""}`}
                draggable={control}
                onDragStart={(e) => {
                  e.dataTransfer.setData("text/x-channel", c.uid);
                  e.dataTransfer.effectAllowed = "move";
                  setDrag({ computer: id, uid: c.uid });
                }}
                onDragOver={(e) => {
                  // Channels don't move between computers.
                  if (drag?.computer !== id) return;
                  e.preventDefault();
                  const r = e.currentTarget.getBoundingClientRect();
                  const after = e.clientY > r.top + r.height / 2;
                  if (over?.uid !== c.uid || over.after !== after) setOver({ uid: c.uid, after });
                }}
                onDrop={(e) => {
                  e.preventDefault();
                  if (drag?.computer === id && over)
                    remote
                      .call(id, "reorderChannels", { channels: moveChannel(list, drag.uid, over.uid, over.after) })
                      .catch(fail)
                      .finally(() => void refreshChannels(id));
                  setDrag(null);
                  setOver(null);
                }}
                onDragEnd={() => {
                  setDrag(null);
                  setOver(null);
                }}
                onClick={() => onPick({ computer: id, uid: c.uid })}
                onKeyDown={(e) => {
                  if (e.target === e.currentTarget && (e.key === "Enter" || e.key === " ")) {
                    e.preventDefault();
                    onPick({ computer: id, uid: c.uid });
                  }
                }}
                // A middle click closes a channel here; from afar that takes the menu and a question.
                onAuxClick={(e) => {
                  if (isMiddleClick(e)) e.preventDefault();
                }}
                onContextMenu={(e) => {
                  e.preventDefault();
                  onMenu(s, c, e.clientX, e.clientY);
                }}
              >
                <span className={`flow-dot ${st}`} aria-label={t(`flow.state.${st}` as Key)} />
                <span className="flow-channel-text">
                  <span className="flow-channel-name">{c.name}</span>
                  <span className="muted small">{agentWord(c, t)}</span>
                  {c.waiting && <span className="small waits">{t("remote.waitsYou")}</span>}
                </span>
                {i < 9 && <kbd className="flow-key">{i + 1}</kbd>}
                <button
                  className="icon-btn sm flow-more"
                  aria-label={`${t("flow.sess.menu")}: ${c.name}`}
                  onClick={(e) => {
                    e.stopPropagation();
                    const r = e.currentTarget.getBoundingClientRect();
                    onMenu(s, c, r.left, r.bottom + 4);
                  }}
                >
                  <Icon name="more" size={14} />
                </button>
              </div>
            );
          })}
      </div>
    );
  });
}

const NAMES: Record<string, string> = {
  claude: "Claude Code",
  codex: "Codex",
  gemini: "Gemini CLI",
  opencode: "OpenCode",
};
/** The agent's name. The phone's build knows no agents, so an unknown one is shown by its id. */
export function agentWord(c: RemoteChannel, t: ReturnType<typeof useT>): string {
  if (c.agent === null) return t(c.ownCommand ? "flow.agentCustom" : "flow.terminal");
  return c.agent === "local" ? t("flow.agentLocal") : (NAMES[c.agent] ?? c.agent);
}
