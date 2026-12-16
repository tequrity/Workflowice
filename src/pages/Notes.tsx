// "Notes": a tree of folders and notes of any depth (a note can have children too), right-click and "⋯" menus, drag and
// drop, favourites, trash, search with suggestions while typing, and a Markdown editor with autosave. Where notes are
// stored (encrypted in the profile or in an open .md folder) is set in Settings.
import { EditorContent, useEditor, type Editor } from "@tiptap/react";
import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from "react";
import {
  api,
  errorMessage,
  fileUrl,
  type NodeKind,
  type NoteHit,
  type NoteNode,
  type NotesView,
  type NoteVersion,
  type TagCount,
} from "../api";
import { ActionMenu } from "../components/ActionMenu";
import { EditorToolbar } from "../components/EditorToolbar";
import { EventDialog } from "../components/EventDialog";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { Icon } from "../components/Icon";
import { IconPicker, NoteIcon } from "../components/NoteIcon";
import { Confirm, Modal } from "../components/ui";
import { useT } from "../i18n";
import { TopBar } from "../layout/Shell";
import { attToUrl, renderMarkdown, urlToAtt } from "../lib/markdown";
import { today } from "../lib/dates";
import { Banner } from "../components/NoteBanner";
import {
  fmGet,
  fmSet,
  insertContent,
  joinFrontmatter,
  localFilePaths,
  mediaUrls,
  noteExtensions,
  splitFrontmatter,
} from "../lib/noteEditor";
import {
  ancestors,
  applyTemplate,
  asTag,
  templateNotes,
  templatesFolder,
  childrenMap,
  daysLeft,
  dropPos,
  highlight,
  isWithin,
  linkSuggestions,
  linkTitle,
  moveTarget,
  openLinkQuery,
  plainSnippet,
  resolveLink,
  snippetFromWord,
  trashRoots,
  uniqueTitle,
  type DropPos,
} from "../lib/notes";
import { useNarrow } from "../lib/platform";
import { useApp } from "../state/app";

export const AUTOSAVE_MS = 600;
// Files from an open notes folder (`![[…]]`) are shown via wffile.
mediaUrls.vault = (name) => fileUrl(`vault/${name}`);

/** Banner URL to display: `att:ID` is a profile attachment, `[[name]]` is a file in the notes folder, http(s) as is. */
type Version = { title: string; body: string };

/**
 * What to do with a note read from disk: `same` means the editor has already seen it, or it is our own save still in
 * flight (no "changed externally" banner then); `apply` means take it; `conflict` means ask the user, because they have
 * unsaved edits.
 */
export function diskChange(
  disk: Version,
  base: Version,
  saving: Version | null,
  dirty: boolean,
): "same" | "apply" | "conflict" {
  const eq = (a: Version | null) => !!a && a.title === disk.title && a.body === disk.body;
  if (eq(base) || eq(saving)) return "same";
  return dirty ? "conflict" : "apply";
}

function bannerUrl(v: string): string {
  const att = /^att:([0-9a-fA-F-]+)$/.exec(v);
  if (att) return fileUrl(att[1]);
  const wiki = /^!?\[\[([^\]|]+)/.exec(v);
  if (wiki) return fileUrl(`vault/${wiki[1]}`);
  return /^https?:\/\//.test(v) ? v : fileUrl(`vault/${v}`);
}

/** File markup from the core → banner value in the properties. */
function bannerValue(md: string): string | null {
  const att = /\(att:([0-9a-fA-F-]+)\)$/.exec(md);
  if (att) return `att:${att[1]}`;
  const wiki = /^!\[\[([^\]]+)\]\]$/.exec(md);
  return wiki ? `[[${wiki[1]}]]` : null;
}

/** File picker (like the OS "Open" button). */
function pickFiles(accept: string, multiple: boolean): Promise<File[]> {
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = accept;
    input.multiple = multiple;
    input.onchange = () => resolve(input.files ? [...input.files] : []);
    input.click();
  });
}
/** Ctrl+P marker already handled by the page (so search does not reopen on every return). */
let searchHandled = 0;

type Menu = { node: NoteNode | null; x: number; y: number };
type Tree = {
  nodes: NoteNode[];
  kids: Map<string, NoteNode[]>;
  selected: string | null;
  expanded: Set<string>;
  renaming: string | null;
  drop: { id: string; pos: DropPos } | null;
  select: (id: string) => void;
  toggle: (id: string, open?: boolean) => void;
  openMenu: (m: Menu) => void;
  rename: (id: string | null, title?: string) => void;
  setDrop: (d: { id: string; pos: DropPos } | null) => void;
  move: (dragId: string, targetId: string, pos: DropPos) => void;
};
const TreeCtx = createContext<Tree | null>(null);
const useTree = () => useContext(TreeCtx)!;

function Row({ node, depth }: { node: NoteNode; depth: number }) {
  const t = useT();
  const tr = useTree();
  const children = tr.kids.get(node.id) ?? [];
  const open = tr.expanded.has(node.id);
  const drop = tr.drop?.id === node.id ? tr.drop.pos : null;
  return (
    <li role="treeitem" aria-expanded={children.length ? open : undefined} aria-selected={tr.selected === node.id}>
      <div
        className={`note-row${tr.selected === node.id ? " active" : ""}${drop ? ` drop-${drop}` : ""}`}
        style={{ paddingInlineStart: 6 + depth * 16 }}
        draggable={tr.renaming !== node.id}
        onClick={() => tr.select(node.id)}
        onContextMenu={(e) => {
          e.preventDefault();
          e.stopPropagation();
          tr.openMenu({ node, x: e.clientX, y: e.clientY });
        }}
        onDragStart={(e) => {
          e.dataTransfer.setData("text/x-note", node.id);
          e.dataTransfer.effectAllowed = "move";
        }}
        onDragOver={(e) => {
          if (!e.dataTransfer.types.includes("text/x-note")) return;
          e.preventDefault();
          const r = e.currentTarget.getBoundingClientRect();
          const pos = dropPos(e.clientY - r.top, r.height);
          if (tr.drop?.id !== node.id || tr.drop.pos !== pos) tr.setDrop({ id: node.id, pos });
        }}
        onDragLeave={() => tr.drop?.id === node.id && tr.setDrop(null)}
        onDrop={(e) => {
          e.preventDefault();
          const id = e.dataTransfer.getData("text/x-note");
          const pos = tr.drop?.pos ?? "inside";
          tr.setDrop(null);
          if (id) tr.move(id, node.id, pos);
        }}
      >
        <button
          className="note-twisty"
          tabIndex={-1}
          aria-hidden={!children.length}
          style={{ visibility: children.length ? "visible" : "hidden" }}
          onClick={(e) => {
            e.stopPropagation();
            tr.toggle(node.id);
          }}
        >
          <Icon name={open ? "chevronDown" : "chevronRight"} size={14} />
        </button>
        <NoteIcon icon={node.icon} kind={node.kind} size={17} />
        {tr.renaming === node.id ? (
          <input
            className="input note-rename"
            autoFocus
            defaultValue={node.title}
            aria-label={t("notes.rename")}
            onClick={(e) => e.stopPropagation()}
            onFocus={(e) => e.currentTarget.select()}
            onBlur={(e) => tr.rename(null, e.currentTarget.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") e.currentTarget.blur();
              if (e.key === "Escape") tr.rename(null);
            }}
          />
        ) : (
          <span className="note-title" title={node.title}>
            {node.title}
          </span>
        )}
        {node.favorite && <Icon name="star" size={12} className="note-fav" />}
        <button
          className="icon-btn sm note-more"
          title={t("notes.actions")}
          aria-label={t("notes.actions")}
          onClick={(e) => {
            e.stopPropagation();
            const r = e.currentTarget.getBoundingClientRect();
            tr.openMenu({ node, x: r.left, y: r.bottom + 4 });
          }}
        >
          <Icon name="more" size={16} />
        </button>
      </div>
      {open && children.length > 0 && (
        <ul role="group">
          {children.map((c) => (
            <Row key={c.id} node={c} depth={depth + 1} />
          ))}
        </ul>
      )}
    </li>
  );
}

