// Tables pasted into user text (chat, steps) become markdown tables. Markdown knows nothing of tabs and box borders, so
// without this rows merge into one paragraph and columns vanish. Sources: spreadsheets (tab-separated text, a cell with
// a line break is quoted), web pages and documents (HTML with <table>), agent output in the terminal (box borders │ ─ ┌
// or +---+), | ... | rows without a separator row. Conversion happens both on paste (the field shows the table right
// away, and it's stored that way for devices on older versions) and on display (messages already sent).

type Row = string[];

const cell = (s: string) => s.replace(/\s+/g, " ").trim().replace(/\|/g, "\\|");

/** Table rows -> markdown; the first row is the header, empty trailing columns are dropped. */
function toMarkdown(rows: Row[]): string {
  let width = Math.max(...rows.map((r) => r.length));
  while (width > 1 && rows.every((r) => !(r[width - 1] ?? "").trim())) width--;
  const line = (r: Row) => `| ${Array.from({ length: width }, (_, i) => cell(r[i] ?? "")).join(" | ")} |`;
  return [line(rows[0]), `| ${Array(width).fill("---").join(" | ")} |`, ...rows.slice(1).map(line)].join("\n");
}

/** The line looks like a spreadsheet row: a tab between values (not a code indent at the start). */
const tsvLine = (l: string) => l.trimStart().includes("\t");

/** Tab-separated text -> rows; a quoted cell may contain tabs and line breaks (that's how Excel copies). */
function parseTsv(text: string): Row[] {
  const rows: Row[] = [];
  let row: Row = [];
  let cur = "";
  let quoted = false;
  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    if (quoted) {
      if (ch === '"' && text[i + 1] === '"') {
        cur += '"';
        i++;
      } else if (ch === '"') quoted = false;
      else cur += ch;
    } else if (ch === '"' && cur === "") quoted = true;
    else if (ch === "\t") {
      row.push(cur);
      cur = "";
    } else if (ch === "\n") {
      row.push(cur);
      rows.push(row);
      row = [];
      cur = "";
    } else if (ch !== "\r") cur += ch;
  }
  row.push(cur);
  rows.push(row);
  return rows;
}

/** How many unclosed quotes a line leaves (for an Excel cell with a line break). */
const opensQuote = (l: string, open: boolean) => {
  let o = open;
  for (let i = 0; i < l.length; i++) {
    if (l[i] !== '"') continue;
    if (o && l[i + 1] === '"') {
      i++;
      continue;
    }
    if (o) o = false;
    else if (i === 0 || l[i - 1] === "\t") o = true;
  }
  return o;
};

const V = "│┃║|";
const isBorder = (l: string) =>
  /^[┌┐└┘├┤┬┴┼╭╮╰╯┏┓┗┛┣┫┳┻╋╔╗╚╝╠╣╦╩╬─━═╌╍┄┅┈┉+\-=:\s]+$/.test(l) &&
  /[─━═-]/.test(l) &&
  (!l.includes("-") || /^[+|]/.test(l));
const isContent = (l: string) => l.length > 1 && V.includes(l[0]) && V.includes(l[l.length - 1]);
const isMdSeparator = (l: string) => /^\|?\s*:?-+:?\s*(\|\s*:?-+:?\s*)*\|?$/.test(l);
const splitRow = (l: string) =>
  l
    .slice(1, -1)
    .split(/(?<!\\)[│┃║|]/)
    .map((c) => c.trim());

