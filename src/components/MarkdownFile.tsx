// Editor for a .md file from the projects folder (Flow): the same editor and extensions as in Notes, but the
// file is saved in place, as is (`---` front matter at the top is left untouched).
import { EditorContent, useEditor } from "@tiptap/react";
import { useEffect, useRef, useState } from "react";
import { api } from "../api";
import { useT } from "../i18n";
import { baseName } from "../lib/flow";
import { joinFrontmatter, noteExtensions, splitFrontmatter } from "../lib/noteEditor";
import { useApp } from "../state/app";
import { EditorToolbar } from "./EditorToolbar";
import { Icon } from "./Icon";

const SAVE_DELAY = 700;

export function MarkdownFile({ path, onClose }: { path: string; onClose: () => void }) {
  const t = useT();
  return (
    <div className="note-editor flow-md">
      <div className="row">
        <Icon name="file" />
        <strong
          className="grow"
          title={path}
          style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}
        >
          {baseName(path)}
        </strong>
        <button className="btn sm" onClick={onClose}>
          <Icon name="terminal" size={16} />
          {t("flow.backToTerminal")}
        </button>
      </div>
      <Loader key={path} path={path} onFail={onClose} />
    </div>
  );
}

function Loader({ path, onFail }: { path: string; onFail: () => void }) {
  const t = useT();
  const { fail } = useApp();
  const [text, setText] = useState<string | null>(null);
  useEffect(() => {
    api
      .flowRead(path)
      .then(setText)
      .catch((e) => {
        fail(e);
        onFail();
      });
  }, [path, fail, onFail]);
  return text === null ? <p className="muted">{t("common.loading")}</p> : <Loaded path={path} initial={text} />;
}

function Loaded({ path, initial }: { path: string; initial: string }) {
  const t = useT();
  const { fail } = useApp();
  const front = useRef(splitFrontmatter(initial).front);
  const timer = useRef<number | undefined>(undefined);
  const [state, setState] = useState<"saved" | "saving" | null>(null);
  const save = useRef<() => void>(() => {});

  const editor = useEditor({
    extensions: noteExtensions(),
    content: splitFrontmatter(initial).body,
    contentType: "markdown",
    editorProps: { attributes: { class: "md note-body", "aria-label": baseName(path) } },
    onUpdate: () => {
      setState("saving");
      window.clearTimeout(timer.current);
      timer.current = window.setTimeout(() => save.current(), SAVE_DELAY);
    },
  });

  useEffect(() => {
    save.current = () => {
      window.clearTimeout(timer.current);
      timer.current = undefined;
      if (!editor) return;
      api
        .flowSave(path, joinFrontmatter(front.current, editor.getMarkdown()))
        .then(() => setState("saved"))
        .catch(fail);
    };
  }, [editor, path, fail]);

  // Unsaved changes are written when the file is closed or switched.
  useEffect(
    () => () => {
      if (timer.current !== undefined) save.current();
    },
    [],
  );

  if (!editor) return null;
  return (
    <>
      <div className="row">
        <EditorToolbar editor={editor} />
        <span className="muted small grow" style={{ textAlign: "end" }} aria-live="polite">
          {state === "saving" ? t("flow.saving") : state === "saved" ? t("flow.saved") : ""}
        </span>
      </div>
      <div className="note-scroll">
        <EditorContent editor={editor} />
      </div>
    </>
  );
}
