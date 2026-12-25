// Files, changes and git of another computer's projects. On a phone they are three tabs of one screen; on a PC the
// changes open in the centre and the files stand on the right.
import { useCallback, useEffect, useMemo, useState } from "react";
import type { GitState } from "../../../api";
import { remote, type RemoteChannel, type RemoteEntry } from "../../../api/remote";
import { useT } from "../../../i18n";
import { baseName } from "../../../lib/flow";
import { nameFor } from "../../../lib/flowFiles";
import { gitState, readRemoteDiff, remoteText } from "../../../lib/remoteFiles";
import { folderAbove } from "../../../lib/remoteFlow";
import { noteFault, type Station } from "../../../lib/remoteStore";
import { useApp } from "../../../state/app";
import { ActionMenu, type MenuItem } from "../../ActionMenu";
import { GitChips } from "../../GitBadges";
import { Icon } from "../../Icon";
import { MarkdownFile } from "../../MarkdownFile";
import { NameDialog } from "../../NameDialog";
import { SessionDiff } from "../../SessionDiff";
import { Confirm } from "../../ui";

/** Git of a folder there; the servers are asked at first and by the button. */
export function useRemoteGit(station: Station, folder: string | null) {
  const { fail } = useApp();
  const [got, setGot] = useState<{ key: string; state: GitState } | null>(null);
  const [checking, setChecking] = useState(false);
  const computer = station.computer.id;
  const online = station.contact === "online";
  const key = `${computer}\n${folder ?? ""}`;
  const read = useCallback(
    async (loud: boolean) => {
      if (folder === null) return;
      setChecking(true);
      try {
        setGot({ key, state: gitState(folder, await remote.call(computer, "git", { path: folder, remotes: true })) });
      } catch (e) {
        noteFault(computer, e);
        if (loud) fail(e);
      } finally {
        setChecking(false);
      }
    },
    [computer, folder, key, fail],
  );
  useEffect(() => {
    // eslint-disable-next-line react-hooks/set-state-in-effect -- "checking" is what the request shows while it runs
    if (online) void read(false);
  }, [read, online]);
  return { state: got?.key === key ? got.state : undefined, checking, recheck: () => void read(true) };
}

export function RemoteChanges({
  station,
  channel,
  onClose,
}: {
  station: Station;
  channel: RemoteChannel;
  onClose?: () => void;
}) {
  const computer = station.computer.id;
  const read = useCallback(() => readRemoteDiff(computer, channel.uid), [computer, channel.uid]);
  return <SessionDiff key={channel.uid} read={read} onClose={onClose} />;
}

/** A text file from there: a note can be edited, the rest is only shown. */
export function RemoteFile({ station, path, onClose }: { station: Station; path: string; onClose: () => void }) {
  const t = useT();
  const writable = station.level === "control";
  const computer = station.computer.id;
  const source = useMemo(() => remoteText(computer, path, writable), [computer, path, writable]);
  return <MarkdownFile key={path} path={path} source={source} back={t("common.back")} onClose={onClose} />;
}

