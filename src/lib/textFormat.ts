// Formatting in the chat input: wrapping the selection in Markdown markers and line-start markers.
export type Edit = { value: string; start: number; end: number };

/** Wrap the selection (or insert an empty pair with the cursor inside); applying again unwraps it. */
export function wrap(value: string, start: number, end: number, before: string, after = before): Edit {
  const sel = value.slice(start, end);
  const outer = value.slice(start - before.length, end + after.length);
  if (start >= before.length && outer === before + sel + after) {
    const v = value.slice(0, start - before.length) + sel + value.slice(end + after.length);
    return { value: v, start: start - before.length, end: end - before.length };
  }
  if (sel.startsWith(before) && sel.endsWith(after) && sel.length >= before.length + after.length) {
    const inner = sel.slice(before.length, sel.length - after.length);
    return { value: value.slice(0, start) + inner + value.slice(end), start, end: start + inner.length };
  }
  const v = value.slice(0, start) + before + sel + after + value.slice(end);
  return { value: v, start: start + before.length, end: end + before.length };
}

/** Add (or remove, if every line already has it) a prefix to each selected line: "- ", "1. ", "> ". */
export function prefixLines(value: string, start: number, end: number, prefix: "- " | "1. " | "> "): Edit {
  const lineStart = value.lastIndexOf("\n", start - 1) + 1;
  const nl = value.indexOf("\n", end);
  const lineEnd = nl === -1 ? value.length : nl;
  const lines = value.slice(lineStart, lineEnd).split("\n");
  const re = prefix === "1. " ? /^\d+\. / : new RegExp(`^${prefix.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}`);
  const all = lines.every((l) => re.test(l));
  const next = lines
    .map((l, i) => (all ? l.replace(re, "") : (prefix === "1. " ? `${i + 1}. ` : prefix) + l))
    .join("\n");
  const v = value.slice(0, lineStart) + next + value.slice(lineEnd);
  return { value: v, start: lineStart, end: lineStart + next.length };
}

export type Format = "bold" | "italic" | "underline" | "strike" | "code" | "bullet" | "ordered" | "quote";

export function applyFormat(value: string, start: number, end: number, f: Format): Edit {
  switch (f) {
    case "bold":
      return wrap(value, start, end, "**");
    case "italic":
      return wrap(value, start, end, "_");
    case "underline":
      return wrap(value, start, end, "<u>", "</u>");
    case "strike":
      return wrap(value, start, end, "~~");
    case "code":
      return value.slice(start, end).includes("\n")
        ? wrap(value, start, end, "```\n", "\n```")
        : wrap(value, start, end, "`");
    case "bullet":
      return prefixLines(value, start, end, "- ");
    case "ordered":
      return prefixLines(value, start, end, "1. ");
    case "quote":
      return prefixLines(value, start, end, "> ");
  }
}

/** Formatting shortcuts: Ctrl+B / I / U, Ctrl+Shift+X for strikethrough, Ctrl+E for code. */
export function formatForKey(e: {
  key: string;
  ctrlKey: boolean;
  metaKey: boolean;
  shiftKey: boolean;
  altKey?: boolean;
}): Format | null {
  if (!(e.ctrlKey || e.metaKey) || e.altKey) return null;
  const k = e.key.toLowerCase();
  if (e.shiftKey) return k === "x" ? "strike" : null;
  // Also check the Cyrillic layout (same physical key).
  if (k === "b" || k === "и") return "bold";
  if (k === "i" || k === "ш") return "italic";
  if (k === "u" || k === "г") return "underline";
  if (k === "e" || k === "у") return "code";
  return null;
}
