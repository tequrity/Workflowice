// Markdown editor formatting toolbar (report, notes): bold, italic, heading, lists, code, links…
import type { Editor } from "@tiptap/react";
import { useT, type Key } from "../i18n";
import { Icon, type IconName } from "./Icon";

export function EditorToolbar({
  editor,
  onImage,
  onFile,
}: {
  editor: Editor;
  onImage?: () => void;
  onFile?: () => void;
}) {
  const t = useT();
  const items: { icon: IconName; label: Key; run: () => void; active?: boolean }[] = [
    {
      icon: "bold",
      label: "rep.tb.bold",
      run: () => editor.chain().focus().toggleBold().run(),
      active: editor.isActive("bold"),
    },
    {
      icon: "italic",
      label: "rep.tb.italic",
      run: () => editor.chain().focus().toggleItalic().run(),
      active: editor.isActive("italic"),
    },
    {
      icon: "underline",
      label: "rep.tb.underline",
      run: () => editor.chain().focus().toggleUnderline().run(),
      active: editor.isActive("underline"),
    },
    {
      icon: "strike",
      label: "rep.tb.strike",
      run: () => editor.chain().focus().toggleStrike().run(),
      active: editor.isActive("strike"),
    },
    {
      icon: "heading",
      label: "rep.tb.heading",
      run: () => editor.chain().focus().toggleHeading({ level: 3 }).run(),
      active: editor.isActive("heading"),
    },
    {
      icon: "quote",
      label: "rep.tb.quote",
      run: () => editor.chain().focus().toggleBlockquote().run(),
      active: editor.isActive("blockquote"),
    },
    {
      icon: "list",
      label: "rep.tb.bullet",
      run: () => editor.chain().focus().toggleBulletList().run(),
      active: editor.isActive("bulletList"),
    },
    {
      icon: "olist",
      label: "rep.tb.ordered",
      run: () => editor.chain().focus().toggleOrderedList().run(),
      active: editor.isActive("orderedList"),
    },
    {
      icon: "code",
      label: "rep.tb.code",
      run: () => editor.chain().focus().toggleCodeBlock().run(),
      active: editor.isActive("codeBlock"),
    },
    {
      icon: "link",
      label: "rep.tb.link",
      active: editor.isActive("link"),
      run: () => {
        if (editor.isActive("link")) return editor.chain().focus().unsetLink().run();
        const url = window.prompt(t("rep.linkPrompt"), "https://");
        if (url && /^https?:\/\//.test(url))
          editor.chain().focus().extendMarkRange("link").setLink({ href: url }).run();
      },
    },
    ...(onImage ? [{ icon: "image" as IconName, label: "rep.tb.image" as Key, run: onImage }] : []),
    ...(onFile ? [{ icon: "clip" as IconName, label: "notes.tb.file" as Key, run: onFile }] : []),
  ];
  return (
    <div className="row wrap" style={{ gap: 4, padding: 6 }} role="toolbar">
      {items.map((i) => (
        <button
          key={i.label}
          className="icon-btn sm"
          aria-pressed={i.active ?? false}
          title={t(i.label)}
          aria-label={t(i.label)}
          onMouseDown={(e) => e.preventDefault()}
          onClick={i.run}
        >
          <Icon name={i.icon} size={16} />
        </button>
      ))}
    </div>
  );
}
