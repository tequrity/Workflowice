// The system Back button on Android. App pages switch via state, not browser history, so the WebView can't go back by
// itself. Android first asks the page (window.__wfBack, see MainActivity.kt) and minimizes the app only when the page
// answers "not handled". Order: whatever is open over the page -> nested phone view -> previous page -> minimize.
import { useEffect, useRef } from "react";

declare global {
  interface Window {
    /** Handle Back: true - handled, false - let Android minimize the app. */
    __wfBack?: () => boolean;
  }
}

/** How many pages Back remembers. */
export const BACK_HISTORY_MAX = 20;

/** Page history: the page we left goes on top; the same page isn't pushed twice in a row; the oldest drop off. */
export function pushPage<P>(stack: readonly P[], from: P, max = BACK_HISTORY_MAX): P[] {
  if (stack[stack.length - 1] === from) return [...stack];
  return [...stack, from].slice(-max);
}

/** Pop the top page: [page or undefined, rest]. */
export function popPage<P>(stack: readonly P[]): [P | undefined, P[]] {
  return [stack[stack.length - 1], stack.slice(0, -1)];
}

// Things open over the page, topmost first: the date field's calendar (closes before the dialog), popup menus and
// tooltips, modal dialogs, the help panel. Within a group the topmost is the last in the document (dialogs are in <body>).
const OVERLAYS = ["[data-esc-first]", '.popover, [role="menu"]', '[aria-modal="true"]', ".help-panel"];

// What Back already tried to close last time. If it's still there, Esc has no effect on it - skip it
// so Back doesn't get stuck on it forever.
let lastTried: Element | null = null;

const hidden = (el: Element) => !!el.closest("[hidden]");

function topOverlay(doc: Document): Element | null {
  for (const sel of OVERLAYS) {
    const all = [...doc.querySelectorAll(sel)].filter((el) => !hidden(el) && el !== lastTried);
    if (all.length) return all[all.length - 1];
  }
  return null;
}

/** Close the topmost open thing: via its close button if there is one, otherwise with the same Esc as on desktop. */
function closeTopOverlay(doc: Document): boolean {
  const el = topOverlay(doc);
  lastTried = el;
  if (!el) return false;
  const close = el.querySelector<HTMLElement>("[data-close]");
  if (close) {
    close.click();
    return true;
  }
  // Search and link suggestions are closed by Esc in the field they belong to (it has focus); the rest by Esc on the document.
  const active = doc.activeElement;
  const owner =
    active &&
    active !== doc.body &&
    (el.contains(active) ||
      (!!el.id && active.getAttribute("aria-controls") === el.id) ||
      el.getAttribute("role") === "listbox");
  const target = owner ? active : doc.body;
  target.dispatchEvent(
    new KeyboardEvent("keydown", { key: "Escape", code: "Escape", bubbles: true, cancelable: true }),
  );
  return true;
}

/** Nested phone view (a note instead of the list, a settings section, a process, the topics drawer in chat): the page
 * marks its visible back button with the data-back attribute. */
function nestedBack(doc: Document): boolean {
  const all = [...doc.querySelectorAll<HTMLElement>("[data-back]")].filter(
    (el) => !hidden(el) && !(el as HTMLButtonElement).disabled,
  );
  const btn = all[all.length - 1];
  if (!btn) return false;
  btn.click();
  return true;
}

/** Handle Back. `pageBack` returns to the previous page (false - this is the home page, minimize). Never throws. */
export function handleBack(pageBack: () => boolean, doc: Document = document): boolean {
  try {
    if (closeTopOverlay(doc)) return true;
    if (nestedBack(doc)) return true;
    return pageBack() === true;
  } catch {
    return false;
  }
}

/** Give Android the window.__wfBack function while the main app window is mounted (on sign-in screens it's absent,
 * so Back minimizes the app there). Does nothing on desktop. */
export function useSystemBack(enabled: boolean, pageBack: () => boolean): void {
  const back = useRef(pageBack);
  useEffect(() => {
    back.current = pageBack;
  });
  useEffect(() => {
    if (!enabled) return;
    const fn = () => handleBack(() => back.current());
    window.__wfBack = fn;
    return () => {
      if (window.__wfBack === fn) delete window.__wfBack;
    };
  }, [enabled]);
}
