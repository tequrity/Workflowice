// Flow: agent channels on the left, the channel's terminal in the center (or a .md file from the projects folder),
// the projects folder on the right with Start / Stop next to each project.
import { isTauri } from "@tauri-apps/api/core";
import { useSaved } from "../lib/useSaved";
import { listen } from "@tauri-apps/api/event";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import {
  api,
  errorCode,
  errorMessage,
  type FlowAgent,
  type FlowChannel,
  type FlowEntry,
  type FlowStatus,
  type StartFrom,
} from "../api";
import { ActionMenu, type MenuItem } from "../components/ActionMenu";
import { FlowChat } from "../components/FlowChat";
import { FlowMetrics } from "../components/FlowMetrics";
import { LongSessionHint, useSessionMenu } from "../components/FlowSessions";
import {
  FlowTerminal,
  focusTerminal,
  guessSize,
  onFileError,
  pasteToTerminal,
  pruneTerminals,
} from "../components/FlowTerminal";
import { GitDot, GitLine } from "../components/GitBadges";
import { Icon } from "../components/Icon";
import { MarkdownFile } from "../components/MarkdownFile";
import { SessionDiff } from "../components/SessionDiff";
import { ChannelCosts } from "../components/ChannelCosts";
import { ChannelText } from "../components/ChannelText";
import { ConversationSearch } from "../components/ConversationSearch";
import { ConversationView } from "../components/ConversationView";
import { LocalAgentView } from "../components/LocalAgentView";
import { Confirm, Field, Modal } from "../components/ui";
import { NameDialog } from "../components/NameDialog";
import { useT, type Key } from "../i18n";
import { TopBar } from "../layout/Shell";
import {
  AUTOSTART_KEY,
  SETTINGS_TAB_KEY,
  snippetsFrom,
  baseName,
  channelDraft,
  exitNote,
  channelHotkey,
  isSearchKey,
  channelsOf,
  channelState,
  isMarkdown,
  isProject,
  isTerminal,
  isMiddleClick,
  isEmptyListSpot,
  reorder,
  agentThemeStale,
} from "../lib/flow";
import { refreshGit, useGit } from "../lib/gitStore";
import { setPin, setViewOf, viewOf, type ChannelView } from "../lib/flowChat";
import { isAgentCli } from "../lib/flowSessions";
import { isAndroid } from "../lib/platform";
import { foldedOf, setWatched, toggleFold, type RemotePick } from "../lib/remotePick";
import { refreshComputers, useStations, type Station } from "../lib/remoteStore";
import { recall, remember } from "../lib/snapshot";
import { useHeldChannel } from "../lib/useHeld";
import type { RemoteChannel } from "../api/remote";
import { AddComputer } from "../components/remote/pair/AddComputer";
import { NewRemoteChannel } from "../components/remote/NewRemoteChannel";
import { PhoneFlow } from "../components/remote/PhoneFlow";
import { GroupHead, RemoteGroups } from "../components/remote/RemoteGroups";
import { RemotePane } from "../components/remote/RemotePane";
import { useRemoteActions } from "../components/remote/useRemoteActions";
import { useApp } from "../state/app";

/** Slot for the projects folder in the window's right column (see Shell). */
export const FLOW_RIGHT_ID = "flow-right";

/** `revision`: of the channel being edited (see `FlowChannel`). */
type Draft = { id: number | null; revision?: number; name: string; dir: string; agent: string; command: string };

/** The agent's name; the core sends the own agent and "custom command" without one, the UI names them. */
function agentName(agents: FlowAgent[], id: string, custom: string, t: ReturnType<typeof useT>): string {
  if (id === "local") return t("flow.agentLocal");
  return id === "custom" ? custom : (agents.find((a) => a.id === id)?.name ?? id);
}

/** Caption under the channel name: the agent, "Custom command" or "Terminal". */
function channelKind(agents: FlowAgent[], c: FlowChannel, t: ReturnType<typeof useT>): string {
  return isTerminal(c) ? t("flow.terminal") : agentName(agents, c.agent, t("flow.agentCustom"), t);
}

