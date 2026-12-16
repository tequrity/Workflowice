import { describe, expect, it } from "vitest";
import type { NoteNode } from "../api";
import {
  ancestors,
  applyTemplate,
  asTag,
  formatDate,
  templateNotes,
  templatesFolder,
  childrenMap,
  daysLeft,
  dropPos,
  fileName,
  highlight,
  linkSuggestions,
  linkTitle,
  moveTarget,
  openLinkQuery,
  plainSnippet,
  resolveLink,
  snippetFromWord,
  trashRoots,
  uniqueTitle,
} from "./notes";

const n = (id: string, parentId: string | null, position: number, extra: Partial<NoteNode> = {}): NoteNode => ({
  id,
  parentId,
  kind: "note",
  title: id,
  icon: "",
  favorite: false,
  position,
  createdAt: 0,
  updatedAt: 0,
  deletedAt: null,
  ...extra,
});
// root: A(0) [A1, A2], B(1), C(2)
const tree = [
  n("B", null, 1),
  n("A", null, 0),
  n("C", null, 2),
  n("A2", "A", 1),
  n("A1", "A", 0),
  n("X", null, 3, { deletedAt: 5 }),
];
const ids = (l: NoteNode[] | undefined) => (l ?? []).map((x) => x.id);

describe("note tree", () => {
  it("children are ordered by position, trash is hidden", () => {
    const m = childrenMap(tree);
    expect(ids(m.get(""))).toEqual(["A", "B", "C"]);
    expect(ids(m.get("A"))).toEqual(["A1", "A2"]);
  });

  it("ancestors from the root", () => {
    expect(ids(ancestors([...tree, n("A1a", "A1", 0)], "A1a"))).toEqual(["A", "A1"]);
    expect(ancestors(tree, "A")).toEqual([]);
  });

  it("top quarter of a row means before, bottom means after, middle means inside", () => {
    expect(dropPos(2, 32)).toBe("before");
    expect(dropPos(16, 32)).toBe("inside");
    expect(dropPos(30, 32)).toBe("after");
  });

  it("moving before, after and inside computes the slot without the node itself", () => {
    expect(moveTarget(tree, "C", "A", "before")).toEqual({ parent: null, index: 0 });
    expect(moveTarget(tree, "A", "C", "after")).toEqual({ parent: null, index: 2 });
    expect(moveTarget(tree, "B", "A", "inside")).toEqual({ parent: "A", index: 2 });
    expect(moveTarget(tree, "A1", "A2", "after")).toEqual({ parent: "A", index: 1 });
  });

  it("a node cannot be moved into itself or its descendants", () => {
    expect(moveTarget(tree, "A", "A1", "inside")).toBeNull();
    expect(moveTarget(tree, "A", "A", "before")).toBeNull();
  });

  it("trash shows only top-level items, newest first; days until deletion", () => {
    const t = [
      n("F", null, 0, { deletedAt: 10 }),
      n("F1", "F", 0, { deletedAt: 10 }),
      n("G", null, 1, { deletedAt: 20 }),
      n("H", "G", 0, { deletedAt: 5 }),
    ];
    expect(ids(trashRoots(t))).toEqual(["G", "F", "H"]);
    expect(daysLeft(0, 29.5 * 86_400_000)).toBe(1);
    expect(daysLeft(0, 31 * 86_400_000)).toBe(0);
  });
});

describe("search", () => {
  it("highlights all matches case-insensitively", () => {
    expect(highlight("Прикраса вітрини, прикрасити", "ПРИКРАС")).toEqual([
      { text: "Прикрас", hit: true },
      { text: "а вітрини, ", hit: false },
      { text: "прикрас", hit: true },
      { text: "ити", hit: false },
    ]);
    expect(highlight("текст", " ")).toEqual([{ text: "текст", hit: false }]);
  });

  it("snippet without markup", () => {
    expect(plainSnippet("## **Рулет** [мак](https://x) ![скан](att:1)  `код`")).toBe("Рулет мак скан код");
    expect(plainSnippet("…- Мак: ТІ\n1. Колобок - пекар")).toBe("…Мак: ТІ Колобок - пекар");
    expect(plainSnippet("- [ ] Спекти [[Типові начинки]] і [[Рецепти маку|рецепти]]")).toBe(
      "Спекти Типові начинки і рецепти",
    );
  });
});