/** One folder at a time, with a way up: works the same on a narrow and a wide screen. */
export function RemoteFolder({
  station,
  start,
  channel,
  onOpen,
}: {
  station: Station;
  /** Where to begin: the channel's folder, relative to the projects. */
  start: string;
  /** Files from this device go to its agent. */
  channel: RemoteChannel | null;
  onOpen: (path: string) => void;
}) {
  const t = useT();
  const { fail, toast } = useApp();
  const computer = station.computer.id;
  const control = station.level === "control";
  const [path, setPath] = useState(start);
  const [got, setGot] = useState<{ path: string; list: RemoteEntry[]; cut: boolean } | null>(null);
  const [menu, setMenu] = useState<{ e: RemoteEntry | null; x: number; y: number } | null>(null);
  const [ask, setAsk] = useState<{ title: string; value: string; run: (v: string) => Promise<unknown> } | null>(null);
  const [trash, setTrash] = useState<RemoteEntry | null>(null);
  const [sending, setSending] = useState(false);
  const say = useCallback(
    (e: unknown) => {
      noteFault(computer, e);
      fail(e);
    },
    [computer, fail],
  );
  const load = useCallback(
    () =>
      remote
        .call(computer, "files", { path })
        .then((f) => setGot({ path, list: f.entries, cut: f.cut }))
        .catch((e) => {
          setGot({ path, list: [], cut: false });
          say(e);
        }),
    [computer, path, say],
  );
  useEffect(() => {
    void load();
  }, [load]);
  const list = got?.path === path ? got.list : null;

  const items = (e: RemoteEntry | null): MenuItem[] =>
    e
      ? [
          {
            label: t("flow.rename"),
            icon: "edit",
            run: () =>
              setAsk({
                title: t("flow.rename"),
                value: e.name,
                run: (name) => remote.call(computer, "renameFile", { path: e.path, name }),
              }),
          },
          { label: t("flow.trash"), icon: "trash", danger: true, run: () => setTrash(e) },
        ]
      : [
          {
            label: t("flow.newFolder"),
            icon: "folder",
            run: () =>
              setAsk({
                title: t("flow.newFolder"),
                value: "",
                run: (name) => remote.call(computer, "makeFolder", { path, name }),
              }),
          },
          {
            label: t("flow.newMd"),
            icon: "file",
            run: () =>
              setAsk({
                title: t("flow.newMd"),
                value: "",
                run: (name) => remote.call(computer, "newNote", { path, name }).then(({ entry }) => onOpen(entry.path)),
              }),
          },
        ];
  const open = (ev: React.MouseEvent<HTMLElement>, e: RemoteEntry | null) => {
    const r = ev.currentTarget.getBoundingClientRect();
    setMenu({ e, x: r.right - 200, y: r.bottom + 4 });
  };
  const give = async (files: File[]) => {
    if (!channel || !files.length) return;
    setSending(true);
    try {
      const names: string[] = [];
      for (const f of files.slice(0, 20))
        names.push(await remote.upload(computer, channel.uid, nameFor(f), new Uint8Array(await f.arrayBuffer())));
      await remote.call(computer, "pasteFiles", { channel: channel.uid, files: names });
      toast(t("remote.filesGiven", { channel: channel.name }));
    } catch (e) {
      say(e);
    } finally {
      setSending(false);
    }
  };

  return (
    <div className="remote-folder stack">
      <div className="row">
        {path ? (
          <button
            className="icon-btn"
            data-back={path !== start && path.startsWith(start) ? "" : undefined}
            aria-label={t("remote.folderUp")}
            onClick={() => setPath(folderAbove)}
          >
            <Icon name="up" size={18} />
          </button>
        ) : null}
        <bdi className="grow mono-path small" dir="ltr">
          {path || t("remote.projectsRoot")}
        </bdi>
        <button className="icon-btn" aria-label={t("flow.refresh")} onClick={() => void load()}>
          <Icon name="restore" size={16} />
        </button>
        {control && (
          <button className="icon-btn" aria-label={t("flow.more")} onClick={(e) => open(e, null)}>
            <Icon name="plus" size={18} />
          </button>
        )}
      </div>
      {control && channel?.running && channel.agent !== "local" && (
        <label className={`btn remote-give${sending ? " busy" : ""}`}>
          <Icon name="up" size={16} />
          {sending ? t("remote.uploading", { n: "…" }) : t("remote.giveFile")}
          <input
            type="file"
            multiple
            className="sr-only"
            disabled={sending}
            onChange={(e) => {
              const files = [...(e.target.files ?? [])];
              e.target.value = "";
              void give(files);
            }}
          />
        </label>
      )}
      {list === null ? (
        <p className="muted">{t("common.loading")}</p>
      ) : list.length === 0 ? (
        <p className="muted small">{t("flow.empty")}</p>
      ) : (
        <ul className="remote-list">
          {list.map((e) => (
            <li key={e.path} className="row">
              <button className="mi grow" onClick={() => (e.dir ? setPath(e.path) : onOpen(e.path))}>
                <Icon name={e.dir ? "folder" : "file"} size={18} />
                <bdi className="t mono-path" dir="ltr">
                  {e.name}
                </bdi>
                {e.dir && <Icon name="chevronRight" size={16} />}
              </button>
              {control && (
                <button className="icon-btn" aria-label={`${t("flow.more")}: ${e.name}`} onClick={(ev) => open(ev, e)}>
                  <Icon name="more" size={16} />
                </button>
              )}
            </li>
          ))}
        </ul>
      )}
      {got?.cut && <p className="muted small">{t("remote.manyFiles")}</p>}
      {menu && <ActionMenu menu={menu} onClose={() => setMenu(null)} items={items(menu.e)} />}
      {ask && (
        <NameDialog
          title={ask.title}
          initial={ask.value}
          onClose={() => setAsk(null)}
          onSave={(v) => {
            setAsk(null);
            ask
              .run(v.trim())
              .then(() => load())
              .catch(say);
          }}
        />
      )}
      {trash && (
        <Confirm
          danger
          text={t("remote.trashConfirm", { name: trash.name, computer: station.computer.name })}
          yesLabel={t("flow.trash")}
          onNo={() => setTrash(null)}
          onYes={() => {
            const e = trash;
            setTrash(null);
            remote
              .call(computer, "trashFile", { path: e.path })
              .then(() => load())
              .catch(say);
          }}
        />
      )}
    </div>
  );
}

