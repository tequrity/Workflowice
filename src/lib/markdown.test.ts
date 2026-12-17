import DOMPurify from "dompurify";
import { attToUrl, forgetRendered, renderMarkdown, renderText, renderReport, urlToAtt } from "./markdown";

const toUrl = (id: string) => `wffile://localhost/${id}`;

describe("markdown", () => {
  it("converts att:ID to a URL and back losslessly", () => {
    const md = "- Помилка ![скрін](att:1f2e-ab) і [рецепт](att:9c)";
    const shown = attToUrl(md, toUrl);
    expect(shown).toBe("- Помилка ![скрін](wffile://localhost/1f2e-ab) і [рецепт](wffile://localhost/9c)");
    expect(urlToAtt(shown, toUrl)).toBe(md);
  });
  it("leaves ordinary links alone", () => {
    const md = "[сайт](https://example.com)";
    expect(urlToAtt(attToUrl(md, toUrl), toUrl)).toBe(md);
  });
  it("strips scripts from HTML", () => {
    const html = renderMarkdown('**жирний** <img src=x onerror="alert(1)"><script>alert(2)</script>');
    expect(html).toContain("<strong>жирний</strong>");
    expect(html).not.toContain("onerror");
    expect(html).not.toContain("<script");
  });
});

describe("user text (chat, steps, report)", () => {
  it("tags in text are shown as text instead of disappearing", () => {
    const html = renderText("Правив тег <div> у шаблоні");
    expect(html).toContain("&lt;div&gt;");
    expect(html).toContain("у шаблоні");
    expect(html.match(/<p>/g)).toHaveLength(1);
  });
  it("<script> and <img> are text too; nothing executes or loads", () => {
    const html = renderText('<img src=x onerror="alert(1)"> і <script>alert(2)</script>');
    expect(html).not.toMatch(/<img|<script/);
    expect(html).toContain("&lt;script&gt;");
  });
  it("underline from the Underline button and markdown stay as markup", () => {
    const html = renderText("**жирний** <u>підкреслений</u> `<b>`");
    expect(html).toContain("<strong>жирний</strong>");
    expect(html).toContain("<u>підкреслений</u>");
    expect(html).toContain("<code>&lt;b&gt;</code>");
  });
});

describe("renderReport — report", () => {
  it("core expand markers are kept and become arrows", () => {
    const html = renderReport('- Тема <span data-wf="m:12:1"></span>\n  - крок');
    expect(html).toContain('data-wf="m:12:1"');
  });
  it("user-typed HTML stays text in the report too", () => {
    expect(renderReport("правив тег <div>")).toContain("&lt;div&gt;");
    // Not a core marker (extra attribute): shown as text, not turned into an element.
    expect(renderReport('<span data-wf="m:1:1" onclick="a()">')).toContain("&lt;span");
  });
});

describe("attachments on Linux (wffile://)", () => {
  it("image and file link survive in the report, javascript: does not", async () => {
    const { renderReport, renderText } = await import("./markdown");
    const html = renderReport(
      "![фото](wffile://localhost/abc) і [меню](wffile://localhost/def) [x](javascript:alert(1))",
    );
    expect(html).toContain('src="wffile://localhost/abc"');
    expect(html).toContain('href="wffile://localhost/def"');
    expect(html).not.toContain("javascript:");
    expect(renderText("[ф](wffile://localhost/a)")).toContain('href="wffile://localhost/a"');
  });

  it("the same text is parsed once, until the profile is locked", () => {
    const clean = vi.spyOn(DOMPurify, "sanitize");
    const first = renderText("**once**");
    expect(renderText("**once**")).toBe(first);
    expect(clean).toHaveBeenCalledTimes(1);
    forgetRendered();
    expect(renderText("**once**")).toBe(first);
    expect(clean).toHaveBeenCalledTimes(2);
    clean.mockRestore();
  });
  it("the editor keeps attachment links with their URL", async () => {
    const { Editor } = await import("@tiptap/core");
    const { default: StarterKit } = await import("@tiptap/starter-kit");
    const { LINK_PROTOCOLS } = await import("./markdown");
    const ed = new Editor({
      extensions: [StarterKit.configure({ link: { protocols: LINK_PROTOCOLS } })],
      content: '<p><a href="wffile://localhost/def">меню</a></p>',
    });
    expect(ed.getHTML()).toContain('href="wffile://localhost/def"');
    ed.destroy();
  });
});
