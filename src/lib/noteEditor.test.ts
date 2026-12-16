import { Editor } from "@tiptap/core";
import { describe, expect, it } from "vitest";
import {
  fmGet,
  fmSet,
  insertContent,
  joinFrontmatter,
  localFilePaths,
  mediaKind,
  noteExtensions,
  splitFrontmatter,
} from "./noteEditor";

const roundTrip = (md: string) => {
  const ed = new Editor({ extensions: noteExtensions(), content: md, contentType: "markdown" });
  const out = ed.getMarkdown();
  ed.destroy();
  return out;
};

describe("the note editor does not corrupt note Markdown (Obsidian)", () => {
  const cases: [string, string][] = [
    ["tables", "| Що | Коли |\n| --- | --- |\n| Крем | до 20 числа |"],
    ["task lists", "- [ ] зробити\n- [x] зроблено"],
    ["note links", "Див. [[Рецепти маку]] і [[Торти|календар]]"],
    ["tags", "Позначено #пекарня і #2026"],
    ["highlights", "Дуже ==важливо== тут"],
    ["headings, lists, code", "## Кроки\n\n1. Перший\n2. Другий\n\n```\nкод\n```"],
    ["attachments", "![скан](att:0123abcd)"],
    ["Obsidian embeds", "Ось ![[фото.png]] і ![[запис.mp3]] та ![[Інша нотатка]]"],
    ["audio and files in the profile", "![нарада.mp3](att:0123abcd) і [рецепт.pdf](att:0123abce)"],
  ];
  for (const [name, md] of cases) {
    it(name, () => {
      const once = roundTrip(md);
      expect(roundTrip(once)).toBe(once);
      for (const piece of md.split(/\s+/).filter((w) => /[[\]#=|]/.test(w) && !/^\|?-+\|?$/.test(w)))
        expect(once).toContain(piece);
    });
  }
});

describe("Obsidian properties (the --- block at the top) stay out of the editor and are saved as they were", () => {
  const md = '---\ntags: [мак, випічка]\nbanner: "[[фон.png]]"\naliases:\n  - Рецепти\n---\n# Мак\n\nТекст';
  // Like the page does: the block separately, the text through the editor.
  const viaEditor = (src: string) => {
    const { front, body } = splitFrontmatter(src);
    return joinFrontmatter(front, roundTrip(body));
  };

  it("the properties block is kept verbatim, the text comes without it", () => {
    const { front, body } = splitFrontmatter(md);
    expect(front).toBe('---\ntags: [мак, випічка]\nbanner: "[[фон.png]]"\naliases:\n  - Рецепти\n---\n');
    expect(body).toBe("# Мак\n\nТекст");
    expect(viaEditor(md)).toBe(md);
  });

  it("without a block nothing changes; a dash line mid-text is not a block", () => {
    expect(splitFrontmatter("Текст\n---\nще")).toEqual({ front: "", body: "Текст\n---\nще" });
    expect(splitFrontmatter("---\nне закрито")).toEqual({ front: "", body: "---\nне закрито" });
    expect(joinFrontmatter("", "Текст")).toBe("Текст");
  });

  it("Windows line endings are recognized too", () => {
    expect(splitFrontmatter("---\r\na: 1\r\n---\r\nТекст").body).toBe("Текст");
  });
});

describe("media in notes", () => {
  it("the kind is determined by extension", () => {
    expect(mediaKind("фото.JPG")).toBe("image");
    expect(mediaKind("нарада.m4a")).toBe("audio");
    expect(mediaKind("wffile://localhost/x.mp4?v=1")).toBe("video");
    expect(mediaKind("рецепт.pdf")).toBe("file");
  });

  it("markup from the core becomes an editor node", () => {
    const u = (id: string) => `U/${id}`;
    expect(insertContent("![фото.png](att:ab-1)", u)[0]).toEqual({
      type: "image",
      attrs: { src: "U/ab-1", alt: "фото.png" },
    });
    expect(insertContent("[рецепт.pdf](att:ab-1)", u)[0]).toMatchObject({
      text: "рецепт.pdf",
      marks: [{ type: "link", attrs: { href: "U/ab-1" } }],
    });
    expect(insertContent("![[фото.png]]", u)[0]).toEqual({ type: "embed", attrs: { target: "фото.png" } });
    expect(insertContent("[[рецепт.pdf]]", u)[0]).toEqual({ type: "wikiLink", attrs: { target: "рецепт.pdf" } });
  });

  it("an inserted embed is saved as ![[…]]", () => {
    const ed = new Editor({ extensions: noteExtensions(), content: "", contentType: "markdown" });
    ed.commands.insertContent(insertContent("![[фото.png]]", (id) => id));
    expect(ed.getMarkdown().trim()).toBe("![[фото.png]]");
    ed.destroy();
  });
});

describe("banner in properties (Obsidian Banners plugin keys)", () => {
  it("adds the block if missing and removes an empty one", () => {
    const f = fmSet("", "banner", "[[фон.png]]");
    expect(f).toBe('---\nbanner: "[[фон.png]]"\n---\n');
    expect(fmGet(f, "banner")).toBe("[[фон.png]]");
    expect(fmSet(f, "banner", null)).toBe("");
  });

  it("changes only its own line, other properties stay verbatim; numbers are unquoted", () => {
    const f = '---\ntags: [a]\nbanner: "att:1"\n---\n';
    expect(fmSet(f, "banner_y", "0.35")).toBe('---\nbanner_y: 0.35\ntags: [a]\nbanner: "att:1"\n---\n');
    expect(fmSet(f, "banner", "att:2")).toBe('---\ntags: [a]\nbanner: "att:2"\n---\n');
    expect(fmSet(f, "banner", null)).toBe("---\ntags: [a]\n---\n");
    expect(fmGet(f, "missing")).toBe("");
  });
});

describe("files from the file manager", () => {
  const dt = (data: Record<string, string>) => ({ getData: (k: string) => data[k] ?? "" });

  it("file:// URLs become paths, with Cyrillic and spaces", () => {
    expect(
      localFilePaths(
        dt({
          "text/uri-list":
            "file:///home/o/%D0%BA%D1%96%D1%82%20%D1%80%D1%83%D0%B4%D0%B8%D0%B9.png\r\nfile:///home/o/v.mp4\r\n",
        }),
      ),
    ).toEqual(["/home/o/кіт рудий.png", "/home/o/v.mp4"]);
  });

  it("Windows path without a leading extra slash; uri-list comments are skipped", () => {
    expect(localFilePaths(dt({ "text/uri-list": "# коментар\nfile:///C:/Users/o/a.png" }))).toEqual([
      "C:/Users/o/a.png",
    ]);
  });

  it("URLs as plain text (Dolphin) are recognized too", () => {
    expect(localFilePaths(dt({ "text/plain": "file:///home/o/a.ogg" }))).toEqual(["/home/o/a.ogg"]);
  });

  it("plain text and web URLs are not files", () => {
    expect(localFilePaths(dt({ "text/plain": "привіт file:///home/o/a.png" }))).toEqual([]);
    expect(localFilePaths(dt({ "text/uri-list": "https://example.com/a.png" }))).toEqual([]);
    expect(localFilePaths(dt({ "text/plain": "file:///home/o/a.png\nі ще текст" }))).toEqual([]);
    expect(localFilePaths(null)).toEqual([]);
  });
});

describe("task list checkboxes", () => {
  it("the checkbox label is in the app language, not 'Task item checkbox for …'", () => {
    const el = document.createElement("div");
    document.body.append(el);
    const ed = new Editor({
      element: el,
      extensions: noteExtensions({ taskLabel: (text) => `Задача: ${text}` }),
      content: "- [ ] купити хліб",
      contentType: "markdown",
    });
    const box = el.querySelector<HTMLInputElement>('input[type="checkbox"]');
    expect(box?.getAttribute("aria-label")).toBe("Задача: купити хліб");
    ed.destroy();
    el.remove();
  });
});