/** "Move to…": the whole tree except the node itself and its descendants. */
function MoveDialog({
  node,
  nodes,
  onMove,
  onClose,
}: {
  node: NoteNode;
  nodes: NoteNode[];
  onMove: (parent: string | null) => void;
  onClose: () => void;
}) {
  const t = useT();
  const kids = useMemo(() => childrenMap(nodes), [nodes]);
  const rows: { n: NoteNode; depth: number }[] = [];
  const walk = (parent: string, depth: number) => {
    for (const n of kids.get(parent) ?? []) {
      if (isWithin(nodes, n.id, node.id)) continue;
      rows.push({ n, depth });
      walk(n.id, depth + 1);
    }
  };
  walk("", 1);
  return (
    <Modal title={t("notes.moveTitle", { title: node.title })} onClose={onClose}>
      <div className="stack" style={{ gap: 2, maxHeight: 420, overflow: "auto" }}>
        <button className="menu-item" disabled={node.parentId === null} onClick={() => onMove(null)}>
          <span className="row" style={{ gap: 8 }}>
            <Icon name="notes" size={16} />
            {t("notes.root")}
          </span>
        </button>
        {rows.map(({ n, depth }) => (
          <button
            key={n.id}
            className="menu-item"
            disabled={n.id === node.parentId}
            style={{ paddingInlineStart: 12 + depth * 16 }}
            onClick={() => onMove(n.id)}
          >
            <span className="row" style={{ gap: 8 }}>
              <NoteIcon icon={n.icon} kind={n.kind} size={16} />
              {n.title}
            </span>
          </button>
        ))}
      </div>
    </Modal>
  );
}

function TrashDialog({ nodes, onClose, onChanged }: { nodes: NoteNode[]; onClose: () => void; onChanged: () => void }) {
  const t = useT();
  const { fail } = useApp();
  const [purge, setPurge] = useState<NoteNode | null>(null);
  const roots = trashRoots(nodes);
  const [now] = useState(() => Date.now());
  return (
    <Modal title={t("notes.trash")} onClose={onClose} wide>
      <p className="muted small">{t("notes.trashHint")}</p>
      {roots.length === 0 ? (
        <p className="muted">{t("notes.trashEmpty")}</p>
      ) : (
        <div className="stack" style={{ gap: 6 }}>
          {roots.map((n) => (
            <div key={n.id} className="content-card row" style={{ padding: "8px 12px", gap: 10 }}>
              <NoteIcon icon={n.icon} kind={n.kind} />
              <span className="grow" style={{ minWidth: 0 }}>
                <b className="note-title">{n.title}</b>
                <span className="muted small"> · {t("notes.daysLeft", { n: daysLeft(n.deletedAt ?? now, now) })}</span>
              </span>
              <button className="btn sm" onClick={() => api.restoreNote(n.id).then(onChanged).catch(fail)}>
                <Icon name="restore" size={14} />
                {t("notes.restore")}
              </button>
              <button
                className="icon-btn sm"
                title={t("notes.purge")}
                aria-label={t("notes.purge")}
                onClick={() => setPurge(n)}
              >
                <Icon name="trash" size={14} />
              </button>
            </div>
          ))}
        </div>
      )}
      {purge && (
        <Confirm
          danger
          text={t("notes.purgeConfirm", { title: purge.title })}
          onNo={() => setPurge(null)}
          onYes={() =>
            api
              .purgeNote(purge.id)
              .then(() => {
                setPurge(null);
                onChanged();
              })
              .catch(fail)
          }
        />
      )}
    </Modal>
  );
}

/** Search: results under the field while typing; ↑↓ and Enter to open. */
function Search({
  onOpen,
  focusTick,
  preset,
}: {
  onOpen: (id: string) => void;
  focusTick: number;
  preset: { q: string; tick: number };
}) {
  const t = useT();
  const [q, setQ] = useState("");
  const [tags, setTags] = useState<TagCount[]>([]);
  const [hits, setHits] = useState<NoteHit[]>([]);
  const [cur, setCur] = useState(0);
  const [open, setOpen] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (focusTick > searchHandled) {
      searchHandled = focusTick;
      input.current?.focus();
      input.current?.select();
    }
  }, [focusTick]);
  // Clicking a tag in a note shows all notes with it.
  const [presetSeen, setPresetSeen] = useState(0);
  if (preset.tick !== presetSeen) {
    setPresetSeen(preset.tick);
    if (preset.tick) {
      setQ(preset.q);
      setOpen(true);
    }
  }
  useEffect(() => {
    if (preset.tick) input.current?.focus();
  }, [preset.tick]);
  // `#…` searches by tag: tag suggestions and notes with the exact tag (and nested tags).
  const tagQuery = q.trim().startsWith("#") ? q.trim().slice(1).toLowerCase() : null;
  useEffect(() => {
    if (tagQuery === null) return;
    let live = true;
    api
      .noteTags()
      .then((r) => {
        if (live) setTags(r);
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [tagQuery === null]); // eslint-disable-line react-hooks/exhaustive-deps -- load tags once on entering tag mode
  useEffect(() => {
    if (!q.trim()) return;
    let live = true;
    const tag = asTag(q);
    const find = tagQuery !== null ? (tag ? api.notesByTag(tag) : Promise.resolve([])) : api.searchNotes(q);
    const h = setTimeout(
      () =>
        find
          .then((r) => {
            if (live) {
              setHits(r);
              setCur(0);
            }
          })
          .catch(() => {}),
      120,
    );
    return () => {
      live = false;
      clearTimeout(h);
    };
  }, [q, tagQuery]);
  const tagHints =
    tagQuery === null ? [] : tags.filter((x) => x.tag.startsWith(tagQuery) && x.tag !== tagQuery).slice(0, 12);
  const pick = (h: NoteHit | undefined) => {
    if (!h) return;
    onOpen(h.id);
    setOpen(false);
    input.current?.blur();
  };
  return (
    <div className="note-search">
      <Icon name="search" size={16} className="muted" />
      <input
        ref={input}
        className="input"
        value={q}
        placeholder={t("notes.search")}
        title={`${t("notes.search")} (Ctrl+P)`}
        aria-label={t("notes.search")}
        role="combobox"
        aria-expanded={open && hits.length > 0}
        aria-controls="note-hits"
        onChange={(e) => {
          setQ(e.target.value);
          setOpen(true);
          if (!e.target.value.trim()) setHits([]);
        }}
        onFocus={() => setOpen(true)}
        onBlur={() => setTimeout(() => setOpen(false), 150)}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown") {
            e.preventDefault();
            setCur((c) => Math.min(c + 1, hits.length - 1));
          }
          if (e.key === "ArrowUp") {
            e.preventDefault();
            setCur((c) => Math.max(c - 1, 0));
          }
          if (e.key === "Enter") pick(hits[cur]);
          if (e.key === "Escape") {
            setQ("");
            input.current?.blur();
          }
        }}
      />
      {open && q.trim() && (
        <div id="note-hits" className="popover raised note-hits" role="listbox">
          {tagHints.length > 0 && (
            <div className="tag-hints">
              {tagHints.map((x) => (
                <button
                  key={x.tag}
                  className="note-tag-chip"
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => setQ(`#${x.tag}`)}
                >
                  #{x.tag} <span className="muted">{x.count}</span>
                </button>
              ))}
            </div>
          )}
          {hits.length === 0 ? (
            tagHints.length > 0 ? null : (
              <p className="muted small" style={{ padding: "8px 10px" }}>
                {tagQuery !== null && tags.length === 0 ? t("notes.noTags") : t("notes.nothing")}
              </p>
            )
          ) : (
            hits.map((h, i) => (
              <button
                key={h.id}
                role="option"
                aria-selected={i === cur}
                className={`note-hit${i === cur ? " cur" : ""}`}
                onMouseEnter={() => setCur(i)}
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => pick(h)}
              >
                <span className="row" style={{ gap: 8 }}>
                  <NoteIcon icon={h.icon} kind={h.kind} size={16} />
                  <b className="note-title">
                    {highlight(h.title, q).map((p, k) => (p.hit ? <mark key={k}>{p.text}</mark> : p.text))}
                  </b>
                </span>
                {h.path.length > 0 && <span className="muted small note-path">{h.path.join(" / ")}</span>}
                {h.snippet && (
                  <span className="small note-snippet">
                    {highlight(plainSnippet(snippetFromWord(h.snippet)), q).map((p, k) =>
                      p.hit ? <mark key={k}>{p.text}</mark> : p.text,
                    )}
                  </span>
                )}
              </button>
            ))
          )}
        </div>
      )}
    </div>
  );
}

