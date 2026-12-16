// Note editor extensions: whatever exists in Obsidian note Markdown must survive "open → save" unchanged.
import { ImageParagraph } from "./editorImages";
import { LINK_PROTOCOLS } from "./markdown";
import { Extension, mergeAttributes, Node } from "@tiptap/core";
import Image from "@tiptap/extension-image";
import { TaskItem, TaskList } from "@tiptap/extension-list";
import { TableKit } from "@tiptap/extension-table";
import { Markdown } from "@tiptap/markdown";
import { Plugin, PluginKey } from "@tiptap/pm/state";
import { Decoration, DecorationSet } from "@tiptap/pm/view";
import type { Node as PMNode } from "@tiptap/pm/model";
import StarterKit from "@tiptap/starter-kit";

/** `[[Note]]` and `[[Note|alias]]` are Obsidian links. Saved as is (brackets unescaped); shown by their alias in
 * the text. A click navigates (the page handles it via the `data-wikilink` attribute). */
export const WikiLink = Node.create({
  name: "wikiLink",
  inline: true,
  group: "inline",
  atom: true,
  selectable: true,
  addAttributes: () => ({ target: { default: "" } }),
  parseHTML: () => [
    {
      tag: "span[data-wikilink]",
      getAttrs: (el) => ({ target: (el as HTMLElement).getAttribute("data-wikilink") ?? "" }),
    },
  ],
  renderHTML({ node, HTMLAttributes }) {
    const [target, alias] = String(node.attrs.target).split("|");
    return [
      "span",
      mergeAttributes(HTMLAttributes, { "data-wikilink": node.attrs.target, class: "wikilink" }),
      alias || target,
    ];
  },
  markdownTokenizer: {
    name: "wikiLink",
    level: "inline",
    start: (src: string) => src.indexOf("[["),
    tokenize(src: string) {
      const m = /^\[\[([^[\]\n]+)\]\]/.exec(src);
      if (m) return { type: "wikiLink", raw: m[0], target: m[1] };
    },
  },
  parseMarkdown: (token, helpers) =>
    helpers.createNode("wikiLink", { target: (token as { target?: string }).target ?? "" }),
  renderMarkdown: (node) => `[[${node.attrs?.target ?? ""}]]`,
});