describe("links and tags", () => {
  const notes = [
    n("F", null, 0, { kind: "folder", title: "Архів" }),
    n("old", "F", 0, { title: "Випічка", createdAt: 1 }),
    n("top", null, 1, { title: "Випічка", createdAt: 2 }),
    n("q", null, 2, { title: "Що? Як: так" }),
    n("bank", null, 3, { title: "Рецепти маку", updatedAt: 5 }),
    n("del", null, 4, { title: "Мак", deletedAt: 9 }),
  ];

  it("links resolve by case-insensitive title, path or file name; the one closer to the root wins", () => {
    expect(resolveLink(notes, "випічка")?.id).toBe("top");
    expect(resolveLink(notes, "Архів/Випічка.md")?.id).toBe("old");
    expect(resolveLink(notes, "Випічка#Підсумки|тут")?.id).toBe("top");
    expect(resolveLink(notes, fileName("Що? Як: так"))?.id).toBe("q");
    expect(resolveLink(notes, "Мак")).toBeUndefined();
    expect(resolveLink(notes, "Архів")).toBeUndefined();
  });

  it("file name matches the core", () => {
    expect(fileName("Що? Як: так")).toBe("Що Як так");
    expect(fileName(".прихований.")).toBe("прихований");
    expect(fileName("  ")).toBe("Без назви");
  });

  it("a new note's title from a link drops the path, heading and alias", () => {
    expect(linkTitle("Тека/План.md#Квітень|план")).toBe("План");
  });

  it("a tag is only #word, not a number", () => {
    expect(asTag("#Робота/Мак/")).toBe("робота/мак");
    expect(asTag("#2024")).toBeNull();
    expect(asTag("робота")).toBeNull();
  });

  it("suggestions appear after an open [[ and disappear after ]]", () => {
    expect(openLinkQuery("Див. [[Рец")).toBe("Рец");
    expect(openLinkQuery("Див. [[")).toBe("");
    expect(openLinkQuery("Див. [[Мак]] і")).toBeNull();
    expect(openLinkQuery("[[Мак|під")).toBeNull();
  });

  it("suggestions exclude self and trash, prefix matches first", () => {
    const l = [...notes, n("x", null, 5, { title: "Мій мак" }), n("y", null, 6, { title: "Маківники" })];
    expect(linkSuggestions(l, "мак", "top").map((x) => x.id)).toEqual(["y", "bank", "x"]);
    expect(linkSuggestions(l, "", "top").map((x) => x.id)).not.toContain("top");
  });
});

describe("templates", () => {
  const d = new Date(2026, 11, 2, 9, 5, 7);
  it("substitutes title, date and time like Obsidian", () => {
    expect(
      applyTemplate("# {{title}}\n{{date}} {{time}} · {{date:DD.MM.YYYY}} {{ time:HH:mm:ss }} {{інше}}", "Нарада", d),
    ).toBe("# Нарада\n2026-12-02 09:05 · 02.12.2026 09:05:07 {{інше}}");
    expect(formatDate(d, "YY/MM")).toBe("26/12");
  });

  it("the templates folder is the one chosen earlier or a root «Шаблони»/«Templates»; templates are notes in it at any depth", () => {
    const l = [
      n("T", null, 0, { kind: "folder", title: "Шаблони" }),
      n("t1", "T", 0, { title: "Протокол" }),
      n("TF", "T", 1, { kind: "folder", title: "Звіти" }),
      n("t2", "TF", 0, { title: "Ватрушка" }),
      n("x", null, 1, { title: "Не шаблон" }),
      n("O", null, 2, { kind: "folder", title: "Мої заготовки" }),
    ];
    expect(templatesFolder(l, undefined)?.id).toBe("T");
    expect(templatesFolder(l, "O")?.id).toBe("O");
    expect(templatesFolder(l, "gone")?.id).toBe("T");
    expect(templateNotes(l, "T").map((x) => x.id)).toEqual(["t2", "t1"]);
  });
});

describe("search snippet starts at a word boundary", () => {
  it("cut mid-word: starts at the next word", () => {
    expect(snippetFromWord("…ормація про начинки")).toBe("…про начинки");
  });
  it("uncut or already at a word start: unchanged", () => {
    expect(snippetFromWord("Інформація про начинки")).toBe("Інформація про начинки");
  });
  it("no nearby space: the matching text is not lost", () => {
    const long = `…${"а".repeat(60)} б`;
    expect(snippetFromWord(long)).toBe(long);
  });
});

describe("unique note title from a template", () => {
  const now = new Date(2026, 11, 6);
  it("a free title is kept as is", () => {
    expect(uniqueTitle("Нарада 2026-12-06", ["Нарада"], now)).toBe("Нарада 2026-12-06");
  });
  it("a taken title (template without {{date}}) gets the date, then a number", () => {
    expect(uniqueTitle("Нарада", ["Нарада"], now)).toBe("Нарада 2026-12-06");
    expect(uniqueTitle("Нарада", ["нарада", "Нарада 2026-12-06"], now)).toBe("Нарада 2026-12-06 (2)");
  });
});

describe("trash counter", () => {
  it("counts what the trash shows: a folder with two notes counts once", () => {
    const n = (id: string, parentId: string | null, deletedAt: number | null) =>
      ({ id, parentId, deletedAt }) as unknown as NoteNode;
    expect(trashRoots([n("f", null, 5), n("a", "f", 5), n("b", "f", 5), n("c", null, null)]).length).toBe(1);
  });
});