type EditorProps = {
  id: string;
  nodes: NoteNode[];
  onSaved: (titleChanged: boolean) => void;
  onOpen: (id: string) => void;
  onIcon: (n: NoteNode) => void;
  onFavorite: (n: NoteNode) => void;
  /** Clicking a `[[link]]` that does not exist creates a note with that title. */
  onCreateLinked: (title: string) => Promise<string | null>;
  onTag: (tag: string) => void;
  /** Increments when the note may have changed externally (window refocus, updated links). */
  refresh: number;
  /** A freshly created note: cursor in the title with "Untitled" selected, so the user types their own right away. */
  fresh?: boolean;
  onFreshUsed?: () => void;
};

/** Note editor: loads the note first, then shows it. */
function NoteEditor(p: EditorProps) {
  const t = useT();
  const { fail } = useApp();
  const [note, setNote] = useState<{ title: string; body: string } | null>(null);
  useEffect(() => {
    api.note(p.id).then(setNote).catch(fail);
  }, [p.id, fail]);
  return note ? (
    <LoadedEditor {...p} initialTitle={note.title} initialBody={note.body} />
  ) : (
    <div className="page muted">{t("common.loading")}</div>
  );
}

type Suggest = { query: string; from: number; to: number; x: number; y: number; cur: number };

