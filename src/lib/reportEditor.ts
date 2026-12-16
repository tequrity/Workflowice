// Report editor extensions. Everything the chat can put into a report must be listed here: the editor drops the Markdown it
// doesn't know, and autosave would then write the report without it.
import { TableKit } from "@tiptap/extension-table";
import { Markdown } from "@tiptap/markdown";
import StarterKit from "@tiptap/starter-kit";
import { ImageParagraph, InlineImage } from "./editorImages";
import { LINK_PROTOCOLS } from "./markdown";

export const reportExtensions = [
  StarterKit.configure({
    paragraph: false,
    link: { openOnClick: false, autolink: true, protocols: LINK_PROTOCOLS },
  }),
  ImageParagraph,
  InlineImage,
  TableKit,
  Markdown,
];