function GitTab({ station, folder }: { station: Station; folder: string | null }) {
  const t = useT();
  const git = useRemoteGit(station, folder);
  const l = git.state?.local;
  if (folder === null) return <p className="muted">{t("remote.outside")}</p>;
  if (git.state && !l) return <p className="muted">{t("diff.noGit")}</p>;
  const lines = !l
    ? []
    : [
        t("git.branch", { branch: l.branch ?? "?" }),
        l.changed + l.untracked ? t("git.dirty", { changed: l.changed, untracked: l.untracked }) : t("git.clean"),
        ...(git.state?.remotes ?? []).map((r) =>
          r.state === "unreachable"
            ? t("remote.gitUnknown", { name: r.name })
            : `${r.name}: ${
                r.missingBranch
                  ? t("git.newBranch")
                  : r.ahead
                    ? t("git.ahead", { n: r.ahead })
                    : r.newerUnknown || r.behind
                      ? t("git.behind")
                      : t("git.synced")
              }`,
        ),
      ];
  return (
    <div className="stack">
      <GitChips state={git.state} checking={git.checking} full />
      {!git.state && git.checking && <p className="muted">{t("git.checking")}</p>}
      <ul className="remote-git">
        {lines.map((x) => (
          <li key={x}>{x}</li>
        ))}
      </ul>
      <button className="btn" disabled={git.checking} onClick={git.recheck}>
        <Icon name="sync" size={16} />
        {t("git.recheck")}
      </button>
    </div>
  );
}

/** The phone's screen: changes, files, git. */
export function RemoteFiles({ station, channel }: { station: Station; channel: RemoteChannel }) {
  const t = useT();
  const [tab, setTab] = useState<"changes" | "files" | "git">("changes");
  const [file, setFile] = useState<string | null>(null);
  if (file !== null)
    return (
      <div className="remote-stage pad">
        <button className="btn sm" data-back onClick={() => setFile(null)}>
          <Icon name="chevronLeft" size={16} />
          {baseName(folderAbove(file)) || t("remote.projectsRoot")}
        </button>
        <RemoteFile station={station} path={file} onClose={() => setFile(null)} />
      </div>
    );
  const names = { changes: t("diff.button"), files: t("remote.files"), git: "Git" };
  return (
    <div className="remote-stage">
      <div className="seg seg3" role="group" aria-label={t("remote.filesView")}>
        {(["changes", "files", "git"] as const).map((k) => (
          <button key={k} aria-pressed={tab === k} onClick={() => setTab(k)}>
            {names[k]}
          </button>
        ))}
      </div>
      <div className="remote-scroll">
        {tab === "changes" ? (
          channel.folder === null ? (
            <p className="muted">{t("remote.outside")}</p>
          ) : (
            <RemoteChanges station={station} channel={channel} />
          )
        ) : tab === "files" ? (
          <RemoteFolder
            key={channel.uid}
            station={station}
            start={channel.folder ?? ""}
            channel={channel}
            onOpen={setFile}
          />
        ) : (
          <GitTab station={station} folder={channel.folder} />
        )}
      </div>
    </div>
  );
}
