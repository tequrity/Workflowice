// Editor for a .md file from the projects folder (Flow): the same editor and extensions as in Notes, but the
// file is saved in place, as is (`---` front matter at the top is left untouched).
import { EditorContent, useEditor } from "@tiptap/react";
import { useEffect, useRef, useState } from "react";
import { useT } from "../i18n";
import { baseName, isMarkdown } from "../lib/flow";
import { joinFrontmatter, noteExtensions, splitFrontmatter } from "../lib/noteEditor";
import { useApp } from "../state/app";
import { EditorToolbar } from "./EditorToolbar";
import { Icon } from "./Icon";

const SAVE_DELAY = 700;

/** Where the file is: here or on another computer. */
export type TextSource = {
  read: () => Promise<string>;
  /** `null`: it can only be read. */
  save: ((text: string) => Promise<unknown>) | null;
};

/** `source` must stay the same object while the file does. */
export function MarkdownFile({
  path,
  source,
  back,
  onClose,
}: {
  path: string;
  source: TextSource;
  /** The label of the button that closes the file. */
  back?: string;
  onClose: () => void;
}) {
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
          {back ?? t("flow.backToTerminal")}
        </button>
      </div>
      <Loader key={path} path={path} source={source} onFail={onClose} />
    </div>
  );
}

function Loader({ path, source, onFail }: { path: string; source: TextSource; onFail: () => void }) {
  const t = useT();
  const { fail } = useApp();
  const [text, setText] = useState<string | null>(null);
  useEffect(() => {
    source
      .read()
      .then(setText)
      .catch((e) => {
        fail(e);
        onFail();
      });
  }, [source, fail, onFail]);
  if (text !== null && !isMarkdown(path)) return <pre className="note-scroll mono-path file-text">{text}</pre>;
  return text === null ? (
    <p className="muted">{t("common.loading")}</p>
  ) : (
    <Loaded path={path} initial={text} save={source.save} />
  );
}

function Loaded({ path, initial, save: write }: { path: string; initial: string; save: TextSource["save"] }) {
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
    editable: write !== null,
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
      if (!editor || !write) return;
      write(joinFrontmatter(front.current, editor.getMarkdown()))
        .then(() => setState("saved"))
        .catch(fail);
    };
  }, [editor, write, fail]);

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
      {write && (
        <div className="row">
          <EditorToolbar editor={editor} />
          <span className="muted small grow" style={{ textAlign: "end" }} aria-live="polite">
            {state === "saving" ? t("flow.saving") : state === "saved" ? t("flow.saved") : ""}
          </span>
        </div>
      )}
      <div className="note-scroll">
        <EditorContent editor={editor} />
      </div>
    </>
  );
}
