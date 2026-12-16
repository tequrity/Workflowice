// Copy on select: text selected with the mouse goes straight to the clipboard, in the chat feed, report, notes, agent
// conversations, inputs and editors, and in Flow terminals from the terminal's own selection. Never passwords.

let enabled = true;

/** Enabled in settings (on by default). */
export function setCopyOnSelect(on: boolean): void {
  enabled = on;
}

type Field = {
  tagName: string;
  type?: string;
  value: string;
  selectionStart: number | null;
  selectionEnd: number | null;
};

/** Selection inside an input; passwords and fields without a selection yield nothing. */
export function fieldSelection(el: Field): string {
  const tag = el.tagName.toUpperCase();
  if (tag !== "TEXTAREA" && tag !== "INPUT") return "";
  if (tag === "INPUT" && !["text", "search", "url", "email", "tel", ""].includes((el.type ?? "").toLowerCase()))
    return "";
  const a = el.selectionStart ?? 0;
  const b = el.selectionEnd ?? 0;
  return b > a ? el.value.slice(a, b) : "";
}

/** What is currently selected on the page: the focused field's selection, otherwise the document's selected text. */
export function currentSelection(doc: Document): string {
  const el = doc.activeElement as (Element & Partial<Field>) | null;
  if (el && (el.tagName === "INPUT" || el.tagName === "TEXTAREA")) return fieldSelection(el as Field);
  if (el?.closest?.(".xterm")) return ""; // the terminal copies its own selection
  return doc.getSelection()?.toString() ?? "";
}

/** Put text on the clipboard (empty - no-op). */
export function copyText(text: string): void {
  if (!enabled || !text.trim()) return;
  navigator.clipboard?.writeText(text).catch(() => {});
}

const inTerminal = (t: EventTarget | null) => t instanceof Element && t.closest(".xterm") !== null;

/** Listen for mouse button release: selection finished, copy it. Returns an unsubscribe function.
 *  Drag-selecting and double-click always copy; a plain click only if the selection changed (Shift+click),
 *  so a stale page selection doesn't overwrite something copied elsewhere.
 *  In the terminal it copies by itself. */
export function installCopyOnSelect(doc: Document): () => void {
  let timer = 0;
  let down: { x: number; y: number; sel: string } | null = null;
  const onDown = (e: PointerEvent) => {
    down = e.button === 0 && !inTerminal(e.target) ? { x: e.clientX, y: e.clientY, sel: currentSelection(doc) } : null;
  };
  const onUp = (e: PointerEvent) => {
    if (e.button !== 0 || down === null || inTerminal(e.target)) return;
    const was = down;
    down = null;
    const selecting = Math.hypot(e.clientX - was.x, e.clientY - was.y) > 3 || e.detail >= 2;
    clearTimeout(timer);
    // Double and triple clicks extend the selection after the release, so read it on the next tick.
    timer = window.setTimeout(() => {
      const now = currentSelection(doc);
      if (selecting || now !== was.sel) copyText(now);
    }, 0);
  };
  doc.addEventListener("pointerdown", onDown, true);
  doc.addEventListener("pointerup", onUp, true);
  return () => {
    clearTimeout(timer);
    doc.removeEventListener("pointerdown", onDown, true);
    doc.removeEventListener("pointerup", onUp, true);
  };
}
