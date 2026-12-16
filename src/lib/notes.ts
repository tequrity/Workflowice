// Notes page logic without React: tree, drag and drop, search highlighting. Icons live in src/lib/icons.
import type { NoteNode } from "../api";

/** Children of each node in display order (key "" is the root). The trash isn't shown. */
export function childrenMap(nodes: NoteNode[]): Map<string, NoteNode[]> {
  const m = new Map<string, NoteNode[]>();
  for (const n of nodes) {
    if (n.deletedAt !== null) continue;
    const k = n.parentId ?? "";
    if (!m.has(k)) m.set(k, []);
    m.get(k)!.push(n);
  }
  for (const list of m.values()) list.sort((a, b) => a.position - b.position || a.createdAt - b.createdAt);
  return m;
}

/** Ancestors of a node from the root (for breadcrumbs and to expand the branch down to a found note). */
export function ancestors(nodes: NoteNode[], id: string): NoteNode[] {
  const byId = new Map(nodes.map((n) => [n.id, n]));
  const out: NoteNode[] = [];
  let cur = byId.get(id)?.parentId ?? null;
  while (cur && out.length < 200) {
    const n = byId.get(cur);
    if (!n) break;
    out.unshift(n);
    cur = n.parentId;
  }
  return out;
}

/** Whether `id` lies inside `ancestor` (or is it). */
export function isWithin(nodes: NoteNode[], id: string, ancestor: string): boolean {
  return id === ancestor || ancestors(nodes, id).some((n) => n.id === ancestor);
}

export type DropPos = "before" | "inside" | "after";

/** Where the drop landed on a row: top quarter - before, bottom quarter - after, middle - inside. */
export function dropPos(offsetY: number, height: number): DropPos {
  if (offsetY < height * 0.25) return "before";
  if (offsetY > height * 0.75) return "after";
  return "inside";
}

/** Where to move: the parent and position among its children (excluding the node itself). `null` - this move isn't allowed. */
export function moveTarget(
  nodes: NoteNode[],
  dragId: string,
  targetId: string,
  pos: DropPos,
): { parent: string | null; index: number } | null {
  const target = nodes.find((n) => n.id === targetId);
  if (!target || isWithin(nodes, targetId, dragId)) return null;
  const kids = childrenMap(nodes);
  if (pos === "inside")
    return { parent: target.id, index: (kids.get(target.id) ?? []).filter((n) => n.id !== dragId).length };
  const siblings = (kids.get(target.parentId ?? "") ?? []).filter((n) => n.id !== dragId);
  const i = siblings.findIndex((n) => n.id === targetId);
  return { parent: target.parentId, index: pos === "before" ? i : i + 1 };
}

/** Trash roots (what was deleted, without things nested inside), newest first. */
export function trashRoots(nodes: NoteNode[]): NoteNode[] {
  const byId = new Map(nodes.map((n) => [n.id, n]));
  return nodes
    .filter((n) => n.deletedAt !== null && byId.get(n.parentId ?? "")?.deletedAt !== n.deletedAt)
    .sort((a, b) => (b.deletedAt ?? 0) - (a.deletedAt ?? 0));
}

/** Days left until permanent deletion from the trash. */
export function daysLeft(deletedAt: number, now: number, keepDays = 30): number {
  return Math.max(0, Math.ceil((deletedAt + keepDays * 86_400_000 - now) / 86_400_000));
}

// ── Search ──────────────────────────────────────────────────────────────

/** Text split into matching and non-matching chunks, for highlighting without innerHTML. */
export function highlight(text: string, query: string): { text: string; hit: boolean }[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return [{ text, hit: false }];
  const lower = text.toLowerCase();
  const marks = new Array<boolean>(text.length).fill(false);
  for (const w of words) {
    for (let i = lower.indexOf(w); i >= 0; i = lower.indexOf(w, i + 1)) marks.fill(true, i, i + w.length);
  }
  const out: { text: string; hit: boolean }[] = [];
  for (let i = 0; i < text.length; i++) {
    const last = out[out.length - 1];
    if (last && last.hit === marks[i]) last.text += text[i];
    else out.push({ text: text[i], hit: marks[i] });
  }
  return out;
}