/** Title, formatting toolbar, text, "Linked here". Saves itself while typing (after {AUTOSAVE_MS} ms of silence). */
function LoadedEditor({
  id,
  nodes,
  onSaved,
  onOpen,
  onIcon,
  onFavorite,
  onCreateLinked,
  onTag,
  refresh,
  fresh,
  onFreshUsed,
  initialTitle,
  initialBody,
}: EditorProps & { initialTitle: string; initialBody: string }) {
  const t = useT();
  const { fail, toast } = useApp();
  const [title, setTitle] = useState(initialTitle);
  const [state, setState] = useState<"saved" | "dirty" | "saving">("saved");
  /** The note changed externally while there are unsaved edits here: the disk text awaits the user's decision. */
  const [conflict, setConflict] = useState<{ title: string; body: string } | null>(null);
  const [suggest, setSuggest] = useState<Suggest | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const editorRef = useRef<Editor | null>(null);
  const titleRef = useRef(initialTitle);
  const savedTitle = useRef(initialTitle);
  /** What is in storage (after load or the last save); external changes are compared against it. */
  const base = useRef({ title: initialTitle, body: initialBody });
  /** What is being saved right now (until the core replies). */
  const inFlight = useRef<Version | null>(null);
  /** Obsidian properties block (`---`…`---`): kept out of the editor and put back on save. */
  const [front, setFront] = useState(() => splitFrontmatter(initialBody).front);
  const frontRef = useRef(front);
  useEffect(() => {
    frontRef.current = front;
  }, [front]);
  const titleAtFocus = useRef(initialTitle);
  const node = nodes.find((n) => n.id === id);
  const nodesRef = useRef(nodes);
  useEffect(() => {
    nodesRef.current = nodes;
  }, [nodes]);
  const suggestRef = useRef<Suggest | null>(null);
  useEffect(() => {
    suggestRef.current = suggest;
  }, [suggest]);

  const save = useCallback(async () => {
    if (timer.current) clearTimeout(timer.current);
    timer.current = null;
    const ed = editorRef.current;
    if (!ed) return;
    setState("saving");
    const body = joinFrontmatter(frontRef.current, urlToAtt(ed.getMarkdown(), fileUrl));
    inFlight.current = { title: titleRef.current, body };
    try {
      const n = await api.saveNote(id, titleRef.current, body);
      const changed = n.title !== savedTitle.current;
      savedTitle.current = n.title;
      base.current = { title: n.title, body };
      // Drop a banner caused by our own save.
      setConflict((c) => (c && c.title === n.title && c.body === body ? null : c));
      setState("saved");
      onSaved(changed);
    } catch (e) {
      setState("dirty");
      fail(e);
    } finally {
      inFlight.current = null;
    }
  }, [id, fail, onSaved]);
  const saveRef = useRef(save);
  useEffect(() => {
    saveRef.current = save;
  }, [save]);
  const schedule = useCallback(() => {
    setState("dirty");
    if (timer.current) clearTimeout(timer.current);
    timer.current = setTimeout(() => void saveRef.current(), AUTOSAVE_MS);
  }, []);

  // Suggestions after `[[`: what is typed from `[[` to the cursor in this paragraph.
  const updateSuggest = useCallback((ed: Editor) => {
    const { $from, empty } = ed.state.selection;
    const q = empty ? openLinkQuery($from.parent.textBetween(0, $from.parentOffset, undefined, "￼")) : null;
    if (q === null) {
      setSuggest(null);
      return;
    }
    const c = ed.view.coordsAtPos($from.pos);
    setSuggest((s) => ({
      query: q,
      from: $from.pos - q.length - 2,
      to: $from.pos,
      x: c.left,
      y: c.bottom,
      cur: s?.query === q ? s.cur : 0,
    }));
  }, []);
  const insertLink = useCallback((title: string) => {
    const s = suggestRef.current;
    const ed = editorRef.current;
    if (!s || !ed) return;
    ed.chain()
      .focus()
      .insertContentAt({ from: s.from, to: s.to }, [
        { type: "wikiLink", attrs: { target: title } },
        { type: "text", text: " " },
      ])
      .run();
    setSuggest(null);
  }, []);
  const choices = suggest ? linkSuggestions(nodes, suggest.query, id) : [];
  const canCreate = !!suggest && suggest.query.trim() !== "" && !resolveLink(nodes, suggest.query);
  const choose = useCallback(
    async (i: number) => {
      const s = suggestRef.current;
      if (!s) return;
      const list = linkSuggestions(nodesRef.current, s.query, id);
      if (i < list.length) insertLink(list[i].title);
      else if (s.query.trim()) {
        const created = await onCreateLinked(s.query.trim());
        if (created) insertLink(s.query.trim());
      }
    },
    [id, insertLink, onCreateLinked],
  );
  const chooseRef = useRef(choose);
  useEffect(() => {
    chooseRef.current = choose;
  }, [choose]);

  // Files in a note: photos, audio and video are shown inline, others as a link.
  const [uploading, setUploading] = useState(0);
  // `File` comes from the clipboard or drag and drop; a string is a file path on disk (from a file manager).
  const upload = useCallback(
    async (files: (File | string)[], pos?: number) => {
      const ed = editorRef.current;
      if (!ed) return;
      for (const f of files) {
        setUploading((n) => n + 1);
        try {
          const md =
            typeof f === "string"
              ? await api.putNoteMediaPath(f, { note: id, day: today() })
              : await api.putNoteMedia(new Uint8Array(await f.arrayBuffer()), {
                  name: f.name || "файл",
                  mime: f.type,
                  note: id,
                  day: today(),
                });
          const nodes = insertContent(md, fileUrl);
          if (pos !== undefined) ed.chain().focus().insertContentAt(pos, nodes).run();
          else ed.chain().focus().insertContent(nodes).run();
        } catch (e) {
          fail(e);
        } finally {
          setUploading((n) => n - 1);
        }
      }
    },
    [id, fail],
  );
  const uploadRef = useRef(upload);
  useEffect(() => {
    uploadRef.current = upload;
  }, [upload]);

  const editor = useEditor({
    extensions: noteExtensions({
      taskLabel: (text) => t("notes.taskCheckbox", { text: text.trim() || t("notes.taskEmpty") }),
    }),
    content: attToUrl(splitFrontmatter(initialBody).body, fileUrl),
    contentType: "markdown",
    editorProps: {
      attributes: { class: "md note-body", "aria-label": t("notes.body") },
      handleKeyDown: (_view, e) => {
        const s = suggestRef.current;
        if (!s) return false;
        const count =
          linkSuggestions(nodesRef.current, s.query, id).length +
          (s.query.trim() && !resolveLink(nodesRef.current, s.query) ? 1 : 0);
        if (e.key === "ArrowDown" || e.key === "ArrowUp") {
          setSuggest({ ...s, cur: count ? (s.cur + (e.key === "ArrowDown" ? 1 : count - 1)) % count : 0 });
          return true;
        }
        if ((e.key === "Enter" || e.key === "Tab") && count) {
          void chooseRef.current(s.cur);
          return true;
        }
        if (e.key === "Escape") {
          setSuggest(null);
          return true;
        }
        return false;
      },
      handleDrop: (view, e) => {
        const dropped = [...(e.dataTransfer?.files ?? [])];
        const files = dropped.length ? dropped : localFilePaths(e.dataTransfer);
        if (!files.length) return false;
        e.preventDefault();
        const pos = view.posAtCoords({ left: e.clientX, top: e.clientY })?.pos;
        void uploadRef.current(files, pos);
        return true;
      },
      handlePaste: (_view, e) => {
        const pasted = [...(e.clipboardData?.files ?? [])];
        const files = pasted.length ? pasted : localFilePaths(e.clipboardData);
        if (!files.length) return false;
        void uploadRef.current(files);
        return true;
      },
      handleClick: (_view, _pos, e) => {
        const el = e.target as HTMLElement;
        // Link to a profile file (`[act.pdf](att:ID)`): open with the default application.
        const href = el.closest<HTMLAnchorElement>("a[href]")?.getAttribute("href");
        const att = href ? /^\]\((att:[0-9a-fA-F-]+)\)$/.exec(urlToAtt(`](${href})`, fileUrl))?.[1] : undefined;
        // preventDefault: otherwise the global link handler (App) would open the same file a second time.
        if (att) {
          e.preventDefault();
          api.openNoteFile(att).catch(fail);
          return true;
        }
        const link = el.closest<HTMLElement>("[data-wikilink]");
        if (link) {
          void openLink(link.dataset.wikilink ?? "");
          return true;
        }
        const tag = el.closest<HTMLElement>("[data-tag]");
        if (tag) {
          onTag(tag.dataset.tag ?? "");
          return true;
        }
        return false;
      },
    },
    onUpdate: ({ editor: ed }) => {
      schedule();
      updateSuggest(ed);
    },
    onSelectionUpdate: ({ editor: ed }) => updateSuggest(ed),
    onBlur: () => setTimeout(() => setSuggest(null), 150),
  });
  useEffect(() => {
    editorRef.current = editor;
  }, [editor]);

  // Following a link: open the note if it exists, otherwise offer to create it.
  const [missing, setMissing] = useState<string | null>(null);
  const [historyOpen, setHistoryOpen] = useState(false);
  const [reminding, setReminding] = useState(false);
  const openLink = async (target: string) => {
    const n = resolveLink(nodesRef.current, target);
    if (n) {
      if (timer.current) await saveRef.current();
      onOpen(n.id);
    } else if (/\.(?!md$)[a-z0-9]{1,5}$/i.test(target.split("|")[0].trim()))
      api.openNoteFile(target.split("|")[0].trim()).catch(fail);
    else setMissing(linkTitle(target));
  };

  // Save unsaved edits when switching to another note or page and when the window loses focus.
  useEffect(() => {
    const flush = () => {
      if (timer.current) void saveRef.current();
    };
    window.addEventListener("blur", flush);
    return () => {
      window.removeEventListener("blur", flush);
      flush();
    };
  }, []);

  // External changes (another app in the .md folder, updated links): with nothing unsaved, just take them;
  // with unsaved edits, ask the user and never overwrite silently.
  const applyDisk = useCallback((disk: { title: string; body: string }) => {
    const ed = editorRef.current;
    if (!ed) return;
    const parts = splitFrontmatter(disk.body);
    ed.commands.setContent(attToUrl(parts.body, fileUrl), { contentType: "markdown", emitUpdate: false });
    setFront(parts.front);
    frontRef.current = parts.front;
    setTitle(disk.title);
    titleRef.current = savedTitle.current = disk.title;
    base.current = disk;
    if (timer.current) clearTimeout(timer.current);
    timer.current = null;
    setState("saved");
    setConflict(null);
  }, []);
  useEffect(() => {
    if (!refresh) return;
    let live = true;
    api
      .note(id)
      .then((n) => {
        if (!live) return;
        const disk = { title: n.title, body: n.body };
        const what = diskChange(disk, base.current, inFlight.current, !!timer.current || state !== "saved");
        if (what === "conflict") setConflict(disk);
        else if (what === "apply") applyDisk(disk);
      })
      .catch(() => {});
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- only on a new refresh signal
  }, [refresh, id]);

  // Title changed: links to this note in other notes are updated to the new title (once editing the title finishes).
  const relink = async () => {
    const old = titleAtFocus.current;
    if (titleRef.current.trim() === old.trim()) return;
    await saveRef.current();
    titleAtFocus.current = savedTitle.current;
    api
      .relinkNote(id, old)
      .then((k) => {
        if (k > 0) toast(t("notes.relinked", { n: k }));
      })
      .catch(fail);
  };

  // Banner: stored in the `banner` and `banner_y` properties (like the Banners plugin for Obsidian).
  const banner = fmGet(front, "banner");
  const bannerY = Math.min(1, Math.max(0, Number(fmGet(front, "banner_y") || 0.5)));
  const changeFront = (next: string) => {
    setFront(next);
    frontRef.current = next;
    schedule();
  };
  const chooseBanner = async () => {
    const [f] = await pickFiles("image/*", false);
    if (!f) return;
    try {
      const md = await api.putNoteMedia(new Uint8Array(await f.arrayBuffer()), {
        name: f.name || "банер.png",
        mime: f.type,
        note: id,
        day: today(),
      });
      const v = bannerValue(md);
      if (v) changeFront(fmSet(fmSet(frontRef.current, "banner", v), "banner_y", "0.5"));
    } catch (e) {
      fail(e);
    }
  };

  if (!node || !editor) return null;
  const path = ancestors(nodes, id);
  return (
    <div className="note-editor">
      <div className="row note-crumbs small muted">
        {path.map((p) => (
          <button key={p.id} className="crumb" onClick={() => onOpen(p.id)}>
            {p.title}
          </button>
        ))}
        <span className="grow" />
        <span aria-live="polite">
          {state === "saving" ? t("rep.saving") : state === "dirty" ? t("notes.unsaved") : t("notes.saved")}
        </span>
        {!banner && (
          <button className="btn sm ghost" onClick={() => void chooseBanner()}>
            <Icon name="image" size={15} />
            {t("notes.bannerAdd")}
          </button>
        )}
        <button className="btn sm ghost" onClick={() => setReminding(true)}>
          <Icon name="bell" size={15} />
          {t("notes.remind")}
        </button>
        <button
          className="btn sm ghost note-history-btn"
          onClick={() => {
            if (timer.current) void saveRef.current();
            setHistoryOpen(true);
          }}
        >
          <Icon name="history" size={15} />
          {t("notes.history")}
        </button>
        <button
          className="icon-btn sm"
          aria-pressed={node.favorite}
          title={node.favorite ? t("notes.unfav") : t("notes.fav")}
          aria-label={node.favorite ? t("notes.unfav") : t("notes.fav")}
          onClick={() => onFavorite(node)}
        >
          <Icon name="star" size={15} />
        </button>
      </div>
      {conflict && (
        <div className="note-conflict row" role="alert">
          <span className="grow">{t("notes.conflict")}</span>
          <button
            className="btn sm"
            onClick={() => {
              setConflict(null);
              void saveRef.current();
            }}
          >
            {t("notes.keepMine")}
          </button>
          <button className="btn sm" onClick={() => applyDisk(conflict)}>
            {t("notes.takeDisk")}
          </button>
        </div>
      )}
      {banner && (
        <Banner
          src={bannerUrl(banner)}
          y={bannerY}
          onMove={(y) => changeFront(fmSet(front, "banner_y", String(Math.round(y * 100) / 100)))}
          onChange={() => void chooseBanner()}
          onRemove={() => changeFront(fmSet(fmSet(front, "banner", null), "banner_y", null))}
        />
      )}
      <div className="row note-head">
        <button
          className="note-icon-btn"
          title={t("notes.icon")}
          aria-label={t("notes.icon")}
          onClick={() => onIcon(node)}
        >
          <NoteIcon icon={node.icon} kind={node.kind} size={30} />
        </button>
        <input
          className="note-title-input grow"
          value={title}
          placeholder={t("notes.untitled")}
          aria-label={t("notes.title")}
          maxLength={200}
          ref={(el) => {
            if (el && fresh) {
              el.focus();
              el.select();
              onFreshUsed?.();
            }
          }}
          onFocus={() => {
            titleAtFocus.current = savedTitle.current;
          }}
          onBlur={() => void relink()}
          onChange={(e) => {
            setTitle(e.target.value);
            titleRef.current = e.target.value;
            schedule();
          }}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              editor.commands.focus("start");
            }
          }}
        />
      </div>
      <div className="raised note-toolbar row">
        <EditorToolbar editor={editor} onFile={() => void pickFiles("*/*", true).then((f) => upload(f))} />
        <span className="grow" />
        {uploading > 0 && (
          <span className="muted small" style={{ paddingInlineEnd: 10 }}>
            {t("notes.uploading")}
          </span>
        )}
      </div>
      <div
        className="note-scroll"
        onClick={(e) => {
          if (e.target === e.currentTarget) editor.commands.focus("end");
        }}
      >
        <EditorContent editor={editor} />
        <Backlinks id={id} refresh={refresh} onOpen={onOpen} />
      </div>
      {suggest && (choices.length > 0 || canCreate) && (
        <div
          className="popover raised link-suggest"
          role="listbox"
          aria-label={t("notes.linkTo")}
          style={{
            position: "fixed",
            left: Math.min(suggest.x, window.innerWidth - 340),
            top: Math.min(suggest.y + 6, window.innerHeight - 320),
          }}
        >
          {choices.map((n, i) => (
            <button
              key={n.id}
              role="option"
              aria-selected={i === suggest.cur}
              className={`note-hit${i === suggest.cur ? " cur" : ""}`}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => void choose(i)}
            >
              <span className="row" style={{ gap: 8 }}>
                <NoteIcon icon={n.icon} kind={n.kind} size={16} />
                <b className="note-title">{n.title}</b>
              </span>
              {ancestors(nodes, n.id).length > 0 && (
                <span className="muted small note-path">
                  {ancestors(nodes, n.id)
                    .map((a) => a.title)
                    .join(" / ")}
                </span>
              )}
            </button>
          ))}
          {canCreate && (
            <button
              role="option"
              aria-selected={suggest.cur === choices.length}
              className={`note-hit${suggest.cur === choices.length ? " cur" : ""}`}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => void choose(choices.length)}
            >
              <span className="row" style={{ gap: 8 }}>
                <Icon name="plus" size={16} />
                {t("notes.linkCreate", { title: suggest.query.trim() })}
              </span>
            </button>
          )}
        </div>
      )}
      {historyOpen && (
        <NoteHistory
          id={id}
          onClose={() => setHistoryOpen(false)}
          onRestored={(n) => {
            setHistoryOpen(false);
            toast(t("notes.restored"));
            api
              .note(id)
              .then((x) => applyDisk({ title: n.title, body: x.body }))
              .catch(fail);
            onSaved(true);
          }}
        />
      )}
      {reminding && (
        <EventDialog
          initialTitle={title}
          initialDay={today()}
          noteId={id}
          onClose={() => setReminding(false)}
          onSaved={() => setReminding(false)}
        />
      )}
      {missing !== null && (
        <Confirm
          text={t("notes.linkMissing", { title: missing })}
          yesLabel={t("notes.linkCreateYes")}
          onNo={() => setMissing(null)}
          onYes={() => {
            const title = missing;
            setMissing(null);
            void onCreateLinked(title).then((nid) => {
              if (nid) onOpen(nid);
            });
          }}
        />
      )}
    </div>
  );
}