function ChannelDialog({
  draft,
  agents,
  onClose,
  onSaved,
  onDelete,
}: {
  draft: Draft;
  agents: FlowAgent[];
  onClose: () => void;
  onSaved: (c: FlowChannel) => void;
  onDelete?: () => void;
}) {
  const t = useT();
  const { fail } = useApp();
  const [d, setD] = useState(draft);
  // Which agents aren't installed: a mark in the list and an explanation below it, rather than "[exited]" after launch.
  const [missing, setMissing] = useState<Set<string>>(new Set());
  // Own agent: the project its conversations belong to (found from the folder, or set by hand), so that the same
  // project's channel on another computer shares them.
  const [project, setProject] = useState<{ value: string; auto: string; saved: string } | null>(null);
  useEffect(() => {
    if (draft.id === null || draft.agent !== "local") return;
    let live = true;
    api
      .localConversations(draft.id)
      .then((r) => {
        const value = r.manual ? r.project : "";
        if (live) setProject({ value, auto: r.auto, saved: value });
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [draft.id, draft.agent]);
  useEffect(() => {
    let live = true;
    api
      .flowAgentsStatus()
      .then((list) => {
        if (live) setMissing(new Set(list.filter((a) => !a.path).map((a) => a.id)));
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, []);
  const label = (id: string) => {
    const n = agentName(agents, id, t("flow.agentCustom"), t);
    return missing.has(id) ? `${n} — ${t("flow.notInstalled")}` : n;
  };
  const pick = async () => {
    const dir = await openDialog({ directory: true, multiple: false, defaultPath: d.dir || undefined });
    if (typeof dir === "string") setD((x) => ({ ...x, dir, name: x.name || baseName(dir) }));
  };
  const save = (e?: React.FormEvent) => {
    e?.preventDefault();
    const command = d.agent === "custom" ? d.command : "";
    (d.id === null
      ? api.flowCreateChannel(d.name, d.dir, d.agent, command)
      : api.flowEditChannel(d.id, d.revision ?? 0, d.name, d.dir, d.agent, command)
    )
      .then(async (c) => {
        if (project && d.agent === "local" && project.value.trim() !== project.saved)
          await api.localProjectSet(c.id, project.value);
        onSaved({ ...c, running: false, unread: false, exit: null });
      })
      .catch(fail);
  };
  return (
    <Modal
      title={d.id === null ? t("flow.newChannel") : t("flow.editChannel")}
      onClose={onClose}
      footer={
        <>
          {onDelete && (
            <button className="btn danger" style={{ marginInlineEnd: "auto" }} onClick={onDelete}>
              {t("flow.deleteChannel")}
            </button>
          )}
          <button className="btn" onClick={onClose}>
            {t("common.cancel")}
          </button>
          <button className="btn primary" disabled={!d.name.trim() || !d.dir} onClick={() => save()}>
            {t("common.save")}
          </button>
        </>
      }
    >
      <form className="stack" onSubmit={save}>
        <Field label={t("flow.name")}>
          <input
            className="input"
            value={d.name}
            maxLength={80}
            onChange={(e) => setD({ ...d, name: e.target.value })}
          />
        </Field>
        <Field label={t("flow.dir")}>
          <div className="row">
            <code className="inset grow" style={{ padding: "8px 12px", overflowWrap: "anywhere" }}>
              {d.dir || "—"}
            </code>
            <button type="button" className="btn" onClick={pick}>
              <Icon name="folder" size={16} />
              {t("flow.pickDir")}
            </button>
          </div>
          {/* "Save" is disabled without a folder: say why. */}
          {!d.dir && (
            <p className="muted small" style={{ margin: "4px 0 0" }}>
              {t("flow.dirNeeded")}
            </p>
          )}
        </Field>
        <Field
          label={t("flow.agent")}
          hint={
            missing.has(d.agent)
              ? undefined
              : d.agent === "custom"
                ? undefined
                : d.agent === "local"
                  ? t("flow.agentLocalHint")
                  : t("flow.agentHint")
          }
        >
          <select className="input" value={d.agent} onChange={(e) => setD({ ...d, agent: e.target.value })}>
            {agents.map((a) => (
              <option key={a.id} value={a.id}>
                {label(a.id)}
              </option>
            ))}
          </select>
          {missing.has(d.agent) && (
            <p className="small" role="status" style={{ margin: "4px 0 0", color: "var(--danger)" }}>
              {t("flow.agentMissing", { agent: agentName(agents, d.agent, t("flow.agentCustom"), t) })}{" "}
              {t("flow.openAgents")}.
            </p>
          )}
        </Field>
        {d.agent === "local" && project && (
          <Field label={t("local.project")} hint={t("local.projectHint")}>
            <input
              className="input mono"
              value={project.value}
              placeholder={project.auto}
              onChange={(e) => setProject({ ...project, value: e.target.value })}
            />
          </Field>
        )}
        {d.agent === "custom" && (
          <Field label={t("flow.command")} hint={t("flow.commandHint")}>
            <input
              className="input mono"
              value={d.command}
              placeholder="npm run dev"
              onChange={(e) => setD({ ...d, command: e.target.value })}
            />
          </Field>
        )}
      </form>
    </Modal>
  );
}

// ── Projects folder ──────────────────────────────────────────────────────────

type Tree = { root: string | null; kids: Map<string, FlowEntry[]>; error: string | null };

function Projects({
  channels,
  openPath,
  onStart,
  onStop,
  onOpen,
}: {
  channels: FlowChannel[];
  openPath: string | null;
  onStart: (dir: string) => void;
  onStop: (dir: string) => void;
  onOpen: (path: string) => void;
}) {
  const t = useT();
  const { settings, setSetting, fail } = useApp();
  const root = typeof settings.flowRoot === "string" && settings.flowRoot ? settings.flowRoot : null;
  const [tree, setTree] = useState<Tree>({ root: null, kids: new Map(), error: null });
  const [expanded, setExpanded] = useState<Set<string>>(new Set());
  const [menu, setMenu] = useState<{ entry: FlowEntry; x: number; y: number } | null>(null);
  const [ask, setAsk] = useState<{ title: string; value: string; run: (v: string) => Promise<unknown> } | null>(null);
  const [trash, setTrash] = useState<FlowEntry | null>(null);
  const expandedRef = useRef(expanded);
  useEffect(() => {
    expandedRef.current = expanded;
  }, [expanded]);

  /** Re-read the root and expanded folders (a vanished folder just collapses); `also` - a folder that was just expanded. */
  const reload = useCallback(
    async (also?: string) => {
      if (!root) return;
      try {
        const top = await api.flowLs();
        const kids = new Map<string, FlowEntry[]>([[top.root, top.entries]]);
        const gone: string[] = [];
        const dirs = new Set(expandedRef.current);
        if (also && also !== top.root) dirs.add(also);
        for (const dir of dirs) {
          try {
            kids.set(dir, (await api.flowLs(dir)).entries);
          } catch {
            gone.push(dir);
          }
        }
        if (gone.length) setExpanded((s) => new Set([...s].filter((x) => !gone.includes(x))));
        setTree({ root: top.root, kids, error: null });
      } catch (e) {
        setTree({
          root,
          kids: new Map(),
          error:
            errorCode(e) === "not_found"
              ? t("flow.rootMissing", { path: root })
              : String((e as { message?: string }).message ?? e),
        });
      }
    },
    [root, t],
  );

  useEffect(() => {
    // eslint-disable-next-line react-hooks/set-state-in-effect -- state changes only after the core responds (after await)
    void reload();
  }, [reload]);
  // No tree watching: refresh when the user returns to the window.
  useEffect(() => {
    const f = () => void reload();
    window.addEventListener("focus", f);
    return () => window.removeEventListener("focus", f);
  }, [reload]);

  const toggle = async (dir: string) => {
    if (expanded.has(dir))
      return setExpanded((s) => {
        const n = new Set(s);
        n.delete(dir);
        return n;
      });
    try {
      const l = await api.flowLs(dir);
      setTree((tr) => ({ ...tr, kids: new Map(tr.kids).set(dir, l.entries) }));
      setExpanded((s) => new Set(s).add(dir));
    } catch (e) {
      fail(e);
    }
  };

  const pickRoot = async () => {
    const dir = await openDialog({ directory: true, multiple: false, defaultPath: root ?? undefined });
    if (typeof dir === "string") {
      setExpanded(new Set());
      await setSetting("flowRoot", dir).catch(fail);
    }
  };

  const after = (dir: string) => async () => {
    if (dir !== tree.root) setExpanded((s) => new Set(s).add(dir));
    await reload(dir);
  };

  const menuItems = (e: FlowEntry): MenuItem[] => {
    const parent = e.dir ? e.path : null;
    const items: MenuItem[] = [];
    if (parent) {
      items.push(
        {
          label: t("flow.newFolder"),
          icon: "folder",
          run: () =>
            setAsk({ title: t("flow.newFolder"), value: "", run: (v) => api.flowMkdir(parent, v).then(after(parent)) }),
        },
        {
          label: t("flow.newMd"),
          icon: "file",
          run: () =>
            setAsk({
              title: t("flow.newMd"),
              value: "",
              run: (v) =>
                api.flowNewMd(parent, v).then(async (x) => {
                  await after(parent)();
                  onOpen(x.path);
                }),
            }),
        },
        "sep",
      );
    }
    items.push(
      {
        label: t("flow.rename"),
        icon: "edit",
        run: () =>
          setAsk({
            title: t("flow.rename"),
            value: e.name,
            run: (v) => api.flowRename(e.path, v).then(() => reload()),
          }),
      },
      { label: t("flow.trash"), icon: "trash", danger: true, run: () => setTrash(e) },
    );
    return items;
  };

  const row = (e: FlowEntry, depth: number): React.ReactNode => {
    const open = expanded.has(e.path);
    const project = e.dir && tree.root !== null && isProject(e.path, tree.root);
    const mine = project ? channelsOf(channels, e.path) : [];
    const running = mine.some((c) => c.running);
    const md = !e.dir && isMarkdown(e.name);
    const kids = tree.kids.get(e.path) ?? [];
    return (
      <li key={e.path} role="treeitem" aria-expanded={e.dir ? open : undefined}>
        <div
          className={`note-row flow-row${openPath === e.path ? " active" : ""}${!e.dir && !md ? " plain" : ""}`}
          style={{ paddingInlineStart: 4 + depth * 14 }}
          onClick={() => (e.dir ? void toggle(e.path) : md ? onOpen(e.path) : undefined)}
          onContextMenu={(ev) => {
            ev.preventDefault();
            setMenu({ entry: e, x: ev.clientX, y: ev.clientY });
          }}
        >
          <span className="note-twisty" aria-hidden style={{ visibility: e.dir ? "visible" : "hidden" }}>
            <Icon name={open ? "chevronDown" : "chevronRight"} size={14} />
          </span>
          <Icon name={e.dir ? "folder" : "file"} size={16} className="note-icon" />
          <span className="note-title" title={e.path}>
            {e.name}
          </span>
          {project && <GitDot dir={e.path} />}
          {project && running && <span className="flow-dot running" aria-hidden />}
          {project &&
            (running ? (
              <button
                className="icon-btn sm"
                title={t("flow.stop")}
                aria-label={`${t("flow.stop")}: ${e.name}`}
                onClick={(ev) => {
                  ev.stopPropagation();
                  onStop(e.path);
                }}
              >
                <Icon name="stop" size={15} />
              </button>
            ) : (
              <button
                className="icon-btn sm"
                title={t("flow.start")}
                aria-label={`${t("flow.start")}: ${e.name}`}
                onClick={(ev) => {
                  ev.stopPropagation();
                  onStart(e.path);
                }}
              >
                <Icon name="play" size={15} />
              </button>
            ))}
          <button
            className="icon-btn sm note-more"
            title={t("flow.more")}
            aria-label={t("flow.more")}
            onClick={(ev) => {
              ev.stopPropagation();
              const r = ev.currentTarget.getBoundingClientRect();
              setMenu({ entry: e, x: r.left, y: r.bottom + 4 });
            }}
          >
            <Icon name="more" size={16} />
          </button>
        </div>
        {e.dir &&
          open &&
          (kids.length ? (
            <ul role="group">{kids.map((k) => row(k, depth + 1))}</ul>
          ) : (
            <p className="muted small" style={{ margin: "2px 0 4px", paddingInlineStart: 4 + (depth + 1) * 14 + 24 }}>
              {t("flow.empty")}
            </p>
          ))}
      </li>
    );
  };

  const top = tree.root ? (tree.kids.get(tree.root) ?? []) : [];
  useGit(top.filter((e) => e.dir).map((e) => e.path));
  return (
    <section className="content-card flow-projects stack" aria-label={t("flow.projects")}>
      <div className="row">
        <h2 className="grow" style={{ margin: 0 }}>
          {t("flow.projects")}
        </h2>
        {root && (
          <>
            <button
              className="icon-btn sm"
              title={t("flow.newFolder")}
              aria-label={t("flow.newFolder")}
              onClick={() =>
                tree.root &&
                setAsk({
                  title: t("flow.newFolder"),
                  value: "",
                  run: (v) => api.flowMkdir(tree.root!, v).then(() => reload()),
                })
              }
            >
              <Icon name="plus" size={16} />
            </button>
            <button
              className="icon-btn sm"
              title={t("flow.refresh")}
              aria-label={t("flow.refresh")}
              onClick={() => void reload()}
            >
              <Icon name="restore" size={16} />
            </button>
            <button
              className="icon-btn sm"
              title={t("flow.changeRoot")}
              aria-label={t("flow.changeRoot")}
              onClick={pickRoot}
            >
              <Icon name="folder" size={16} />
            </button>
          </>
        )}
      </div>
      {!root && (
        <>
          <p className="muted small" style={{ margin: 0 }}>
            {t("flow.noRoot")}
          </p>
          <button className="btn primary" onClick={pickRoot}>
            <Icon name="folder" size={16} />
            {t("flow.pickRoot")}
          </button>
        </>
      )}
      {root && tree.error && (
        <p className="muted small" role="alert" style={{ margin: 0 }}>
          {tree.error}
        </p>
      )}
      {root && !tree.error && (
        <>
          <p className="muted small flow-root" title={root} style={{ margin: 0 }}>
            <bdi dir="ltr">{root}</bdi>
          </p>
          <ul className="note-tree" role="tree" aria-label={t("flow.projects")}>
            {top.map((e) => row(e, 0))}
          </ul>
        </>
      )}
      {menu && <ActionMenu menu={menu} onClose={() => setMenu(null)} items={menuItems(menu.entry)} />}
      {ask && (
        <NameDialog
          title={ask.title}
          initial={ask.value}
          onClose={() => setAsk(null)}
          onSave={(v) =>
            ask
              .run(v)
              .then(() => setAsk(null))
              .catch(fail)
          }
        />
      )}
      {trash && (
        <Confirm
          danger
          text={t("flow.trashConfirm", { name: trash.name })}
          yesLabel={t("flow.trash")}
          onNo={() => setTrash(null)}
          onYes={() => {
            const e = trash;
            setTrash(null);
            api
              .flowTrash(e.path)
              .then(() => reload())
              .catch(fail);
          }}
        />
      )}
    </section>
  );
}

const searchHere = (q: string) => api.flowSearch(q).then((hits) => hits.map(({ file, ...h }) => ({ ...h, key: file })));

/** The name of this computer's own group among the folded ones. */
const HERE = "here";

// ── Page ─────────────────────────────────────────────────────────────────────

/** On a phone Flow shows the agents of the person's computers; on a computer its own and those of the others. */
export default function Flow() {
  return isAndroid() ? <PhoneFlow /> : <DesktopFlow />;
}

function DesktopFlow() {
  const t = useT();
  const { settings, setSetting, fail, helpOpen, setPage, dark } = useApp();
  const [channels, setChannels] = useState<FlowChannel[]>([]);
  const channelsRef = useRef(channels);
  // The list hasn't arrived yet: an empty state on the first render doesn't mean "no channels". Treating it so would
  // drop all cached terminals on every visit to Flow and recreate xterm with its WebGL context.
  const loaded = useRef(false);
  useEffect(() => {
    channelsRef.current = channels;
    if (loaded.current) pruneTerminals(channels.map((c) => c.id));
  }, [channels]);
  useGit(channels.filter((c) => !isTerminal(c)).map((c) => c.dir));
  const [agents, setAgents] = useState<FlowAgent[]>([]);
  // The last opened channel: settings arrive after sign-in, but Flow may be open right away.
  const [current, setCurrent, picked] = useSaved(typeof settings.flowOpen === "number" ? settings.flowOpen : null);
  const [sessions, setSessions] = useState<Record<number, number>>({});
  const [mdPath, setMdPath] = useState<string | null>(null);
  // Search in conversations (Ctrl+Shift+F) and the conversation opened from it.
  const [searching, setSearching] = useState(false);
  const [conv, setConv] = useState<{ file: string; turn: number; query: string } | null>(null);
  // Center panel instead of the terminal: session changes or the channel's costs.
  const [panel, setPanel] = useState<{ id: number; kind: "diff" | "costs" } | null>(null);
  const [edit, setEdit] = useState<Draft | null>(null);
  const [del, setDel] = useState<FlowChannel | null>(null);
  const [snipMenu, setSnipMenu] = useState<{ x: number; y: number } | null>(null);
  const [splitMenu, setSplitMenu] = useState<{ x: number; y: number } | null>(null);
  const [textOf, setTextOf] = useState<number | null>(null);
  const [chanMenu, setChanMenu] = useState<{ ch: FlowChannel; x: number; y: number } | null>(null);
  const [renaming, setRenaming] = useState<FlowChannel | null>(null);
  const [slot, setSlot] = useState<HTMLElement | null>(() => document.getElementById(FLOW_RIGHT_ID));
  // Channel drag and drop: which one is dragged and where it lands (before or after the row under the mouse).
  const [drag, setDrag] = useState<number | null>(null);
  const [over, setOver] = useState<{ id: number; after: boolean } | null>(null);
  const center = useRef<HTMLDivElement>(null);
  // A channel of another computer, open instead of one here; kept while the person looks at other pages.
  const stations = useStations(true);
  const [far, setFarState] = useState<RemotePick | null>(() => recall<RemotePick>("remote.open") ?? null);
  const setFar = useCallback((p: RemotePick | null) => {
    remember("remote.open", p);
    setFarState(p);
  }, []);
  const [folded, setFolded] = useState(foldedOf);
  const [adding, setAdding] = useState(false);
  const [making, setMaking] = useState<Station | null>(null);
  const [farMenu, setFarMenu] = useState<{ ch: RemoteChannel; x: number; y: number } | null>(null);
  const [farMenuOf, setFarMenuOf] = useState<string | null>(null);
  const farAt = stations?.find((s) => s.computer.id === far?.computer) ?? null;
  const farChannel = useHeldChannel(far?.computer ?? "", farAt?.channels ?? null, far?.uid);
  // The menu of the list may be of another computer than the one on the screen: each has its own actions.
  const farActions = useRemoteActions(farAt, (uid) => farAt && setFar({ computer: farAt.computer.id, uid }));
  const menuAt = stations?.find((s) => s.computer.id === farMenuOf) ?? null;
  const menuActions = useRemoteActions(menuAt, (uid) => menuAt && setFar({ computer: menuAt.computer.id, uid }));
  const farUid = farChannel?.uid ?? null;
  const farId = farAt?.computer.id ?? null;
  useEffect(() => {
    setWatched(farId && farUid ? { computer: farId, uid: farUid } : null);
    return () => setWatched(null);
  }, [farId, farUid]);

  // Why a channel failed to start (agent not installed, etc.) - shown in the channel itself, not only as a notification.
  const [startErr, setStartErr] = useState<Record<number, string>>({});
  // Channels stopped via the button: show "Stopped" under the terminal, not "Process exited (code 0)".
  const [stoppedIds, setStoppedIds] = useState<Set<number>>(new Set());
  const reload = useCallback(
    () =>
      api
        .flowChannels()
        .then((list) => {
          loaded.current = true;
          setChannels(list);
        })
        .catch(fail),
    [fail],
  );
  useEffect(() => {
    void reload();
    api.flowAgents().then(setAgents).catch(fail);
  }, [reload, fail]);
  useEffect(() => {
    if (slot) return;
    const r = requestAnimationFrame(() => setSlot(document.getElementById(FLOW_RIGHT_ID)));
    return () => cancelAnimationFrame(r);
  }, [slot]);
  useEffect(() => {
    if (!isTauri()) return;
    // "start" can also come without the button (relaunch without continuing the conversation); the terminal then
    // reattaches.
    const off = listen<FlowStatus>("flow-status", (e) => {
      // The agent finished and may have committed or pushed.
      if (e.payload.kind === "exit") {
        const c = channelsRef.current.find((x) => x.id === e.payload.id);
        if (c) void refreshGit([c.dir], true, true);
      }
      if (e.payload.kind === "start") setSessions((s) => ({ ...s, [e.payload.id]: (s[e.payload.id] ?? 0) + 1 }));
      void reload();
    });
    // The list may be changed elsewhere, not only on this page.
    const offList = listen("channels-changed", () => void reload());
    return () => {
      void off.then((f) => f());
      void offList.then((f) => f());
    };
  }, [reload]);

  // The selected channel no longer exists (deleted): pick the first in the list.
  const ch = channels.find((c) => c.id === current) ?? channels[0] ?? null;

  const select = useCallback(
    (id: number) => {
      setFar(null);
      picked();
      setCurrent(id);
      setMdPath(null);
      setConv(null);
      // A viewed channel is no longer "new output" or "waiting": clear the mark right away, without waiting for the next event.
      setChannels((list) => list.map((c) => (c.id === id ? { ...c, unread: false, waiting: false } : c)));
      setSetting("flowOpen", id).catch(() => {});
    },
    [setSetting, picked, setCurrent, setFar],
  );

  const start = useCallback(
    async (id: number, from?: StartFrom) => {
      const { cols, rows } = guessSize(center.current);
      setStoppedIds((s) => {
        if (!s.has(id)) return s;
        const n = new Set(s);
        n.delete(id);
        return n;
      });
      try {
        await api.flowStart(id, cols, rows, from);
        setStartErr((m) => {
          if (!(id in m)) return m;
          const n = { ...m };
          delete n[id];
          return n;
        });
        // The terminal reattaches on the core's "start" event, so don't count it a second time here (a redundant
        // reattach).
        await reload();
      } catch (e) {
        setStartErr((m) => ({ ...m, [id]: errorMessage(e) }));
      }
    },
    [reload],
  );

  // A channel to start right away (agent installation from settings).
  useEffect(() => {
    const id = Number(sessionStorage.getItem(AUTOSTART_KEY));
    if (!id || !channels.some((c) => c.id === id)) return;
    sessionStorage.removeItem(AUTOSTART_KEY);
    const r = requestAnimationFrame(() => {
      select(id);
      void start(id);
    });
    return () => cancelAnimationFrame(r);
  }, [channels, select, start]);

  const stop = useCallback(
    (id: number) => {
      setStoppedIds((s) => new Set(s).add(id));
      return api
        .flowStop(id)
        .then(() => setTimeout(() => void reload(), 300))
        .catch(fail);
    },
    [fail, reload],
  );

  // Restart a channel (e.g. for the agent's theme): stop it, wait until the core closes the old agent session
  // (otherwise the new launch would attach to a dead session), then start again, continuing the conversation.
  const [restarting, setRestarting] = useState<number | null>(null);
  const restart = useCallback(
    async (id: number, from?: StartFrom) => {
      setRestarting(id);
      try {
        await api.flowStop(id, true);
        for (let i = 0; i < 30; i++) {
          await new Promise((r) => setTimeout(r, 200));
          if (!(await api.flowChannels()).find((c) => c.id === id)?.running) break;
        }
        await start(id, from);
      } catch (e) {
        fail(e);
      } finally {
        setRestarting(null);
      }
    },
    [fail, start],
  );

  // Close a channel: the agent or terminal stops and the channel leaves the list, like a closed tab.
  // The agent's conversation isn't lost: ▶ next to the project on the right continues it in a new channel.
  const closeNow = useCallback(
    (id: number) => {
      setChannels((list) => list.filter((c) => c.id !== id));
      api.flowDeleteChannel(id).then(reload).catch(fail);
    },
    [fail, reload],
  );
  // A channel with something running closes only after confirmation: an accidental middle-click
  // must not kill an agent mid-work.
  const [closing, setClosing] = useState<FlowChannel | null>(null);
  const close = useCallback(
    (id: number) => {
      const c = channels.find((x) => x.id === id);
      if (c?.running) setClosing(c);
      else closeNow(id);
    },
    [channels, closeNow],
  );

  // A new terminal in the home folder, opened and started right away.
  const newTerminal = useCallback(async () => {
    try {
      const c = await api.flowTerminalCreate(t("flow.terminal"));
      await reload();
      select(c.id);
      await start(c.id);
    } catch (e) {
      fail(e);
    }
  }, [fail, reload, select, start, t]);

  // Sessions of a channel: a stopped one starts with the chosen conversation, a running one restarts with it.
  const launch = useCallback(
    async (ch: FlowChannel, from: StartFrom) => {
      select(ch.id);
      // The chat follows the session being started: the chosen one, or (after "New session") the one the agent is
      // about to write — not the folder's latest, which is still the old one until then.
      if (from.kind === "session") setPin(ch.id, { session: from.id });
      else if (from.kind === "new" && isAgentCli(ch)) {
        const old = await api.flowSessions(ch.id).then(
          (v) => v.sessions[0]?.id ?? null,
          () => null,
        );
        setPin(ch.id, { fresh: true, old });
      } else setPin(ch.id, undefined);
      if (ch.running) await restart(ch.id, from);
      else await start(ch.id, from);
    },
    [restart, select, start],
  );
  const sessionMenu = useSessionMenu({ channels, select, launch, reload });
  // Chat or terminal per channel (remembered); a change re-renders.
  const [, setViewTick] = useState(0);
  const chooseView = useCallback((id: number, v: ChannelView) => {
    setViewOf(id, v);
    setViewTick((n) => n + 1);
  }, []);
  // A pasted file that couldn't be kept (too big, disk full) is reported like other errors.
  useEffect(() => onFileError(fail), [fail]);

  // The channels in the list, top to bottom: folded groups have no numbers.
  const hereFolded = !!stations?.length && folded.includes(HERE);
  const hereRows = useMemo(() => (hereFolded ? [] : channels), [hereFolded, channels]);
  const farRows = useMemo(
    () =>
      (stations ?? [])
        .filter((s) => !folded.includes(s.computer.id))
        .flatMap((s) => (s.channels ?? []).map((c): RemotePick => ({ computer: s.computer.id, uid: c.uid }))),
    [stations, folded],
  );
  // Ctrl+1...9: channel by number (page hotkeys don't work while help is open).
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (helpOpen) return;
      if (isSearchKey(e)) {
        // The other computer's page searches there.
        if (farId) return;
        e.preventDefault();
        setSearching(true);
        return;
      }
      const i = channelHotkey(e);
      if (i === null) return;
      const there = farRows[i - hereRows.length];
      if (hereRows[i]) select(hereRows[i].id);
      else if (there) setFar(there);
      else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [hereRows, farRows, farId, helpOpen, select, setFar]);

  // Esc closes "Changes" and "Costs" unless a dialog or menu is on top and takes the Esc itself.
  useEffect(() => {
    if (!panel) return;
    const onKey = (e: KeyboardEvent) => {
      if (
        e.key !== "Escape" ||
        helpOpen ||
        e.defaultPrevented ||
        document.querySelector('[role="dialog"], [role="menu"]')
      )
        return;
      setPanel(null);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [panel, helpOpen]);

  const startDir = async (dir: string) => {
    try {
      let c = channelsOf(channels, dir)[0];
      if (!c) {
        const d = channelDraft(dir, settings.flowAgent);
        c = {
          ...(await api.flowCreateChannel(d.name, d.dir, d.agent, d.command)),
          running: false,
          unread: false,
          exit: null,
        };
      }
      select(c.id);
      await start(c.id);
    } catch (e) {
      fail(e);
    }
  };
  const stopDir = (dir: string) => {
    for (const c of channelsOf(channels, dir)) if (c.running) void stop(c.id);
  };

  const drop = () => {
    const from = drag,
      to = over;
    setDrag(null);
    setOver(null);
    if (from === null || !to) return;
    const was = channels.map((c) => c.id);
    const ids = reorder(was, from, to.id, to.after);
    if (ids.join() === was.join()) return;
    // Show on screen immediately, without waiting for the save.
    setChannels((list) => ids.map((id) => list.find((c) => c.id === id)!).filter(Boolean));
    api
      .flowReorder(ids)
      .then(() => reload())
      .catch(fail);
  };

  const id = ch?.id ?? 0;
  const readDiff = useCallback(() => api.flowDiff(id), [id]);
  const readUsage = useCallback((days: number) => api.flowUsage(id, days), [id]);
  const file = conv?.file ?? "";
  const readConv = useCallback(() => api.flowConversation(file), [file]);
  const mdSource = useMemo(
    () => ({ read: () => api.flowRead(mdPath ?? ""), save: (text: string) => api.flowSave(mdPath ?? "", text) }),
    [mdPath],
  );
  // The core reads the conversations beforehand, so that the first search is quick.
  useEffect(() => {
    if (searching) api.flowSearchWarm().catch(() => {});
  }, [searching]);
  const state = ch ? channelState(ch) : null;
  const top = (
    <TopBar
      title={ch ? ch.name : t("flow.title")}
      sub={
        ch && (
          <>
            {channelKind(agents, ch, t)}
            {ch.dir && (
              <>
                {" "}
                ·{" "}
                <bdi dir="ltr" title={ch.dir}>
                  {ch.dir}
                </bdi>
              </>
            )}
          </>
        )
      }
    >
      {/* Looks like a search field; opens conversation search (Ctrl+Shift+F). */}
      <button className="search-field" title={`${t("search.title")} (Ctrl+Shift+F)`} onClick={() => setSearching(true)}>
        <Icon name="search" size={16} />
        <span className="grow">{t("search.button")}</span>
        <kbd>Ctrl+Shift+F</kbd>
      </button>
    </TopBar>
  );
  return (
    <>
      {!farAt && top}
      <div className="flow">
        <nav
          className="flow-channels"
          aria-label={t("flow.channels")}
          title={t("flow.channelsHint")}
          // Middle click doesn't paste the selection (Linux) or toggle autoscroll.
          onMouseDown={(e) => {
            if (isMiddleClick(e)) e.preventDefault();
          }}
          onAuxClick={(e) => {
            if (isMiddleClick(e) && isEmptyListSpot(e.target)) {
              e.preventDefault();
              void newTerminal();
            }
          }}
        >
          <div className="flow-chanhead">
            <h2 className="grow">{t("flow.channels")}</h2>
            <button
              className="icon-btn sm"
              title={t("flow.newTerminalHint")}
              aria-label={t("flow.newTerminal")}
              onClick={() => void newTerminal()}
            >
              <Icon name="terminal" size={16} />
            </button>
            <button
              className="icon-btn sm"
              title={t("flow.newChannel")}
              aria-label={t("flow.newChannel")}
              onClick={() =>
                setEdit({
                  id: null,
                  name: "",
                  dir: "",
                  agent: typeof settings.flowAgent === "string" ? settings.flowAgent : "claude",
                  command: "",
                })
              }
            >
              <Icon name="plus" size={16} />
            </button>
          </div>
          {!!stations?.length && (
            <GroupHead
              name={t("remote.here")}
              dot="running"
              open={!hereFolded}
              waiting={channels.filter((c) => c.waiting).length}
              onClick={() => setFolded(toggleFold(HERE))}
            />
          )}
          {channels.length === 0 && (
            <p className="muted small" style={{ padding: "4px 8px" }}>
              {t("flow.noChannels")}
            </p>
          )}
          {hereRows.map((c, i) => {
            const st = channelState(c);
            const on = !farAt && c.id === ch?.id;
            return (
              // Not a <button>: it contains its own close button.
              <div
                key={c.id}
                role="button"
                tabIndex={0}
                aria-current={on ? "true" : undefined}
                className={`flow-channel${on ? " active" : ""}${drag === c.id ? " dragging" : ""}${over?.id === c.id && drag !== c.id ? (over.after ? " drop-after" : " drop-before") : ""}`}
                // WebKitGTK won't start a drag without data, hence setData.
                draggable
                onDragStart={(e) => {
                  e.dataTransfer.setData("text/x-channel", String(c.id));
                  e.dataTransfer.effectAllowed = "move";
                  setDrag(c.id);
                }}
                onDragOver={(e) => {
                  if (drag === null) return;
                  e.preventDefault();
                  e.dataTransfer.dropEffect = "move";
                  const r = e.currentTarget.getBoundingClientRect();
                  const after = e.clientY > r.top + r.height / 2;
                  if (over?.id !== c.id || over.after !== after) setOver({ id: c.id, after });
                }}
                onDrop={(e) => {
                  e.preventDefault();
                  drop();
                }}
                onDragEnd={() => {
                  setDrag(null);
                  setOver(null);
                }}
                onClick={() => select(c.id)}
                onDoubleClick={() => setEdit({ ...c })}
                onKeyDown={(e) => {
                  if (e.target === e.currentTarget && (e.key === "Enter" || e.key === " ")) {
                    e.preventDefault();
                    select(c.id);
                  }
                }}
                onAuxClick={(e) => {
                  if (isMiddleClick(e)) {
                    e.preventDefault();
                    close(c.id);
                  }
                }}
                onContextMenu={(e) => {
                  e.preventDefault();
                  setChanMenu({ ch: c, x: e.clientX, y: e.clientY });
                }}
                title={`${c.name}\n${c.dir}\n${t(`flow.state.${st}` as Key)}${i < 9 ? ` · Ctrl+${i + 1}` : ""}`}
              >
                <span className={`flow-dot ${st}`} aria-label={t(`flow.state.${st}` as Key)} />
                <span className="flow-channel-text">
                  <span className="flow-channel-name">{c.name}</span>
                  <span className="muted small">{channelKind(agents, c, t)}</span>
                  {!isTerminal(c) && <GitLine dir={c.dir} />}
                </span>
                {i < 9 && <kbd className="flow-key">{i + 1}</kbd>}
                <button
                  className="icon-btn sm flow-more"
                  title={t("flow.sess.menu")}
                  aria-label={`${t("flow.sess.menu")}: ${c.name}`}
                  onClick={(e) => {
                    e.stopPropagation();
                    const r = e.currentTarget.getBoundingClientRect();
                    setChanMenu({ ch: c, x: r.left, y: r.bottom + 4 });
                  }}
                  onDoubleClick={(e) => e.stopPropagation()}
                >
                  <Icon name="more" size={14} />
                </button>
                <button
                  className="icon-btn sm flow-close"
                  title={t("flow.closeHint")}
                  aria-label={`${t("flow.close")}: ${c.name}`}
                  onClick={(e) => {
                    e.stopPropagation();
                    close(c.id);
                  }}
                  onDoubleClick={(e) => e.stopPropagation()}
                >
                  <Icon name="x" size={14} />
                </button>
              </div>
            );
          })}
          <RemoteGroups
            stations={stations ?? []}
            folded={folded}
            pick={far && { computer: far.computer, uid: farUid }}
            first={hereRows.length}
            onPick={setFar}
            onFold={(id) => setFolded(toggleFold(id))}
            onMenu={(s, c, x, y) => {
              setFarMenuOf(s.computer.id);
              setFarMenu({ ch: c, x, y });
            }}
            onNew={setMaking}
          />
          <button className="btn ghost sm add-computer" onClick={() => setAdding(true)}>
            <Icon name="pc" size={15} />
            {t("remote.add")}
          </button>
        </nav>
        {farAt ? (
          <RemotePane
            key={farAt.computer.id}
            station={farAt}
            channel={farChannel}
            slot={slot}
            items={farActions.items}
            onStart={farActions.start}
            onHere={() => setFar(null)}
          />
        ) : (
          <section className="flow-center" ref={center}>
            {conv ? (
              <ConversationView read={readConv} turn={conv.turn} query={conv.query} onClose={() => setConv(null)} />
            ) : mdPath ? (
              <MarkdownFile path={mdPath} source={mdSource} onClose={() => setMdPath(null)} />
            ) : ch && panel?.id === ch.id && panel.kind === "diff" ? (
              <SessionDiff read={readDiff} onClose={() => setPanel(null)} />
            ) : ch && panel?.id === ch.id && panel.kind === "costs" ? (
              <ChannelCosts
                id={ch.id}
                read={readUsage}
                agent={ch.agent}
                onClose={() => setPanel(null)}
                onPrices={() => setPage("settings")}
              />
            ) : ch && ch.agent === "local" ? (
              <>
                <div className="flow-head row">
                  <GitLine dir={ch.dir} full />
                  <span className="grow" />
                  {ch.dir && (
                    <button
                      className="btn sm"
                      title={t("diff.title")}
                      onClick={() => setPanel({ id: ch.id, kind: "diff" })}
                    >
                      <Icon name="history" size={15} />
                      <span className="flow-head-label">{t("diff.button")}</span>
                    </button>
                  )}
                  <button
                    className="icon-btn sm"
                    title={t("flow.editChannel")}
                    aria-label={t("flow.editChannel")}
                    onClick={() => setEdit({ ...ch })}
                  >
                    <Icon name="settings" size={16} />
                  </button>
                </div>
                <LocalAgentView
                  key={ch.id}
                  channel={ch}
                  onSettings={() => {
                    sessionStorage.setItem(SETTINGS_TAB_KEY, "local");
                    setPage("settings");
                  }}
                />
              </>
            ) : ch ? (
              <>
                <div className="flow-head row">
                  <span className={`flow-dot ${state}`} aria-label={t(`flow.state.${state}` as Key)} />
                  {!isTerminal(ch) && <GitLine dir={ch.dir} full />}
                  <span className="grow" />
                  {isAgentCli(ch) && (
                    <div className="seg flow-view" role="group" aria-label={t("flow.chat.view.hint")}>
                      {(["chat", "terminal"] as const).map((v) => (
                        <button
                          key={v}
                          type="button"
                          aria-pressed={viewOf(ch) === v}
                          title={t(`flow.chat.view.${v}`)}
                          onClick={() => chooseView(ch.id, v)}
                        >
                          <Icon name={v === "chat" ? "chat" : "terminal"} size={15} />
                          <span className="flow-head-label">{t(`flow.chat.view.${v}`)}</span>
                        </button>
                      ))}
                    </div>
                  )}
                  {ch.dir && !isTerminal(ch) && (
                    <button
                      className="btn sm"
                      title={t("diff.title")}
                      onClick={() => setPanel({ id: ch.id, kind: "diff" })}
                    >
                      <Icon name="history" size={15} />
                      <span className="flow-head-label">{t("diff.button")}</span>
                    </button>
                  )}
                  {!isTerminal(ch) && (
                    <button
                      className="btn sm flow-dup"
                      title={t("cost.title")}
                      onClick={() => setPanel({ id: ch.id, kind: "costs" })}
                    >
                      <Icon name="stats" size={15} />
                      {t("cost.button")}
                    </button>
                  )}
                  {/* The whole history as plain text, because terminal selection can't extend past the screen. */}
                  {/* The chat already shows the whole conversation as text. */}
                  {(ch.running || ch.exit !== null) && viewOf(ch) === "terminal" && (
                    <button
                      className="icon-btn sm"
                      title={t("flow.textHint")}
                      aria-label={t("flow.text")}
                      onClick={() => setTextOf(ch.id)}
                    >
                      <Icon name="copy" size={16} />
                    </button>
                  )}
                  {ch.running && ch.tmux && (
                    <button
                      className="icon-btn sm"
                      title={t("flow.split")}
                      aria-label={t("flow.split")}
                      aria-haspopup="menu"
                      onClick={(e) => {
                        const r = e.currentTarget.getBoundingClientRect();
                        setSplitMenu({ x: r.left, y: r.bottom + 4 });
                      }}
                    >
                      <Icon name="terminal" size={16} />
                    </button>
                  )}
                  {/* Quick commands are hints for the agent; a plain terminal shell would run them as commands. */}
                  {ch.running && !isTerminal(ch) && (
                    <button
                      className="btn sm"
                      title={t("snip.menu")}
                      aria-haspopup="menu"
                      onClick={(e) => {
                        const r = e.currentTarget.getBoundingClientRect();
                        setSnipMenu({ x: r.left, y: r.bottom + 4 });
                      }}
                    >
                      <Icon name="send" size={15} />
                      <span className="flow-head-label">{t("snip.button")}</span>
                    </button>
                  )}
                  {!isTerminal(ch) && (
                    <button
                      className="icon-btn sm"
                      title={t("git.recheck")}
                      aria-label={t("git.recheck")}
                      onClick={() => void refreshGit([ch.dir], true, true)}
                    >
                      <Icon name="restore" size={16} />
                    </button>
                  )}
                  {/* Launch and costs are also in "Controls" on the right; here they appear only in a narrow window without the right column. */}
                  {ch.running ? (
                    <button className="btn sm flow-dup" onClick={() => void stop(ch.id)}>
                      <Icon name="stop" size={15} />
                      {t("flow.stop")}
                    </button>
                  ) : (
                    <button className="btn sm primary flow-dup" onClick={() => void start(ch.id)}>
                      <Icon name="play" size={15} />
                      {ch.exit !== null ? t("flow.restart") : t("flow.start")}
                    </button>
                  )}
                  <button
                    className="icon-btn sm"
                    title={t("flow.sess.menu")}
                    aria-label={t("flow.sess.menu")}
                    onClick={(e) => {
                      const r = e.currentTarget.getBoundingClientRect();
                      setChanMenu({ ch, x: r.right - 220, y: r.bottom + 4 });
                    }}
                  >
                    <Icon name="more" size={16} />
                  </button>
                  <button
                    className="icon-btn sm"
                    title={t("flow.editChannel")}
                    aria-label={t("flow.editChannel")}
                    onClick={() => setEdit({ ...ch })}
                  >
                    <Icon name="settings" size={16} />
                  </button>
                </div>
                <LongSessionHint ch={ch} onNew={sessionMenu.newSession} />
                {agentThemeStale(ch, dark) && (
                  <div className="flow-theme-note row small" role="status">
                    <Icon name={dark ? "moon" : "sun"} size={15} />
                    <span className="grow">{t(dark ? "flow.themeStaleDark" : "flow.themeStaleLight")}</span>
                    <button className="btn sm" disabled={restarting === ch.id} onClick={() => void restart(ch.id)}>
                      <Icon name="restore" size={15} />
                      {t("flow.themeRestart")}
                    </button>
                  </div>
                )}
                {!ch.running && startErr[ch.id] && (
                  <p className="flow-note small row" role="alert">
                    <span className="grow">{startErr[ch.id]}</span>
                    {!isTerminal(ch) && ch.agent !== "custom" && (
                      <button
                        className="btn sm"
                        onClick={() => {
                          sessionStorage.setItem(SETTINGS_TAB_KEY, "agents");
                          setPage("settings");
                        }}
                      >
                        {t("flow.openAgents")}
                      </button>
                    )}
                  </p>
                )}
                {ch.running && ch.installingSince != null && (
                  <p className="flow-note muted small" role="status">
                    <InstallClock since={ch.installingSince} />
                  </p>
                )}
                {!ch.running && !startErr[ch.id] && (
                  <p className="flow-note muted small" role="status">
                    {ch.exit !== null
                      ? (() => {
                          const n = exitNote(ch.exit, stoppedIds.has(ch.id));
                          return t(n.key, n);
                        })()
                      : t("flow.idle", {
                          agent: isTerminal(ch)
                            ? t("flow.terminal")
                            : agentName(agents, ch.agent, ch.command || t("flow.agentCustom"), t),
                          dir: ch.dir,
                        })}
                  </p>
                )}
                {/* The chat lies over the terminal, which stays laid out at its size (the agent's screen doesn't reflow)
                  and hidden, so it can't take focus or keys. */}
                <div className={`flow-stage${viewOf(ch) === "chat" ? " chat" : ""}`}>
                  <FlowTerminal channel={ch} session={sessions[ch.id] ?? 0} />
                  {viewOf(ch) === "chat" && (
                    <FlowChat key={ch.id} channel={ch} onTerminal={() => chooseView(ch.id, "terminal")} />
                  )}
                </div>
                {viewOf(ch) === "terminal" && (
                  <p className="muted small flow-hint">{t(ch.tmux ? "flow.copyHintTmux" : "flow.copyHint")}</p>
                )}
              </>
            ) : (
              <p className="muted" style={{ padding: 22 }}>
                {t("flow.noChannels")}
              </p>
            )}
          </section>
        )}
      </div>
      {farMenu && <ActionMenu menu={farMenu} onClose={() => setFarMenu(null)} items={menuActions.items(farMenu.ch)} />}
      {farActions.dialogs}
      {menuActions.dialogs}
      {making && (
        <NewRemoteChannel
          station={making}
          onClose={() => setMaking(null)}
          onMade={(uid) => {
            setMaking(null);
            setFar({ computer: making.computer.id, uid });
          }}
        />
      )}
      {adding && (
        <Modal
          title={t("remote.add")}
          onClose={() => {
            setAdding(false);
            // It may be connected already.
            void refreshComputers().catch(fail);
          }}
        >
          <AddComputer
            dark={dark}
            onCancel={() => setAdding(false)}
            onDone={(c) => {
              setAdding(false);
              void refreshComputers().catch(fail);
              setFar({ computer: c.id, uid: null });
            }}
          />
        </Modal>
      )}
      {!farAt &&
        slot &&
        createPortal(
          <>
            {ch && (
              <FlowMetrics
                channel={ch}
                onStart={() => void start(ch.id)}
                onStop={() => void stop(ch.id)}
                onCosts={() => setPanel({ id: ch.id, kind: "costs" })}
              />
            )}
            <Projects
              channels={channels}
              openPath={mdPath}
              onStart={(d) => void startDir(d)}
              onStop={stopDir}
              onOpen={setMdPath}
            />
          </>,
          slot,
        )}
      {edit && (
        <ChannelDialog
          draft={edit}
          agents={agents}
          onClose={() => setEdit(null)}
          onSaved={(c) => {
            setEdit(null);
            void reload();
            select(c.id);
          }}
          onDelete={
            edit.id !== null
              ? () => {
                  const c = channels.find((x) => x.id === edit.id);
                  setEdit(null);
                  if (c) setDel(c);
                }
              : undefined
          }
        />
      )}
      {textOf !== null && ch?.id === textOf && (
        <ChannelText
          id={ch.id}
          name={ch.name}
          onClose={() => {
            setTextOf(null);
            focusTerminal(ch.id);
          }}
        />
      )}
      {snipMenu && ch && (
        <ActionMenu
          menu={snipMenu}
          onClose={() => setSnipMenu(null)}
          items={[
            ...snippetsFrom(settings.flowSnippets, t).map((s): MenuItem => ({
              label: s.enter ? s.name : `${s.name} …`,
              icon: "send",
              run: () => {
                pasteToTerminal(ch.id, s.text, s.enter);
              },
            })),
            "sep",
            {
              label: t("snip.edit"),
              icon: "settings",
              run: () => {
                sessionStorage.setItem(SETTINGS_TAB_KEY, "flow");
                setPage("settings");
              },
            },
          ]}
        />
      )}
      {splitMenu && ch && (
        <ActionMenu
          menu={splitMenu}
          onClose={() => setSplitMenu(null)}
          items={[
            {
              label: t("flow.splitRight"),
              icon: "terminal",
              run: () =>
                api
                  .flowSplit(ch.id, false)
                  .then(() => focusTerminal(ch.id))
                  .catch(fail),
            },
            {
              label: t("flow.splitDown"),
              icon: "terminal",
              run: () =>
                api
                  .flowSplit(ch.id, true)
                  .then(() => focusTerminal(ch.id))
                  .catch(fail),
            },
          ]}
        />
      )}
      {chanMenu && (
        <ActionMenu
          menu={chanMenu}
          onClose={() => setChanMenu(null)}
          items={[
            ...sessionMenu.items(chanMenu.ch),
            "sep",
            { label: t("flow.rename"), icon: "edit", run: () => setRenaming(chanMenu.ch) },
            chanMenu.ch.running
              ? { label: t("flow.stop"), icon: "stop", run: () => void stop(chanMenu.ch.id) }
              : {
                  label: t("flow.start"),
                  icon: "play",
                  run: () => {
                    select(chanMenu.ch.id);
                    void start(chanMenu.ch.id);
                  },
                },
            { label: t("flow.editChannel"), icon: "settings", run: () => setEdit({ ...chanMenu.ch }) },
            "sep",
            { label: t("flow.close"), icon: "x", danger: true, run: () => close(chanMenu.ch.id) },
          ]}
        />
      )}
      {sessionMenu.dialogs}
      {renaming && (
        <NameDialog
          title={t("flow.rename")}
          initial={renaming.name}
          onClose={() => {
            setRenaming(null);
            if (ch) focusTerminal(ch.id);
          }}
          onSave={(name) => {
            const c = renaming;
            setRenaming(null);
            api
              .flowRenameChannel(c.id, name)
              .then(reload)
              .then(() => {
                if (ch) focusTerminal(ch.id);
              })
              .catch(fail);
          }}
        />
      )}
      {closing && (
        <Confirm
          danger
          text={t(isTerminal(closing) ? "flow.closeRunningTerminalConfirm" : "flow.closeRunningConfirm", {
            name: closing.name,
          })}
          yesLabel={t("flow.stopAndClose")}
          onNo={() => setClosing(null)}
          onYes={() => {
            const c = closing;
            setClosing(null);
            closeNow(c.id);
          }}
        />
      )}
      {del && (
        <Confirm
          danger
          text={t("flow.deleteConfirm", { name: del.name })}
          yesLabel={t("common.delete")}
          onNo={() => setDel(null)}
          onYes={() => {
            const c = del;
            setDel(null);
            api.flowDeleteChannel(c.id).then(reload).catch(fail);
          }}
        />
      )}
      {searching && (
        <ConversationSearch
          search={searchHere}
          title={t("search.title")}
          hint={t("search.hint")}
          onClose={() => setSearching(false)}
          onOpen={(h, query) => {
            setSearching(false);
            setConv({ file: h.key, turn: h.turn, query });
          }}
        />
      )}
    </>
  );
}

/** How long an agent installer has been running: it can go quiet for minutes while it downloads. */
function InstallClock({ since }: { since: number }) {
  const t = useT();
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, []);
  const s = Math.max(0, Math.floor((now - since) / 1000));
  return <>{t("flow.installing", { time: `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}` })}</>;
}
