import { describe, expect, it } from "vitest";
import { htmlTables, pastedTable, tablesToMarkdown } from "./pasteTable";
import { renderText } from "./markdown";

// Tables pasted into the chat must keep their rows and columns. Sources: a spreadsheet (Google Sheets, Excel,
// LibreOffice) gives tab-separated text; a web page gives HTML with <table>; agent output in the Flow terminal has │ ─
// ┌ borders; a markdown table may lack the separator row.

const TSV = "Дата\tКонтрагент\tСума\n28.11\tКрамниця «Приклад»\t12 480,00\n29.11\tВигаданий Колобок\t1 200,00";
const MD =
  "| Дата | Контрагент | Сума |\n| --- | --- | --- |\n| 28.11 | Крамниця «Приклад» | 12 480,00 |\n| 29.11 | Вигаданий Колобок | 1 200,00 |";

describe("a pasted table becomes a markdown table", () => {
  it("tab-separated text (spreadsheet) becomes a table with the first row as header", () => {
    expect(tablesToMarkdown(TSV)).toBe(MD);
  });

  it("a quoted cell with a line break (Excel) stays one cell", () => {
    expect(tablesToMarkdown('Назва\tПримітка\nРецепт\t"рядок 1\nрядок 2"\nРулет\t—')).toBe(
      "| Назва | Примітка |\n| --- | --- |\n| Рецепт | рядок 1 рядок 2 |\n| Рулет | — |",
    );
  });

  it("a pipe inside a cell is escaped so columns do not shift", () => {
    expect(tablesToMarkdown("a\tb\nx|y\tz")).toBe("| a | b |\n| --- | --- |\n| x\\|y | z |");
  });

  it("text around the table is kept and the table is separated by blank lines", () => {
    expect(tablesToMarkdown(`Тісто:\n${TSV}\nДалі текст`)).toBe(`Тісто:\n\n${MD}\n\nДалі текст`);
  });

  it("box borders from agent output (│ ─ ┌) become a table; wrapped cell text is joined into one line", () => {
    const box = [
      "  ┌───────┬──────────────┐",
      "  │ Файл  │ Що змінено   │",
      "  ├───────┼──────────────┤",
      "  │ a.ts  │ нова функція │",
      "  │       │ і тести      │",
      "  ├───────┼──────────────┤",
      "  │ b.ts  │ виправлення  │",
      "  └───────┴──────────────┘",
    ].join("\n");
    expect(tablesToMarkdown(box)).toBe(
      "| Файл | Що змінено |\n| --- | --- |\n| a.ts | нова функція і тести |\n| b.ts | виправлення |",
    );
  });

  it("+---+ bordered tables (SQL) and | … | rows without a separator are tables too", () => {
    expect(
      tablesToMarkdown("+----+-----+\n| id | name |\n+----+-----+\n| 1  | Рецепт |\n| 2  | Рулет |\n+----+-----+"),
    ).toBe("| id | name |\n| --- | --- |\n| 1 | Рецепт |\n| 2 | Рулет |");
    expect(tablesToMarkdown("| a | b |\n| 1 | 2 |")).toBe("| a | b |\n| --- | --- |\n| 1 | 2 |");
  });

  it("leaves alone: an existing markdown table, a directory tree, tab-indented code, code block contents, a single line", () => {
    for (const s of [
      MD,
      ".\n├── src\n│   ├── a.ts\n│   └── b.ts\n└── README.md",
      "if (x) {\n\treturn 1;\n\t}",
      "```\na\tb\n1\t2\n```",
      "Ім'я\tПрізвище",
      "Звичайний текст\nу два рядки",
    ])
      expect(tablesToMarkdown(s)).toBe(s);
  });
});

describe("table from the clipboard (paste into the chat field)", () => {
  it("HTML with <table> and no tabs in the text (Google Docs, Samsung Notes) becomes a table from the HTML cells", () => {
    const html =
      "<meta charset='utf-8'><table><tr><th>Дата</th><th>Сума</th></tr><tr><td>28.11</td><td colspan=1>12&nbsp;480</td></tr><tr><td colspan=2>Разом</td></tr></table>";
    expect(htmlTables(html)).toBe("| Дата | Сума |\n| --- | --- |\n| 28.11 | 12 480 |\n| Разом |  |");
    expect(pastedTable("Дата\nСума\n28.11\n12 480\nРазом", html)).toBe(
      "| Дата | Сума |\n| --- | --- |\n| 28.11 | 12 480 |\n| Разом |  |",
    );
  });

  it("HTML with other text besides the table does not replace the plain paste", () => {
    expect(
      pastedTable("Привіт\nДата\nСума", "<p>Привіт</p><table><tr><td>Дата</td><td>Сума</td></tr></table>"),
    ).toBeNull();
  });

  it("plain text without a table is pasted as is", () => {
    expect(pastedTable("Просто текст", "")).toBeNull();
    expect(pastedTable("Просто текст", "<b>Просто текст</b>")).toBeNull();
  });

  it("tab-separated text takes precedence over HTML (cells with line breaks are already quoted)", () => {
    expect(pastedTable(TSV, "<table><tr><td>інше</td></tr></table>")).toBe(MD);
  });
});

describe("message rendering", () => {
  it("an already sent tab-separated table renders as a table, not a merged paragraph", () => {
    const html = renderText(TSV);
    expect(html).toContain("<table>");
    expect(html).toContain("<td>Крамниця «Приклад»</td>");
  });

  it("agent box borders in a message render as a table", () => {
    expect(renderText("┌──┬──┐\n│ a │ b │\n├──┼──┤\n│ 1 │ 2 │\n└──┴──┘")).toContain("<th>a</th>");
  });
});