/** Note version history: list on the left, preview on the right, "Restore" (the current text stays in history). */
function NoteHistory({
  id,
  onClose,
  onRestored,
}: {
  id: string;
  onClose: () => void;
  onRestored: (n: NoteNode) => void;
}) {
  const t = useT();
  const { fail } = useApp();
  const [versions, setVersions] = useState<NoteVersion[] | null>(null);
  const [sel, setSel] = useState<NoteVersion | null>(null);
  const [confirm, setConfirm] = useState(false);
  useEffect(() => {
    api
      .noteVersions(id)
      .then((v) => {
        setVersions(v);
        setSel(v[0] ?? null);
      })
      .catch(fail);
  }, [id, fail]);
  const html = useMemo(() => (sel ? renderMarkdown(attToUrl(splitFrontmatter(sel.body).body, fileUrl)) : ""), [sel]);
  return (
    <Modal
      title={t("notes.history")}
      onClose={onClose}
      wide
      footer={
        sel ? (
          <button className="btn primary" onClick={() => setConfirm(true)}>
            <Icon name="history" size={16} />
            {t("notes.restoreVersion")}
          </button>
        ) : undefined
      }
    >
      {versions && versions.length === 0 ? (
        <p className="muted">{t("notes.noHistory")}</p>
      ) : (
        <div className="note-history">
          <div className="stack" style={{ gap: 4, overflow: "auto", maxHeight: 420 }}>
            {(versions ?? []).map((v) => (
              <button
                key={v.savedAt}
                className="menu-item"
                aria-pressed={sel?.savedAt === v.savedAt}
                onClick={() => setSel(v)}
              >
                <span className="stack" style={{ gap: 0, alignItems: "flex-start" }}>
                  <span className="tabular">{new Date(v.savedAt).toLocaleString()}</span>
                  <span className="muted small">{v.title}</span>
                </span>
              </button>
            ))}
          </div>
          <div className="content-card md" style={{ padding: "12px 16px", overflow: "auto", maxHeight: 420 }}>
            {sel && <h3 style={{ marginTop: 0 }}>{sel.title}</h3>}
            <div dangerouslySetInnerHTML={{ __html: html }} />
          </div>
        </div>
      )}
      {confirm && sel && (
        <Confirm
          text={t("notes.restoreConfirm", { date: new Date(sel.savedAt).toLocaleString() })}
          onNo={() => setConfirm(false)}
          onYes={() =>
            api
              .restoreNoteVersion(id, sel.savedAt)
              .then((n) => {
                setConfirm(false);
                onRestored(n);
              })
              .catch(fail)
          }
        />
      )}
    </Modal>
  );
}

