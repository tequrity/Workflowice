// Daily report: a view for copy-paste, "Show details", a WYSIWYG editor, version history, export to .md.
import { EditorContent, useEditor, type Editor } from "@tiptap/react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, fileUrl, saveExportOnPhone, shareOnPhone, type ReportVersion } from "../api";
import { letterKey } from "../lib/letterKey";
import { isAndroid, useNarrow } from "../lib/platform";
import { EditorToolbar as Toolbar } from "../components/EditorToolbar";
import { Icon } from "../components/Icon";
import { Confirm, Modal } from "../components/ui";
import { localeOf, useLang, useT } from "../i18n";
import { TopBar, useReportTabName } from "../layout/Shell";
import { formatDay } from "../lib/dates";
import { shrinkImage } from "../lib/images";
import { attToUrl, renderReport, urlToAtt } from "../lib/markdown";
import { reportExtensions } from "../lib/reportEditor";
import { attachToggles, type ReportNode } from "../lib/reportTree";
import { useApp } from "../state/app";

const AUTOSAVE_MS = 1500;

/** Copy buttons for code blocks in the view. */
function useCodeCopyButtons(
  root: React.RefObject<HTMLDivElement | null>,
  html: string,
  label: string,
  onCopied: () => void,
) {
  useEffect(() => {
    const el = root.current;
    if (!el) return;
    el.querySelectorAll("pre").forEach((pre) => {
      if (pre.querySelector(".copy-code")) return;
      const b = document.createElement("button");
      b.className = "btn sm copy-code";
      b.textContent = label;
      b.style.cssText = "position:absolute;top:6px;right:6px";
      b.onclick = () =>
        navigator.clipboard.writeText(pre.querySelector("code")?.textContent ?? pre.textContent ?? "").then(onCopied);
      pre.appendChild(b);
    });
  }, [root, html, label, onCopied]);
}

/**
 * Insert an image at `pos` (or right after the selection), never replacing the selection: otherwise a selected image
 * would be silently replaced by the new one. Returns the position after the insert so the next image follows it.
 */
export function insertImageAt(ed: Editor, src: string, alt: string, pos?: number): number {
  const at = Math.min(pos ?? ed.state.selection.to, ed.state.doc.content.size);
  const before = ed.state.doc.content.size;
  ed.chain().focus().insertContentAt(at, { type: "image", attrs: { src, alt } }).run();
  return at + (ed.state.doc.content.size - before);
}

