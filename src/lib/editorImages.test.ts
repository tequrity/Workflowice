// Images in the report and notes editors: a document built from Markdown must be valid, typing next to an image
// in a list item must not crash, and Markdown after an edit stays the same.
import { Editor } from "@tiptap/core";
import { Markdown } from "@tiptap/markdown";
import StarterKit from "@tiptap/starter-kit";
import { describe, expect, it } from "vitest";
import { ImageParagraph, InlineImage } from "./editorImages";
import { noteExtensions } from "./noteEditor";

const MD = "- ![фото](wffile://localhost/a)\n- текст\n\n![b](wffile://localhost/b)\n";
const reportEditor = () =>
  new Editor({
    extensions: [StarterKit.configure({ paragraph: false }), ImageParagraph, InlineImage, Markdown],
    content: MD,
    contentType: "markdown",
  });
const noteEditor = () => new Editor({ extensions: noteExtensions(), content: MD, contentType: "markdown" });
const md = (ed: Editor) => (ed as unknown as { getMarkdown: () => string }).getMarkdown();

describe.each([
  ["report", reportEditor],
  ["notes", noteEditor],
])("images in the editor (%s)", (_name, make) => {
  it("a document with an image in a list item and on its own line is valid", () => {
    const ed = make();
    expect(() => ed.state.doc.check()).not.toThrow();
    ed.destroy();
  });

  it("typing in a list item with an image doesn't break the document", () => {
    const ed = make();
    ed.commands.setTextSelection(4);
    expect(() => ed.commands.insertContent("x")).not.toThrow();
    expect(() => ed.state.doc.check()).not.toThrow();
    ed.destroy();
  });

  it("Markdown without edits round-trips unchanged", () => {
    const ed = make();
    expect(md(ed)).toContain("![фото](wffile://localhost/a)");
    expect(md(ed)).toContain("![b](wffile://localhost/b)");
    expect(md(ed).replace(/\s+$/, "")).toBe(MD.replace(/\s+$/, ""));
    ed.destroy();
  });
});