/** New note from a template: list of notes from the templates folder. */
function TemplateDialog({
  nodes,
  folderId,
  onPick,
  onCreateFolder,
  onClose,
}: {
  nodes: NoteNode[];
  folderId: string | null;
  onPick: (n: NoteNode) => void;
  onCreateFolder: () => void;
  onClose: () => void;
}) {
  const t = useT();
  const list = folderId ? templateNotes(nodes, folderId) : [];
  return (
    <Modal title={t("notes.fromTemplate")} onClose={onClose}>
      {list.length === 0 ? (
        <div className="stack">
          <p className="muted" style={{ margin: 0 }}>
            {t("notes.noTemplates")}
          </p>
          {!folderId && (
            <button className="btn" onClick={onCreateFolder}>
              <Icon name="folderPlus" size={16} />
              {t("notes.createTemplates")}
            </button>
          )}
        </div>
      ) : (
        <div className="stack" style={{ gap: 4 }}>
          {list.map((n) => (
            <button key={n.id} className="menu-item" onClick={() => onPick(n)}>
              <span className="row" style={{ gap: 10 }}>
                <NoteIcon icon={n.icon} kind={n.kind} size={17} />
                {applyTemplate(n.title, n.title, new Date())}
              </span>
            </button>
          ))}
        </div>
      )}
      <p className="muted small" style={{ marginBottom: 0 }}>
        {t("notes.templateHint")}
      </p>
    </Modal>
  );
}