/** Snippet for display without Markdown markup (asterisks, hashes, links). */
export function plainSnippet(md: string): string {
  return md
    .replace(/\[\[[^\]|\n]*\|([^\]\n]+)\]\]/g, "$1")
    .replace(/\[\[([^\]\n]+)\]\]/g, "$1")
    .replace(/!\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/^(…?)[ \t]*(?:[-+*]|\d+\.)[ \t]+(?:\[[ xX]\][ \t]+)?/gm, "$1")
    .replace(/[*_`#>~|]+/g, "")
    .replace(/\s+/g, " ")
    .trim();
}

/** A snippet the core trimmed at the front ("…" at the start, 40 chars before the match) starts at the next word, not
 *  mid-word (e.g. "…ormation"). Look for a space only within those 40 chars so the match itself isn't cut. */
export function snippetFromWord(s: string): string {
  if (!s.startsWith("…")) return s;
  const sp = s.indexOf(" ");
  return sp > 1 && sp <= 40 ? `…${s.slice(sp + 1)}` : s;
}

// ── Links and tags (same as notes/links.rs in the core) ─────────────────

/** File name from a title, as in the .md folder (folder.rs::file_name), so Obsidian's `[[What How so]]` finds "What? How: so". */
export function fileName(title: string): string {
  let s = title
    .replace(/[\p{Cc}<>:"/\\|?*]/gu, " ")
    .split(/\s+/)
    .filter(Boolean)
    .join(" ");
  s = s
    .replace(/^\.+/, "")
    .replace(/[. ]+$/, "")
    .slice(0, 120)
    .replace(/[. ]+$/, "");
  return s || "Без назви";
}

const norm = (s: string) => s.trim().replace(/\.md$/i, "").trim().toLowerCase();

/** The note `[[target]]` points to: by title or file name (case-insensitive) or by `Folder/Title` path; `#…` heading and `|…` alias are ignored. */
export function resolveLink(nodes: NoteNode[], target: string): NoteNode | undefined {
  const parts = target.split("|")[0].split("#")[0].split("/").map(norm).filter(Boolean);
  const name = parts[parts.length - 1];
  if (!name) return undefined;
  const found = nodes.filter(
    (n) => n.deletedAt === null && n.kind === "note" && (norm(n.title) === name || norm(fileName(n.title)) === name),
  );
  if (parts.length > 1) {
    const want = parts.slice(0, -1);
    const exact = found.find((n) => {
      const p = ancestors(nodes, n.id).map((a) => norm(a.title));
      return want.every((w, i) => p[p.length - want.length + i] === w);
    });
    if (exact) return exact;
  }
  return found.sort(
    (a, b) => ancestors(nodes, a.id).length - ancestors(nodes, b.id).length || a.createdAt - b.createdAt,
  )[0];
}

/** Title for a new note created from a link to a nonexistent one: without path, heading and alias. */
export function linkTitle(target: string): string {
  const path = target.split("|")[0].split("#")[0];
  return path.split("/").pop()!.replace(/\.md$/i, "").trim();
}

/** Tag under the cursor or in the search box: `#Work/Bank` -> `work/bank`; not a tag - null. */
export function asTag(s: string): string | null {
  const m = /^#([\p{L}\p{N}_\-/]+)$/u.exec(s.trim());
  if (!m || /^\d+$/.test(m[1])) return null;
  return m[1].replace(/\/+$/, "").toLowerCase();
}

/** What was typed after `[[` before the cursor (for suggestions); no open `[[` - null. */
export function openLinkQuery(textBefore: string): string | null {
  const m = /\[\[([^[\]\n|#]*)$/.exec(textBefore);
  return m ? m[1] : null;
}

/** Suggestions for `[[`: notes whose title contains the query; those starting with it first. */
export function linkSuggestions(nodes: NoteNode[], query: string, exceptId: string, limit = 8): NoteNode[] {
  const q = query.trim().toLowerCase();
  const live = nodes.filter(
    (n) => n.deletedAt === null && n.kind === "note" && n.id !== exceptId && n.title.toLowerCase().includes(q),
  );
  const starts = (n: NoteNode) => (n.title.toLowerCase().startsWith(q) ? 0 : 1);
  return live.sort((a, b) => starts(a) - starts(b) || b.updatedAt - a.updatedAt).slice(0, limit);
}

// ── Templates (syntax as in Obsidian templates) ──────────────────────────

const pad2 = (n: number) => String(n).padStart(2, "0");

/** Date or time by a format with YYYY, YY, MM, DD, HH, mm, ss tokens (as in Obsidian). */
export function formatDate(d: Date, fmt: string): string {
  return fmt.replace(
    /YYYY|YY|MM|DD|HH|mm|ss/g,
    (t) =>
      ({
        YYYY: String(d.getFullYear()),
        YY: String(d.getFullYear()).slice(-2),
        MM: pad2(d.getMonth() + 1),
        DD: pad2(d.getDate()),
        HH: pad2(d.getHours()),
        mm: pad2(d.getMinutes()),
        ss: pad2(d.getSeconds()),
      })[t]!,
  );
}

/** Fill `{{title}}`, `{{date}}`, `{{time}}` and `{{date:DD.MM.YYYY}}` in a template; unknown ones stay as is. */
export function applyTemplate(text: string, title: string, now: Date): string {
  return text.replace(/\{\{\s*(title|date|time)(?::([^}]*))?\s*\}\}/g, (_, key: string, fmt?: string) => {
    if (key === "title") return title;
    return formatDate(now, fmt?.trim() || (key === "date" ? "YYYY-MM-DD" : "HH:mm"));
  });
}

/**
 * A title for a new note that isn't among `taken` (case-insensitive): if taken, add the date, then a number. Otherwise
 * notes from a template without `{{date}}` would share the template's title, and `[[links]]` would go to the wrong
 * note.
 */
export function uniqueTitle(title: string, taken: string[], now: Date): string {
  const used = new Set(taken.map((x) => x.trim().toLowerCase()));
  const free = (x: string) => !used.has(x.trim().toLowerCase());
  if (free(title)) return title;
  const dated = `${title} ${formatDate(now, "YYYY-MM-DD")}`;
  if (free(dated)) return dated;
  for (let i = 2; ; i++) if (free(`${dated} (${i})`)) return `${dated} (${i})`;
}

/** Templates folder: the one chosen earlier (by id), otherwise a root folder named "Шаблони" or "Templates". */
export function templatesFolder(nodes: NoteNode[], savedId: unknown): NoteNode | undefined {
  const live = nodes.filter((n) => n.deletedAt === null && n.kind === "folder");
  return (
    live.find((n) => n.id === savedId) ??
    live.find((n) => n.parentId === null && /^(шаблони|templates)$/i.test(n.title.trim()))
  );
}

/** Templates are all notes inside the templates folder (including subfolders), by title. */
export function templateNotes(nodes: NoteNode[], folderId: string): NoteNode[] {
  return nodes
    .filter((n) => n.deletedAt === null && n.kind === "note" && n.id !== folderId && isWithin(nodes, n.id, folderId))
    .sort((a, b) => a.title.localeCompare(b.title));
}
