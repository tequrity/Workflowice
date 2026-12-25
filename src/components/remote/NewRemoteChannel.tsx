// A new channel on another computer: a folder from its projects, and an agent or a plain terminal. A command of one's
// own can't be given from afar.
import { useEffect, useState } from "react";
import { remote, type RemoteEntry, type RemoteOps } from "../../api/remote";
import { useT } from "../../i18n";
import { baseName } from "../../lib/flow";
import { folderAbove } from "../../lib/remoteFlow";
import { noteFault, refreshChannels, type Station } from "../../lib/remoteStore";
import { useApp } from "../../state/app";
import { Icon } from "../Icon";
import { Field, Modal } from "../ui";
import { remoteAgents } from "./useRemoteActions";

export function NewRemoteChannel({
  station,
  onClose,
  onMade,
}: {
  station: Station;
  onClose: () => void;
  onMade: (uid: string) => void;
}) {
  const t = useT();
  const { fail, settings } = useApp();
  const computer = station.computer.id;
  const [agents, setAgents] = useState<RemoteOps["agents"][1]["agents"]["agents"]>([]);
  const [agent, setAgent] = useState(typeof settings.flowAgent === "string" ? settings.flowAgent : "claude");
  const [folder, setFolder] = useState("");
  const [folders, setFolders] = useState<{ path: string; list: RemoteEntry[] } | null>(null);
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    let live = true;
    remoteAgents(computer)
      .then((a) => live && setAgents(a))
      .catch(fail);
    return () => {
      live = false;
    };
  }, [computer, fail]);
  useEffect(() => {
    let live = true;
    remote
      .call(computer, "files", { path: folder })
      .then((f) => live && setFolders({ path: folder, list: f.entries.filter((e) => e.dir) }))
      .catch((e) => {
        if (!live) return;
        setFolders({ path: folder, list: [] });
        noteFault(computer, e);
        fail(e);
      });
    return () => {
      live = false;
    };
  }, [computer, folder, fail]);
  const known = agents.some((a) => a.id === agent);
  const plain = agent === "";
  const title = name.trim() || baseName(folder);
  const make = () => {
    setBusy(true);
    remote
      .call(computer, "createChannel", { name: title, agent: plain ? null : agent, folder })
      .then(async ({ channel }) => {
        await refreshChannels(computer);
        onMade(channel.uid);
      })
      .catch((e) => {
        setBusy(false);
        noteFault(computer, e);
        fail(e);
      });
  };
  return (
    <Modal
      title={t("remote.newChannel", { name: station.computer.name })}
      onClose={onClose}
      footer={
        <>
          <button className="btn" onClick={onClose}>
            {t("common.cancel")}
          </button>
          <button className="btn primary" disabled={busy || !title || (!plain && !known)} onClick={make}>
            {t("common.save")}
          </button>
        </>
      }
    >
      <div className="stack">
        <Field label={t("flow.dir")}>
          <div className="stack" style={{ gap: 6 }}>
            <code className="inset" style={{ padding: "8px 12px", overflowWrap: "anywhere" }}>
              {folder || t("remote.projectsRoot")}
            </code>
            <ul className="remote-pick" aria-label={t("flow.dir")}>
              {folder && (
                <li>
                  <button type="button" className="menu-item" onClick={() => setFolder(folderAbove(folder))}>
                    <Icon name="up" size={16} />
                    {t("remote.folderUp")}
                  </button>
                </li>
              )}
              {(folders?.path === folder ? folders.list : []).map((f) => (
                <li key={f.path}>
                  <button type="button" className="menu-item" onClick={() => setFolder(f.path)}>
                    <Icon name="folder" size={16} />
                    {f.name}
                  </button>
                </li>
              ))}
            </ul>
          </div>
        </Field>
        <Field label={t("flow.agent")}>
          <select className="input" value={agent} onChange={(e) => setAgent(e.target.value)}>
            {!known && !plain && <option value={agent}>—</option>}
            {agents.map((a) => (
              <option key={a.id} value={a.id}>
                {a.name || t("flow.agentLocal")}
              </option>
            ))}
            <option value="">{t("flow.terminal")}</option>
          </select>
        </Field>
        <Field label={t("flow.name")}>
          <input
            className="input"
            value={name}
            maxLength={80}
            placeholder={baseName(folder)}
            onChange={(e) => setName(e.target.value)}
          />
        </Field>
      </div>
    </Modal>
  );
}