/** "Linked here": notes with a `[[link]]` to this one. */
function Backlinks({ id, refresh, onOpen }: { id: string; refresh: number; onOpen: (id: string) => void }) {
  const t = useT();
  const [hits, setHits] = useState<NoteHit[] | null>(null);
  useEffect(() => {
    let live = true;
    api
      .backlinks(id)
      .then((h) => {
        if (live) setHits(h);
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [id, refresh]);
  if (!hits || hits.length === 0) return null;
  return (
    <section className="backlinks" aria-label={t("notes.backlinks")}>
      <h3 className="small muted">
        {t("notes.backlinks")} · {hits.length}
      </h3>
      {hits.map((h) => (
        <button key={h.id} className="note-hit" onClick={() => onOpen(h.id)}>
          <span className="row" style={{ gap: 8 }}>
            <NoteIcon icon={h.icon} kind={h.kind} size={16} />
            <b className="note-title">{h.title}</b>
          </span>
          {h.snippet && <span className="small note-snippet">{plainSnippet(snippetFromWord(h.snippet))}</span>}
        </button>
      ))}
    </section>
  );
}

export default function Notes() {
  const t = useT();
  const { rev, bump, fail, toast, openNote, setOpenNote, settings, setSetting, setPage } = useApp();
  const [view, setView] = useState<NotesView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [menu, setMenu] = useState<Menu | null>(null);
  const [renaming, setRenaming] = useState<string | null>(null);
  const [drop, setDrop] = useState<{ id: string; pos: DropPos } | null>(null);
  const [picking, setPicking] = useState<NoteNode | null>(null);
  const [moving, setMoving] = useState<NoteNode | null>(null);
  const [trashOpen, setTrashOpen] = useState(false);
  const [trashing, setTrashing] = useState<NoteNode | null>(null);
  /** "From template": where to put the new note (folder), or null when the dialog is closed. */
  const [templating, setTemplating] = useState<{ parent: string | null } | null>(null);

  /** Signals the open editor to reread the note: it may have changed externally. */
  const [refresh, setRefresh] = useState(0);
  const [searchPreset, setSearchPreset] = useState({ q: "", tick: 0 });
  const inboxTitle = t("notes.inboxFolder");
  const load = useCallback(() => {
    // "Inbox": whatever is dropped into the folder is imported into notes as soon as the page or window opens.
    api
      .inboxTake(inboxTitle)
      .then((n) => {
        if (n > 0) toast(t("notes.inboxTaken", { n }));
      })
      .catch(() => undefined)
      .finally(() =>
        api
          .notes()
          .then((v) => {
            setView(v);
            setError(null);
          })
          .catch((e) => setError(errorMessage(e))),
      );
  }, [inboxTitle, toast, t]);
  const reload = useCallback(() => {
    load();
    setRefresh((r) => r + 1);
  }, [load]);
  useEffect(load, [load, rev.notes]);
  // Back in the window: pick up changes made in the notes folder by other apps.
  useEffect(() => {
    window.addEventListener("focus", reload);
    return () => window.removeEventListener("focus", reload);
  }, [reload]);

  const nodes = useMemo(() => view?.nodes ?? [], [view]);
  const live = useMemo(() => nodes.filter((n) => n.deletedAt === null), [nodes]);
  const kids = useMemo(() => childrenMap(nodes), [nodes]);
  const expanded = useMemo(
    () => new Set(Array.isArray(settings.notesExpanded) ? (settings.notesExpanded as string[]) : []),
    [settings.notesExpanded],
  );
  const stored = typeof settings.notesOpen === "string" ? settings.notesOpen : null;
  const selected = [openNote, stored].find((id) => id && live.some((n) => n.id === id)) ?? null;
  // Phone: either the notes tree or the open note with a "Back" button. The last opened note does not reopen
  // by itself on a phone; the list is shown first.
  const narrow = useNarrow();
  const phoneOpen = narrow && openNote !== null && live.some((n) => n.id === openNote);
  // Count top-level trash items (a folder with notes is one), not the nested ones.
  const trashCount = useMemo(() => trashRoots(nodes).length, [nodes]);
  const [fresh, setFresh] = useState<string | null>(null);

  const setExpanded = useCallback((next: Set<string>) => void setSetting("notesExpanded", [...next]), [setSetting]);
  const toggle = useCallback(
    (id: string, open?: boolean) => {
      const next = new Set(expanded);
      if (open ?? !next.has(id)) next.add(id);
      else next.delete(id);
      setExpanded(next);
    },
    [expanded, setExpanded],
  );
  const select = useCallback(
    (id: string) => {
      setOpenNote(id);
      void setSetting("notesOpen", id);
      const up = ancestors(nodes, id)
        .map((n) => n.id)
        .filter((x) => !expanded.has(x));
      if (up.length) setExpanded(new Set([...expanded, ...up]));
    },
    [nodes, expanded, setExpanded, setOpenNote, setSetting],
  );

  const create = useCallback(
    async (parent: string | null, kind: NodeKind) => {
      try {
        const n = await api.createNote(
          parent,
          kind,
          kind === "folder" ? t("notes.newFolderTitle") : t("notes.untitled"),
        );
        if (parent) setExpanded(new Set([...expanded, parent]));
        await api.notes().then(setView);
        if (kind === "folder") setRenaming(n.id);
        else {
          setFresh(n.id);
          select(n.id);
        }
      } catch (e) {
        fail(e);
      }
    },
    [t, expanded, setExpanded, select, fail],
  );

  const rename = useCallback(
    (id: string | null, title?: string) => {
      const target = renaming;
      setRenaming(id);
      const n = live.find((x) => x.id === target);
      if (!n || title === undefined || !title.trim() || title.trim() === n.title) return;
      api
        .note(n.id)
        .then((full) => api.saveNote(n.id, title, full.body))
        .then(() => api.relinkNote(n.id, n.title))
        .then((k) => {
          if (k > 0) toast(t("notes.relinked", { n: k }));
          reload();
        })
        .catch(fail);
    },
    [renaming, live, reload, fail, toast, t],
  );

  // Link to a missing note: create it next to the current one.
  const createLinked = useCallback(
    async (title: string): Promise<string | null> => {
      try {
        const cur = live.find((n) => n.id === selected);
        const n = await api.createNote(cur?.parentId ?? null, "note", title);
        await api.notes().then(setView);
        return n.id;
      } catch (e) {
        fail(e);
        return null;
      }
    },
    [live, selected, fail],
  );

  const move = useCallback(
    (dragId: string, targetId: string, pos: DropPos) => {
      const to = moveTarget(nodes, dragId, targetId, pos);
      if (!to) return;
      api
        .moveNote(dragId, to.parent, to.index)
        .then(() => {
          if (to.parent) setExpanded(new Set([...expanded, to.parent]));
          load();
        })
        .catch(fail);
    },
    [nodes, expanded, setExpanded, load, fail],
  );

  const setIcon = (n: NoteNode, icon: string) =>
    api
      .noteIcon(n.id, icon)
      .then(() => {
        setPicking(null);
        load();
      })
      .catch(fail);
  const favorite = (n: NoteNode) => api.noteFavorite(n.id, !n.favorite).then(load).catch(fail);

  // Templates: the "Templates" folder; a new note is a copy with date, time and title substituted.
  const tplFolder = templatesFolder(nodes, settings.notesTemplates);
  const ensureTemplates = async (): Promise<string> => {
    if (tplFolder) return tplFolder.id;
    const f = await api.createNote(null, "folder", t("notes.templatesFolder"));
    void setSetting("notesTemplates", f.id);
    await api.notes().then(setView);
    return f.id;
  };
  const fromTemplate = async (tpl: NoteNode, parent: string | null) => {
    try {
      const full = await api.note(tpl.id);
      const now = new Date();
      const title = uniqueTitle(
        applyTemplate(tpl.title, tpl.title, now),
        live.map((x) => x.title),
        now,
      );
      const n = await api.createNote(parent, "note", title, applyTemplate(full.body, title, now));
      if (tpl.icon) await api.noteIcon(n.id, tpl.icon);
      setTemplating(null);
      await api.notes().then(setView);
      select(n.id);
    } catch (e) {
      fail(e);
    }
  };
  const saveAsTemplate = async (n: NoteNode) => {
    try {
      const folder = await ensureTemplates();
      const full = await api.note(n.id);
      const c = await api.createNote(folder, "note", n.title, full.body);
      if (n.icon) await api.noteIcon(c.id, n.icon);
      toast(t("notes.savedAsTemplate"));
      load();
    } catch (e) {
      fail(e);
    }
  };

  // Import and export.
  const [exportAsk, setExportAsk] = useState(false);
  const importInto = async (parent: string | null) => {
    const dir = await openDialog({ directory: true, multiple: false });
    if (typeof dir !== "string") return;
    try {
      const n = await api.importNotes(dir, parent, t("notes.importFolder", { date: new Date().toLocaleDateString() }));
      toast(t("notes.imported", { n }));
      if (parent) setExpanded(new Set([...expanded, parent]));
      load();
    } catch (e) {
      fail(e);
    }
  };
  const exportAll = async () => {
    setExportAsk(false);
    const dir = await openDialog({ directory: true, multiple: false });
    if (typeof dir !== "string") return;
    try {
      toast(t("notes.exported", { path: await api.exportNotes(dir) }));
    } catch (e) {
      fail(e);
    }
  };
  const isDb = view?.storage.mode === "db";
  const moreItems = [
    { label: t("notes.import"), icon: "download" as const, run: () => void importInto(null) },
    { label: t("notes.export"), icon: "external" as const, run: () => setExportAsk(true) },
    ...(isDb ? [{ label: t("notes.openInbox"), icon: "folder" as const, run: () => api.openInbox().catch(fail) }] : []),
  ];

  const menuItems = (n: NoteNode | null) =>
    n === null
      ? [
          { label: t("notes.newNote"), icon: "filePlus" as const, run: () => void create(null, "note") },
          { label: t("notes.newFolder"), icon: "folderPlus" as const, run: () => void create(null, "folder") },
          "sep" as const,
          ...moreItems,
        ]
      : [
          { label: t("notes.newNoteIn"), icon: "filePlus" as const, run: () => void create(n.id, "note") },
          { label: t("notes.newFolderIn"), icon: "folderPlus" as const, run: () => void create(n.id, "folder") },
          { label: t("notes.fromTemplate"), icon: "copy" as const, run: () => setTemplating({ parent: n.id }) },
          { label: t("notes.importHere"), icon: "download" as const, run: () => void importInto(n.id) },
          "sep" as const,
          { label: t("notes.rename"), icon: "edit" as const, run: () => setRenaming(n.id) },
          { label: t("notes.icon"), icon: "smile" as const, run: () => setPicking(n) },
          { label: n.favorite ? t("notes.unfav") : t("notes.fav"), icon: "star" as const, run: () => void favorite(n) },
          { label: t("notes.move"), icon: "move" as const, run: () => setMoving(n) },
          {
            label: t("notes.duplicate"),
            icon: "copy" as const,
            run: () => api.duplicateNote(n.id).then(load).catch(fail),
          },
          ...(n.kind === "note" && !(tplFolder && isWithin(nodes, n.id, tplFolder.id))
            ? [{ label: t("notes.saveAsTemplate"), icon: "filePlus" as const, run: () => void saveAsTemplate(n) }]
            : []),
          "sep" as const,
          { label: t("notes.toTrash"), icon: "trash" as const, danger: true, run: () => setTrashing(n) },
        ];

  const tree: Tree = {
    nodes,
    kids,
    selected,
    expanded,
    renaming,
    drop,
    select,
    toggle,
    openMenu: setMenu,
    rename,
    setDrop,
    move,
  };
  const favs = live.filter((n) => n.favorite);
  const roots = kids.get("") ?? [];

  return (
    <>
      <TopBar title={t("nav.notes")}>
        {narrow && phoneOpen && (
          <button className="btn sm" data-back style={{ marginInlineEnd: "auto" }} onClick={() => setOpenNote(null)}>
            <Icon name="chevronLeft" size={16} />
            {t("common.back")}
          </button>
        )}
        {!narrow && (
          <button className="btn sm" onClick={() => void create(null, "folder")}>
            <Icon name="folderPlus" size={16} />
            {t("notes.newFolder")}
          </button>
        )}
        {!narrow && (
          <button
            className="btn sm notes-tpl-btn"
            onClick={() =>
              setTemplating({
                parent:
                  live.find((n) => n.id === selected)?.kind === "folder"
                    ? selected
                    : (live.find((n) => n.id === selected)?.parentId ?? null),
              })
            }
          >
            <Icon name="copy" size={16} />
            {t("notes.fromTemplate")}
          </button>
        )}
        <button
          className="btn primary sm"
          onClick={() =>
            void create(selected && live.find((n) => n.id === selected)?.kind === "folder" ? selected : null, "note")
          }
        >
          <Icon name="plus" size={16} />
          {t("notes.newNote")}
        </button>
        <button
          className="icon-btn notes-more-btn"
          title={t("notes.more")}
          aria-label={t("notes.more")}
          onClick={(e) => {
            const r = e.currentTarget.getBoundingClientRect();
            setMenu({ node: null, x: r.right - 240, y: r.bottom + 4 });
          }}
        >
          <Icon name="more" size={18} />
        </button>
      </TopBar>
      {error ? (
        <div className="page">
          <div className="content-card stack" style={{ padding: 20, maxWidth: 560 }}>
            <b>{t("notes.unavailable")}</b>
            <p className="muted">{error}</p>
            <div className="row">
              <button className="btn" onClick={load}>
                {t("notes.retry")}
              </button>
              <button className="btn" onClick={() => setPage("settings")}>
                {t("nav.settings")}
              </button>
            </div>
          </div>
        </div>
      ) : (
        <div className="notes-body">
          <aside className="notes-side" aria-label={t("nav.notes")} hidden={phoneOpen}>
            <Search onOpen={select} focusTick={rev.notesSearch} preset={searchPreset} />
            <TreeCtx.Provider value={tree}>
              <div
                className="notes-tree"
                onContextMenu={(e) => {
                  e.preventDefault();
                  setMenu({ node: null, x: e.clientX, y: e.clientY });
                }}
                onDragOver={(e) => {
                  if (e.target === e.currentTarget && e.dataTransfer.types.includes("text/x-note")) e.preventDefault();
                }}
                onDrop={(e) => {
                  if (e.target !== e.currentTarget) return;
                  const id = e.dataTransfer.getData("text/x-note");
                  if (id) api.moveNote(id, null, roots.length).then(load).catch(fail);
                }}
              >
                {favs.length > 0 && (
                  <>
                    <div className="notes-section small muted">{t("notes.favorites")}</div>
                    <ul className="notes-list">
                      {favs.map((n) => (
                        <li key={n.id}>
                          <div
                            className={`note-row${selected === n.id ? " active" : ""}`}
                            style={{ paddingInlineStart: 28 }}
                            onClick={() => select(n.id)}
                            onContextMenu={(e) => {
                              e.preventDefault();
                              e.stopPropagation();
                              setMenu({ node: n, x: e.clientX, y: e.clientY });
                            }}
                          >
                            <NoteIcon icon={n.icon} kind={n.kind} size={17} />
                            <span className="note-title">{n.title}</span>
                          </div>
                        </li>
                      ))}
                    </ul>
                    <div className="notes-section small muted">{t("notes.all")}</div>
                  </>
                )}
                {view && roots.length === 0 ? (
                  <div className="empty small muted" style={{ padding: 16 }}>
                    {t("notes.empty")}
                  </div>
                ) : (
                  <ul className="notes-list" role="tree" aria-label={t("notes.all")}>
                    {roots.map((n) => (
                      <Row key={n.id} node={n} depth={0} />
                    ))}
                  </ul>
                )}
              </div>
            </TreeCtx.Provider>
            <button className="menu-item notes-trash" onClick={() => setTrashOpen(true)}>
              <span className="row" style={{ gap: 10 }}>
                <Icon name="trash" size={16} />
                {t("notes.trash")}
              </span>
              {trashCount > 0 && <span className="badge">{trashCount}</span>}
            </button>
          </aside>
          <section className="notes-main" hidden={narrow && !phoneOpen}>
            {selected ? (
              <NoteEditor
                key={selected}
                id={selected}
                nodes={nodes}
                onSaved={(changed) => {
                  if (changed) load();
                }}
                onOpen={select}
                onIcon={setPicking}
                onFavorite={(n) => void favorite(n)}
                onCreateLinked={createLinked}
                refresh={refresh}
                fresh={fresh === selected}
                onFreshUsed={() => setFresh(null)}
                onTag={(tag) => setSearchPreset((p) => ({ q: `#${tag}`, tick: p.tick + 1 }))}
              />
            ) : (
              <div className="empty notes-empty">
                <Icon name="notes" size={42} />
                <p className="muted">{t("notes.pick")}</p>
                <button className="btn primary" onClick={() => void create(null, "note")}>
                  <Icon name="plus" size={16} />
                  {t("notes.newNote")}
                </button>
              </div>
            )}
          </section>
        </div>
      )}
      {menu && <ActionMenu menu={menu} onClose={() => setMenu(null)} items={menuItems(menu.node)} />}
      {picking && (
        <IconPicker value={picking.icon} onClose={() => setPicking(null)} onPick={(i) => void setIcon(picking, i)} />
      )}
      {moving && (
        <MoveDialog
          node={moving}
          nodes={nodes}
          onClose={() => setMoving(null)}
          onMove={(parent) => {
            const index = (kids.get(parent ?? "") ?? []).length;
            api
              .moveNote(moving.id, parent, index)
              .then(() => {
                setMoving(null);
                if (parent) setExpanded(new Set([...expanded, parent]));
                load();
              })
              .catch(fail);
          }}
        />
      )}
      {exportAsk && (
        <Confirm
          text={t("notes.exportWarn")}
          yesLabel={t("notes.export")}
          onNo={() => setExportAsk(false)}
          onYes={() => void exportAll()}
        />
      )}
      {templating && (
        <TemplateDialog
          nodes={nodes}
          folderId={tplFolder?.id ?? null}
          onClose={() => setTemplating(null)}
          onPick={(tpl) => void fromTemplate(tpl, templating.parent)}
          onCreateFolder={() => void ensureTemplates()}
        />
      )}
      {trashOpen && <TrashDialog nodes={nodes} onClose={() => setTrashOpen(false)} onChanged={load} />}
      {trashing && (
        <Confirm
          danger
          text={t("notes.trashConfirm", { title: trashing.title })}
          yesLabel={t("notes.toTrash")}
          onNo={() => setTrashing(null)}
          onYes={() =>
            api
              .trashNote(trashing.id)
              .then(() => {
                setTrashing(null);
                if (selected && isWithin(nodes, selected, trashing.id)) setOpenNote(null);
                const id = trashing.id;
                toast(t("notes.trashed"), "info", {
                  label: t("common.undo"),
                  run: () => {
                    api
                      .restoreNote(id)
                      .then(() => bump("notes"))
                      .catch(fail);
                  },
                });
                bump("notes");
              })
              .catch(fail)
          }
        />
      )}
    </>
  );
}