/** `#tag` tags in text (not in code) are highlighted and clickable (`data-tag`); in Markdown they stay plain text. */
const TAG_RE = /(^|[\s([{,;])#([\p{L}\p{N}_\-/]+)/gu;

function tagDecorations(doc: PMNode): DecorationSet {
  const out: Decoration[] = [];
  doc.descendants((node, pos, parent) => {
    if (!node.isText || parent?.type.spec.code || node.marks.some((m) => m.type.spec.code)) return;
    for (const m of (node.text ?? "").matchAll(TAG_RE)) {
      const tag = m[2].replace(/\/+$/, "");
      if (/^\d+$/.test(tag)) continue;
      const from = pos + (m.index ?? 0) + m[1].length;
      out.push(Decoration.inline(from, from + 1 + tag.length, { class: "note-tag", "data-tag": tag.toLowerCase() }));
    }
  });
  return DecorationSet.create(doc, out);
}

export const TagHighlight = Extension.create({
  name: "tagHighlight",
  addProseMirrorPlugins: () => [
    new Plugin({
      key: new PluginKey("tagHighlight"),
      state: {
        init: (_, { doc }) => tagDecorations(doc),
        apply: (tr, old) => (tr.docChanged ? tagDecorations(tr.doc) : old),
      },
      props: {
        decorations(state) {
          return this.getState(state);
        },
      },
    }),
  ],
});

// ── Media ────────────────────────────────────────────────────────────────

const EXT: Record<string, "image" | "audio" | "video"> = {};
for (const e of ["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "avif"]) EXT[e] = "image";
for (const e of ["mp3", "wav", "ogg", "oga", "m4a", "flac", "opus", "aac"]) EXT[e] = "audio";
for (const e of ["mp4", "webm", "mov", "mkv", "ogv", "m4v"]) EXT[e] = "video";

/** What to render: an image, an audio or video player (by name or URL extension); anything else is a file. */
export function mediaKind(name: string): "image" | "audio" | "video" | "file" {
  const m = /\.([a-z0-9]+)(?:[?#].*)?$/i.exec(name.trim());
  return (m && EXT[m[1].toLowerCase()]) || "file";
}

/** Display URL of a file from the open notes folder (set by the page: in the app, via wffile). */
export const mediaUrls = { vault: (name: string) => name };

function mediaDom(kind: "image" | "audio" | "video" | "file", src: string, title: string): HTMLElement {
  if (kind === "audio" || kind === "video") {
    const el = document.createElement(kind);
    el.controls = true;
    el.preload = "metadata";
    el.src = src;
    el.title = title;
    el.className = `note-media note-${kind}`;
    return el;
  }
  const img = document.createElement("img");
  img.src = src;
  img.alt = title;
  img.className = "note-media";
  return img;
}

/** Image from Markdown `![name](url)`; if the name or URL is audio or video, a player is shown. */
export const NoteImage = Image.extend({
  addNodeView() {
    return ({ node }) => {
      const src = String(node.attrs.src ?? "");
      const alt = String(node.attrs.alt ?? "");
      const kind = mediaKind(alt) !== "file" ? mediaKind(alt) : mediaKind(src);
      const dom = mediaDom(kind === "file" ? "image" : kind, src, alt);
      return { dom };
    };
  },
}).configure({ inline: true }); // inline, see editorImages.ts

/** `![[file]]` is an Obsidian embed: image, audio or video from the notes folder; anything else acts as a link. */
export const Embed = Node.create({
  name: "embed",
  group: "inline",
  inline: true,
  atom: true,
  selectable: true,
  addAttributes: () => ({ target: { default: "" } }),
  parseHTML: () => [
    { tag: "span[data-embed]", getAttrs: (el) => ({ target: (el as HTMLElement).getAttribute("data-embed") ?? "" }) },
  ],
  renderHTML: ({ node, HTMLAttributes }) => [
    "span",
    mergeAttributes(HTMLAttributes, { "data-embed": node.attrs.target }),
    String(node.attrs.target),
  ],
  addNodeView() {
    return ({ node }) => {
      const target = String(node.attrs.target).split("|")[0];
      const kind = mediaKind(target);
      if (kind === "file") {
        const span = document.createElement("span");
        span.className = "wikilink";
        span.dataset.wikilink = target;
        span.textContent = `↪ ${target}`;
        return { dom: span };
      }
      const wrap = document.createElement("span");
      wrap.className = "note-embed";
      wrap.dataset.embed = target;
      wrap.appendChild(mediaDom(kind, mediaUrls.vault(target), target));
      return { dom: wrap };
    };
  },
  markdownTokenizer: {
    name: "embed",
    level: "inline",
    start: (src: string) => src.indexOf("![["),
    tokenize(src: string) {
      const m = /^!\[\[([^[\]\n]+)\]\]/.exec(src);
      if (m) return { type: "embed", raw: m[0], target: m[1] };
    },
  },
  parseMarkdown: (token, helpers) =>
    helpers.createNode("embed", { target: (token as { target?: string }).target ?? "" }),
  renderMarkdown: (node) => `![[${node.attrs?.target ?? ""}]]`,
});

/** File paths from drag-and-drop or paste from a file manager: the Linux webview provides not the files but their
 * `file://` URLs (`text/uri-list`, and Dolphin and others also as plain text). Local URLs only; if the text contains
 * anything else, it is plain text, not files. */
export function localFilePaths(dt: Pick<DataTransfer, "getData"> | null | undefined): string[] {
  if (!dt) return [];
  const parse = (raw: string) => {
    const lines = raw
      .split(/\r?\n/)
      .map((l) => l.trim())
      .filter((l) => l && !l.startsWith("#"));
    if (!lines.length || !lines.every((l) => /^file:\/\/(localhost)?\//i.test(l))) return [];
    return lines.map((l) => {
      const p = decodeURIComponent(new URL(l).pathname);
      return /^\/[A-Za-z]:\//.test(p) ? p.slice(1) : p;
    });
  };
  const uris = parse(dt.getData("text/uri-list"));
  return uris.length ? uris : parse(dt.getData("text/plain"));
}

/** Markup of an inserted file (from the core) → editor nodes. `toUrl` gives the display URL of an `att:ID` attachment. */
export function insertContent(md: string, toUrl: (id: string) => string): Record<string, unknown>[] {
  let m = /^!\[([^\]]*)\]\(att:([0-9a-fA-F-]+)\)$/.exec(md);
  if (m)
    return [
      { type: "image", attrs: { src: toUrl(m[2]), alt: m[1] } },
      { type: "text", text: " " },
    ];
  m = /^\[([^\]]*)\]\(att:([0-9a-fA-F-]+)\)$/.exec(md);
  if (m)
    return [
      { type: "text", text: m[1], marks: [{ type: "link", attrs: { href: toUrl(m[2]) } }] },
      { type: "text", text: " " },
    ];
  m = /^!\[\[([^\]]+)\]\]$/.exec(md);
  if (m)
    return [
      { type: "embed", attrs: { target: m[1] } },
      { type: "text", text: " " },
    ];
  m = /^\[\[([^\]]+)\]\]$/.exec(md);
  if (m)
    return [
      { type: "wikiLink", attrs: { target: m[1] } },
      { type: "text", text: " " },
    ];
  return [{ type: "text", text: md }];
}

/** `taskLabel`: the task checkbox label for screen readers in the app language (otherwise TipTap uses English). */
export const noteExtensions = ({ taskLabel }: { taskLabel?: (text: string, checked: boolean) => string } = {}) => [
  StarterKit.configure({ paragraph: false, link: { openOnClick: false, autolink: true, protocols: LINK_PROTOCOLS } }),
  ImageParagraph,
  NoteImage,
  TableKit,
  TaskList,
  TaskItem.configure({
    nested: true,
    ...(taskLabel ? { a11y: { checkboxLabel: (node, checked) => taskLabel(node.textContent, checked) } } : {}),
  }),
  WikiLink,
  Embed,
  TagHighlight,
  Markdown,
];

/** Obsidian properties block (`---` … `---` at the very start). The editor does not understand it (it would turn it
 * into a rule and a heading), so the page sets the block aside verbatim, edits only the text and restores it on save. */
export function splitFrontmatter(md: string): { front: string; body: string } {
  const m = /^---\r?\n[\s\S]*?\r?\n---[ \t]*(?:\r?\n|$)/.exec(md);
  return m ? { front: m[0], body: md.slice(m[0].length) } : { front: "", body: md };
}

export function joinFrontmatter(front: string, body: string): string {
  if (!front) return body;
  return front.endsWith("\n") ? front + body : `${front}\n${body}`;
}

// ── Properties: banner ───────────────────────────────────────────────────

/** Value of a simple `key: value` line from the properties block (quotes stripped); "" if absent. */
export function fmGet(front: string, key: string): string {
  const m = new RegExp(`^${key}:[ \\t]*(.*)$`, "m").exec(front);
  if (!m) return "";
  const v = m[1].trim();
  return /^(["']).*\1$/.test(v) ? v.slice(1, -1) : v;
}

/** Set or remove (`null`) a `key: value` line; the rest of the block is kept verbatim. Creates the block if missing. */
export function fmSet(front: string, key: string, value: string | null): string {
  const line = value === null ? null : `${key}: ${/^-?\d+(\.\d+)?$/.test(value) ? value : JSON.stringify(value)}`;
  const re = new RegExp(`^${key}:.*(?:\\r?\\n)?`, "m");
  if (!front) return line === null ? "" : `---\n${line}\n---\n`;
  if (re.test(front)) {
    const next = front.replace(re, line === null ? "" : `${line}\n`);
    return /^---\r?\n---[ \t]*(?:\r?\n|$)/.test(next) ? "" : next;
  }
  if (line === null) return front;
  return front.replace(/^---\r?\n/, (m) => `${m}${line}\n`);
}
