// Quill caret for the Flow terminal (Grimoire). The xterm cursor is drawn by the GPU inside the canvas and cannot
// be replaced with an image, so a quill sits over the terminal at the cursor position. In Grimoire the xterm cursor
// color is transparent (--term-cursor) to avoid two carets. The quill moves only via transform, at most once per
// frame; it hides when the terminal program hides the cursor (DECTCEM), while scrolling history, and in other
// styles.
import type { Terminal } from "@xterm/xterm";

/** Quill position: the cursor cell in pixels from the top-left of the text area; null to hide. */
export function quillPlace(p: {
  cursorX: number;
  cursorY: number;
  cols: number;
  rows: number;
  width: number;
  height: number;
  viewportY: number;
  baseY: number;
  visible: boolean;
}): { x: number; y: number; w: number; h: number } | null {
  if (!p.visible || p.viewportY !== p.baseY || !p.cols || !p.rows || !p.width || !p.height) return null;
  if (p.cursorY < 0 || p.cursorY >= p.rows) return null;
  const w = p.width / p.cols,
    h = p.height / p.rows;
  return { x: Math.min(p.cursorX, p.cols - 1) * w, y: p.cursorY * h, w, h };
}

/** Attach the quill to the terminal opened in `host`. Returns a detach function. */
export function attachQuill(
  t: Terminal,
  host: HTMLElement,
  isOn: () => boolean = () => document.documentElement.dataset.style === "grimoire",
): () => void {
  const el = document.createElement("span");
  el.className = "term-quill";
  el.setAttribute("aria-hidden", "true");
  el.dataset.on = "0";
  host.appendChild(el);
  let visible = true;
  let raf = 0;
  const update = () => {
    raf = 0;
    const screen = host.querySelector<HTMLElement>(".xterm-screen");
    if (!isOn() || !screen) {
      el.dataset.on = "0";
      return;
    }
    const b = t.buffer.active;
    const at = quillPlace({
      cursorX: b.cursorX,
      cursorY: b.cursorY,
      cols: t.cols,
      rows: t.rows,
      width: screen.clientWidth,
      height: screen.clientHeight,
      viewportY: b.viewportY,
      baseY: b.baseY,
      visible,
    });
    if (!at) {
      el.dataset.on = "0";
      return;
    }
    const hr = host.getBoundingClientRect(),
      sr = screen.getBoundingClientRect();
    el.style.height = `${Math.round(at.h * 1.15)}px`;
    el.style.transform = `translate3d(${(sr.left - hr.left + at.x).toFixed(1)}px, ${(sr.top - hr.top + at.y - at.h * 0.2).toFixed(1)}px, 0)`;
    el.dataset.on = "1";
  };
  const schedule = () => {
    if (!raf) raf = requestAnimationFrame(update);
  };
  // DECTCEM (CSI ? 25 h / l): the program showed or hid the cursor. false lets xterm handle it as usual.
  const show = t.parser.registerCsiHandler({ prefix: "?", final: "h" }, (params) => {
    if (params.includes(25)) {
      visible = true;
      schedule();
    }
    return false;
  });
  const hide = t.parser.registerCsiHandler({ prefix: "?", final: "l" }, (params) => {
    if (params.includes(25)) {
      visible = false;
      schedule();
    }
    return false;
  });
  const subs = [
    t.onCursorMove(schedule),
    t.onScroll(schedule),
    t.onResize(schedule),
    t.onWriteParsed(schedule),
    show,
    hide,
  ];
  const style = new MutationObserver(schedule);
  style.observe(document.documentElement, { attributes: true, attributeFilter: ["data-style"] });
  schedule();
  return () => {
    cancelAnimationFrame(raf);
    style.disconnect();
    for (const s of subs) s.dispose();
    el.remove();
  };
}