function ReportEditor({ day, initial, onSaved }: { day: string; initial: string; onSaved: (at: number) => void }) {
  const t = useT();
  const { fail } = useApp();
  const [saving, setSaving] = useState(false);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const editorRef = useRef<Editor | null>(null);
  // What the editor last saw (loaded or saved): title changes are compared against this, not the current report.
  const base = useRef(initial);

  const save = useCallback(async () => {
    const ed = editorRef.current;
    if (!ed) return;
    if (timer.current) clearTimeout(timer.current);
    timer.current = null;
    setSaving(true);
    try {
      const md = urlToAtt(ed.getMarkdown(), fileUrl);
      const r = await api.saveReport(day, md, base.current);
      base.current = r.content;
      onSaved(r.updatedAt ?? Date.now());
    } catch (e) {
      fail(e);
    } finally {
      setSaving(false);
    }
  }, [day, fail, onSaved]);

  const insertImages = useCallback(
    async (files: File[], pos?: number) => {
      const ed = editorRef.current;
      for (const f of files.filter((x) => x.type.startsWith("image/"))) {
        try {
          const { bytes, mime } = await shrinkImage(f);
          const a = await api.putFile(bytes, { name: f.name || `image-${Date.now()}.jpg`, mime, kind: "image", day });
          if (ed) pos = insertImageAt(ed, fileUrl(a.id), a.name, pos);
        } catch (e) {
          fail(e);
        }
      }
    },
    [day, fail],
  );

  const editor = useEditor({
    extensions: reportExtensions,
    content: attToUrl(initial, fileUrl),
    contentType: "markdown",
    editorProps: {
      attributes: { class: "md", style: "outline:none;min-height:50vh;padding:4px 2px" },
      handlePaste: (_view, event) => {
        const files = [...(event.clipboardData?.files ?? [])];
        if (!files.some((f) => f.type.startsWith("image/"))) return false;
        void insertImages(files);
        return true;
      },
      handleDrop: (view, event) => {
        const e = event as DragEvent;
        const files = [...(e.dataTransfer?.files ?? [])];
        if (!files.length) return false;
        e.preventDefault();
        // Insert where it was dropped, not at the cursor.
        void insertImages(files, view.posAtCoords({ left: e.clientX, top: e.clientY })?.pos);
        return true;
      },
    },
    onUpdate: () => {
      if (timer.current) clearTimeout(timer.current);
      timer.current = setTimeout(() => void save(), AUTOSAVE_MS);
    },
  });
  useEffect(() => {
    editorRef.current = editor;
  }, [editor]);

  // Save unsaved changes when leaving the editor.
  useEffect(
    () => () => {
      if (timer.current) void save();
    },
    [save],
  );

  // Ctrl+S saves now.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && letterKey(e) === "s") {
        e.preventDefault();
        void save();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [save]);

  if (!editor) return null;
  return (
    <div className="stack">
      <div
        className="raised row"
        style={{ position: "sticky", top: 0, zIndex: 2, justifyContent: "space-between", padding: "0 10px 0 0" }}
      >
        <Toolbar
          editor={editor}
          onImage={() => {
            const input = document.createElement("input");
            input.type = "file";
            input.accept = "image/*";
            input.onchange = () => input.files && void insertImages([...input.files]);
            input.click();
          }}
        />
        <span className="muted small">{saving ? t("rep.saving") : ""}</span>
      </div>
      <div className="content-card" style={{ padding: "16px 20px" }}>
        <EditorContent editor={editor} />
      </div>
    </div>
  );
}

function History({ day, onClose, onRestored }: { day: string; onClose: () => void; onRestored: () => void }) {
  const t = useT();
  const { fail } = useApp();
  const [versions, setVersions] = useState<ReportVersion[]>([]);
  const [sel, setSel] = useState<ReportVersion | null>(null);
  const [confirm, setConfirm] = useState(false);
  useEffect(() => {
    api
      .reportVersions(day)
      .then((v) => {
        setVersions(v);
        setSel(v[0] ?? null);
      })
      .catch(fail);
  }, [day, fail]);
  const html = useMemo(() => (sel ? renderReport(attToUrl(sel.content, fileUrl)) : ""), [sel]);
  return (
    <Modal
      title={t("rep.history")}
      onClose={onClose}
      wide
      footer={
        sel ? (
          <button className="btn primary" onClick={() => setConfirm(true)}>
            <Icon name="history" size={16} />
            {t("rep.restore")}
          </button>
        ) : undefined
      }
    >
      {versions.length === 0 ? (
        <p className="muted">{t("rep.noHistory")}</p>
      ) : (
        <div style={{ display: "grid", gridTemplateColumns: "200px minmax(0,1fr)", gap: 14, minHeight: 300 }}>
          <div className="stack" style={{ gap: 4, overflow: "auto", maxHeight: 420 }}>
            {versions.map((v) => (
              <button
                key={v.id}
                className="menu-item"
                aria-pressed={sel?.id === v.id}
                style={sel?.id === v.id ? { boxShadow: "var(--sh-in)", color: "var(--accent)" } : undefined}
                onClick={() => setSel(v)}
              >
                <span className="tabular">{new Date(v.savedAt).toLocaleString()}</span>
              </button>
            ))}
          </div>
          <div
            className="content-card md"
            style={{ padding: "12px 16px", overflow: "auto", maxHeight: 420 }}
            dangerouslySetInnerHTML={{ __html: html }}
          />
        </div>
      )}
      {confirm && sel && (
        <Confirm
          text={t("rep.restoreConfirm", { date: new Date(sel.savedAt).toLocaleString() })}
          onNo={() => setConfirm(false)}
          onYes={() =>
            api
              .restoreReport(sel.id)
              .then(() => {
                setConfirm(false);
                onRestored();
              })
              .catch(fail)
          }
        />
      )}
    </Modal>
  );
}