/** A boxed table (or | ... | without a separator) -> rows; `null` if it's not such a table. */
function parseBoxed(lines: string[]): Row[] | null {
  const t = lines.map((l) => l.trim());
  const content = t.filter(isContent);
  if (!content.length) return null;
  // Already a markdown table - leave it alone.
  if (t.length >= 2 && isContent(t[0]) && isMdSeparator(t[1]) && !/[│┃║─━═]/.test(t.join(""))) return null;
  if (content.length === t.length && content.length < 2) return null;
  // Row groups between separators. If a separator sits between every row, a row was wrapped inside a cell
  // (as Claude Code draws it) and the group must be joined into one row; if only under the header, each line is its own row.
  const groups: string[][] = [];
  let g: string[] = [];
  for (const l of t) {
    if (isContent(l)) g.push(l);
    else if (g.length) {
      groups.push(g);
      g = [];
    }
  }
  if (g.length) groups.push(g);
  const merge = (ls: string[]) =>
    ls.map(splitRow).reduce((a, r) => a.map((c, i) => [c, r[i] ?? ""].filter(Boolean).join(" ")));
  if (groups.length > 2) return groups.map(merge);
  if (groups.length === 2) return [merge(groups[0]), ...groups[1].map(splitRow)];
  return groups[0].map(splitRow);
}

const blank = (s: string | undefined) => s === undefined || s.trim() === "";

/**
 * Tables found in the text (tabs, boxes) -> markdown tables, outside code blocks. Returns the same string if there are
 * none.
 */
export function tablesToMarkdown(text: string): string {
  if (!/[\t│┃║|]/.test(text)) return text;
  const lines = text.split("\n");
  const out: string[] = [];
  let fence = false;
  let changed = false;
  const push = (table: string) => {
    if (!blank(out[out.length - 1])) out.push("");
    out.push(table);
    changed = true;
  };
  for (let i = 0; i < lines.length;) {
    const l = lines[i];
    if (/^\s*(```|~~~)/.test(l)) fence = !fence;
    if (fence || /^\s*(```|~~~)/.test(l)) {
      out.push(l);
      i++;
      continue;
    }
    if (tsvLine(l)) {
      let j = i;
      let open = false;
      while (j < lines.length && (open || tsvLine(lines[j]))) open = opensQuote(lines[j++], open);
      const rows = parseTsv(lines.slice(i, j).join("\n").replace(/\r/g, ""));
      if (j - i >= 2 && rows.length >= 2 && rows.every((r) => r.length >= 2)) {
        push(toMarkdown(rows));
        if (j < lines.length && !blank(lines[j])) out.push("");
        i = j;
        continue;
      }
    }
    const tr = l.trim();
    if (isContent(tr) || (isBorder(tr) && tr.length > 2)) {
      let j = i;
      while (
        j < lines.length &&
        (isContent(lines[j].trim()) || (isBorder(lines[j].trim()) && lines[j].trim().length > 2))
      )
        j++;
      const rows = parseBoxed(lines.slice(i, j));
      if (rows) {
        push(toMarkdown(rows));
        if (j < lines.length && !blank(lines[j])) out.push("");
        i = j;
        continue;
      }
      out.push(...lines.slice(i, j));
      i = j;
      continue;
    }
    out.push(l);
    i++;
  }
  if (!changed) return text;
  return out.join("\n");
}

/** Clipboard HTML containing only tables (no other text) -> markdown tables; otherwise `null`. */
export function htmlTables(html: string): string | null {
  if (!/<table/i.test(html) || typeof DOMParser === "undefined") return null;
  const doc = new DOMParser().parseFromString(html, "text/html");
  const tables = [...doc.querySelectorAll("table")].filter((t) => !t.parentElement?.closest("table"));
  if (!tables.length) return null;
  const rest = doc.body.cloneNode(true) as HTMLElement;
  rest.querySelectorAll("table, style, script").forEach((t) => t.remove());
  if (rest.textContent?.trim()) return null;
  const md = tables
    .map((t) => {
      const rows: Row[] = [...t.rows].map((r) =>
        [...r.cells].flatMap((c) => [c.textContent ?? "", ...Array(Math.max(0, c.colSpan - 1)).fill("")]),
      );
      return rows.length ? toMarkdown(rows) : "";
    })
    .filter(Boolean);
  return md.length ? md.join("\n\n") : null;
}

/** What to insert instead of a plain paste: a table from text (tabs, boxes) or from HTML; `null` means paste as is. */
export function pastedTable(plain: string, html: string): string | null {
  const text = plain.replace(/\r\n?/g, "\n");
  const md = tablesToMarkdown(text);
  if (md !== text) return md;
  return html ? htmlTables(html) : null;
}
