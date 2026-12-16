// Images in the report and notes editors always live inside a paragraph.
//
// By default TipTap treats an image as a block, while Markdown puts it either inside a paragraph (a list item `-
// ![photo](…)`) or directly in the document (a line with only the image). Both break the schema: "Invalid content for
// node paragraph" on insert and "contentMatchAt on a node with invalid content" when typing in such an item. Here the
// image is an inline node, and a paragraph containing only an image stays a paragraph. Markdown output is the same.
import Image from "@tiptap/extension-image";
import Paragraph from "@tiptap/extension-paragraph";

export const InlineImage = Image.configure({ inline: true });

export const ImageParagraph = Paragraph.extend({
  parseMarkdown(token, helpers) {
    const tokens = token.tokens ?? [];
    if (tokens.length === 1 && tokens[0].type === "image")
      return helpers.createNode("paragraph", undefined, helpers.parseInline(tokens));
    return this.parent!(token, helpers);
  },
});