export default function Report() {
  const t = useT();
  const lang = useLang();
  const { day, rev, bump, toast, fail, settings, setSetting, helpOpen } = useApp();
  const tabName = useReportTabName();
  // On a phone all the buttons are icons in one row.
  const narrow = useNarrow();
  const details = settings.reportDetails === true;
  const [content, setContent] = useState<string | null>(null);
  const [composed, setComposed] = useState("");
  const [updatedAt, setUpdatedAt] = useState<number | null>(null);
  const [editing, setEditing] = useState(false);
  const [history, setHistory] = useState(false);
  const view = useRef<HTMLDivElement>(null);

  // A response for a day the user already left is ignored: otherwise the new day's editor would open with the old report and
  // autosave would write it to the wrong day. If loading failed, `content` stays null and editing is disabled:
  // an empty editor would overwrite the real report.
  const [loadFailed, setLoadFailed] = useState(false);
  useEffect(() => {
    let live = true;
    api
      .report(day)
      .then((r) => {
        if (live) {
          setContent(r.content);
          setUpdatedAt(r.updatedAt);
          setLoadFailed(false);
        }
      })
      .catch((e) => {
        if (live) {
          setContent(null);
          setLoadFailed(true);
          fail(e);
        }
      });
    api
      .composeReport(day, details, lang)
      .then((c) => {
        if (live) setComposed(c);
      })
      .catch(() => {
        if (live) setComposed("");
      });
    return () => {
      live = false;
    };
  }, [day, details, lang, fail, rev.report, rev.messages, rev.events]);
  const [shownDay, setShownDay] = useState(day);
  if (shownDay !== day) {
    setShownDay(day);
    setEditing(false);
    setContent(null);
    setUpdatedAt(null);
  }

  const html = useMemo(() => renderReport(attToUrl(composed, fileUrl)), [composed]);
  const onCopied = useCallback(() => toast(t("common.copied")), [toast, t]);
  useCodeCopyButtons(view, html, t("rep.copyCode"), onCopied);
  // Sub-item expand arrows: the user's choice is kept, and the copy and the .md file match it.
  const toggle = useCallback(
    (n: ReportNode) => {
      api
        .reportToggle(n.kind, n.id, !n.open)
        .then(() => bump("report"))
        .catch(fail);
    },
    [bump, fail],
  );
  useEffect(() => {
    if (view.current) attachToggles(view.current, { expand: t("rep.expand"), collapse: t("rep.collapse") }, toggle);
  }, [html, editing, toggle, t]);
  const openAll = (open: boolean) =>
    api
      .reportOpenAll(day, open)
      .then(() => bump("report"))
      .catch(fail);

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(await api.reportForClipboard(day, details, lang));
      toast(t("common.copied"));
    } catch (e) {
      fail(e);
    }
  };
  const blank = !composed.trim();
  const exportMd = () =>
    api
      .exportReport(day, details, lang)
      .then((p) => {
        if (!isAndroid()) return toast(t("rep.exported", { path: p }));
        // Phone: the report goes to Downloads, and Share lets the user save it anywhere or send it.
        const file = { path: p, mime: "text/markdown" };
        const where = saveExportOnPhone(p);
        if (!where) return shareOnPhone(file);
        toast(t("rep.exported", { path: where }), "info", {
          label: t("common.share"),
          run: () => {
            try {
              shareOnPhone(file);
            } catch (e) {
              fail(e);
            }
          },
        });
      })
      .catch(fail);

  return (
    <>
      <TopBar
        title={
          <>
            {tabName}{" "}
            <span className="muted small" style={{ fontWeight: 500 }}>
              {formatDay(day, lang)}
            </span>
          </>
        }
      >
        {!editing && !details && (
          <>
            <button
              className="icon-btn"
              onClick={() => void openAll(true)}
              title={t("rep.expandAll")}
              aria-label={t("rep.expandAll")}
            >
              <Icon name="chevronDown" />
            </button>
            <button
              className="icon-btn"
              onClick={() => void openAll(false)}
              title={t("rep.collapseAll")}
              aria-label={t("rep.collapseAll")}
            >
              <Icon name="chevronUp" />
            </button>
          </>
        )}
        {!editing &&
          (narrow ? (
            <button
              className="icon-btn"
              aria-pressed={details}
              onClick={() => setSetting("reportDetails", !details)}
              title={t("rep.details")}
              aria-label={t("rep.details")}
            >
              <Icon name="list" />
            </button>
          ) : (
            <label className="check small">
              <input
                type="checkbox"
                checked={details}
                onChange={(e) => setSetting("reportDetails", e.target.checked)}
              />
              {t("rep.details")}
            </label>
          ))}
        {/* Nothing to copy or save in an empty report. */}
        <button
          className="icon-btn"
          onClick={copy}
          title={blank ? t("rep.nothing") : t("rep.copy")}
          aria-label={t("rep.copy")}
          disabled={editing || blank}
        >
          <Icon name="copy" />
        </button>
        <button
          className="icon-btn"
          onClick={exportMd}
          title={blank ? t("rep.nothing") : t("rep.export")}
          aria-label={t("rep.export")}
          disabled={editing || blank}
        >
          <Icon name="download" />
        </button>
        <button
          className="icon-btn"
          onClick={() => setHistory(true)}
          title={t("rep.history")}
          aria-label={t("rep.history")}
        >
          <Icon name="history" />
        </button>
        <button
          className={`${narrow ? "icon-btn" : "btn"} ${editing ? "primary" : ""}`}
          title={narrow ? t(editing ? "rep.done" : "rep.edit") : undefined}
          aria-label={t(editing ? "rep.done" : "rep.edit")}
          onClick={() => {
            setEditing(!editing);
            if (editing) bump("report", "marks");
          }}
          disabled={!editing && (helpOpen || content === null)}
        >
          <Icon name={editing ? "check" : "edit"} size={narrow ? undefined : 16} />
          {!narrow && t(editing ? "rep.done" : "rep.edit")}
        </button>
      </TopBar>
      <div className="page">
        {content === null ? (
          <p className="muted">{loadFailed ? t("common.error") : t("common.loading")}</p>
        ) : editing ? (
          // Push the saved content to the view too: "Done" closes the editor and the last save finishes after that.
          <ReportEditor
            key={day}
            day={day}
            initial={content}
            onSaved={(at) => {
              setUpdatedAt(at);
              bump("report", "marks");
            }}
          />
        ) : composed.trim() ? (
          <div className="content-card" style={{ padding: "18px 22px" }}>
            <div ref={view} className="md" dangerouslySetInnerHTML={{ __html: html }} />
          </div>
        ) : (
          <p className="empty">{t("rep.empty")}</p>
        )}
        {updatedAt && !editing && (
          <p className="muted small" style={{ textAlign: "end" }}>
            {t("rep.saved", { time: new Date(updatedAt).toLocaleString(localeOf(lang)) })}
          </p>
        )}
      </div>
      {history && (
        <History
          day={day}
          onClose={() => setHistory(false)}
          onRestored={() => {
            setHistory(false);
            setEditing(false);
            bump("report");
          }}
        />
      )}
    </>
  );
}
